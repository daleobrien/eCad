//! Live values (S9): a DC operating point for simple circuits, the voltage
//! on each net and the current through each part, from the schematic alone.
//!
//! Nets are held at a voltage by their names and symbols: a ground symbol
//! (or a net called GND, AGND, VSS, 0V…) is 0 V, a power net with a voltage
//! in its name (+3V3, 5V, VCC_1V8) is that. Between them:
//!
//! - **Resistors** (R) by their value ("4k7", "330R").
//! - **Inductors and ferrite beads** (L, FB) as wires.
//! - **Diodes and LEDs** (D, LED) as a forward drop (0.7 V, an LED 2 V, or
//!   the part's Vf field) and open backwards. The anode and cathode are
//!   found from their pins' names (A, K), else pin 2 and pin 1.
//! - **Bipolar transistors** (Q with pins named B, C, E; PNP when its name
//!   or value says so): a 0.65 V base-emitter drop, a collector current of
//!   hFE (the hFE field, else 100) times the base current, and 0.2 V across
//!   it when saturated.
//! - Capacitors and anything else: open (no DC current).
//!
//! Each diode and transistor's state is guessed and the network solved by
//! nodal analysis, then again with the states that solution implies, until
//! they settle. A variant's values, and the parts it leaves off, are
//! followed. Nets that nothing joins to a held voltage aren't given one.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::knowledge::parse_value;
use crate::model::{Drawing, NetStyle, Part, PartInfo, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist};
use crate::rails::voltage_in_name;

/// The most nets solved for; a larger drawing isn't "simple".
const MOST_NETS: usize = 400;
/// A diode's or saturated transistor's resistance when conducting, ohms.
const R_ON: f64 = 0.1;
/// A path that barely conducts, so a net cut off still has a voltage.
const G_LEAK: f64 = 1e-12;
/// An inductor or bead, ohms.
const R_WIRE: f64 = 1e-3;
/// Rounds of guessing states.
const ROUNDS: usize = 40;

/// The voltages and currents found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    /// Volts on each net (by its index in the netlist) given one.
    pub volts: HashMap<usize, f64>,
    /// Each part's current, by the id of each of its units: through a
    /// resistor (from its pin 1 to pin 2), forward through a diode, into a
    /// transistor's collector (out of it, for a PNP).
    pub amps: HashMap<Uuid, f64>,
    /// Nets held at a voltage (not worked out).
    pub held: HashSet<usize>,
    /// The diode and transistor states didn't settle: values may be off.
    pub unsettled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Element {
    Resistor {
        a: usize,
        b: usize,
        ohms: f64,
    },
    Diode {
        anode: usize,
        cathode: usize,
        vf: f64,
    },
    Bjt {
        b: usize,
        c: usize,
        e: usize,
        pnp: bool,
        hfe: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Off,
    On,
    /// A transistor saturated.
    Saturated,
}

/// One physical part: its info, its units' ids, and its pins' nets by
/// (number, upper-cased name).
pub(crate) struct Physical<'a> {
    pub(crate) info: &'a PartInfo,
    pub(crate) units: Vec<Uuid>,
    pub(crate) pins: Vec<(i32, String, usize)>,
}

/// The physical parts the variant chosen fits, each with its value there.
pub(crate) fn fitted<'a>(drawing: &'a Drawing, netlist: &Netlist) -> Vec<(Physical<'a>, String)> {
    let unfitted = crate::variants::unfitted(drawing);
    let values = crate::variants::values(drawing);
    physical_parts(drawing, netlist)
        .into_iter()
        .filter(|part| !part.units.iter().any(|id| unfitted.contains(id)))
        .map(|part| {
            let value = part
                .units
                .iter()
                .find_map(|id| values.get(id))
                .cloned()
                .unwrap_or_else(|| part.info.value.clone());
            (part, value)
        })
        .collect()
}

fn physical_parts<'a>(drawing: &'a Drawing, netlist: &Netlist) -> Vec<Physical<'a>> {
    let mut out = Vec::new();
    for group in crate::units::groups(drawing) {
        let Some(info) = group.iter().find_map(|p| p.info.as_ref()) else {
            continue;
        };
        let mut pins = Vec::new();
        for part in &group {
            pins.extend(part_pins(part, netlist));
        }
        out.push(Physical {
            info,
            units: group.iter().map(|p| p.id).collect(),
            pins,
        });
    }
    out
}

fn part_pins(part: &Part, netlist: &Netlist) -> Vec<(i32, String, usize)> {
    part.items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.kind == PrimitiveKind::Pin)
        .filter_map(|(index, item)| {
            let net = *netlist.net_of.get(&ItemRef {
                part: part.id,
                item: index,
            })?;
            Some((item.number, item.text.trim().to_uppercase(), net))
        })
        .collect()
}

impl Physical<'_> {
    /// The net of the pin named one of `names`, else numbered `number`.
    pub(crate) fn pin(&self, names: &[&str], number: Option<i32>) -> Option<usize> {
        self.pins
            .iter()
            .find(|(_, name, _)| names.contains(&name.as_str()))
            .or_else(|| {
                let n = number?;
                self.pins.iter().find(|(pin, _, _)| *pin == n)
            })
            .map(|&(_, _, net)| net)
    }

    /// A field's value, e.g. "Vf" read in volts.
    fn field(&self, names: &[&str], unit: &str) -> Option<f64> {
        self.info
            .fields
            .iter()
            .find(|f| names.contains(&f.name.trim().to_lowercase().as_str()))
            .and_then(|f| parse_value(&f.value, unit))
    }

    /// Its name, value and description, upper-cased, to look in.
    pub(crate) fn says(&self, value: &str) -> String {
        format!("{} {} {}", self.info.name, value, self.info.description).to_uppercase()
    }
}

/// The element a part is, if it is one: its value from the variant chosen.
pub(crate) fn element(part: &Physical, value: &str) -> Option<Element> {
    let prefix = part.info.prefix.trim().to_uppercase();
    match prefix.as_str() {
        "R" => {
            let a = part.pin(&[], Some(1))?;
            let b = part.pin(&[], Some(2))?;
            let ohms = parse_value(value, "ohm")?;
            Some(Element::Resistor {
                a,
                b,
                ohms: ohms.max(R_WIRE),
            })
        }
        "L" | "FB" => Some(Element::Resistor {
            a: part.pin(&[], Some(1))?,
            b: part.pin(&[], Some(2))?,
            ohms: R_WIRE,
        }),
        "D" | "LED" => {
            let anode = part.pin(&["A", "ANODE", "+"], Some(2))?;
            let cathode = part.pin(&["K", "C", "CATHODE", "-"], Some(1))?;
            let led = prefix == "LED" || part.says(value).contains("LED");
            let vf = part
                .field(&["vf", "forward voltage"], "v")
                .unwrap_or(if led { 2.0 } else { 0.7 });
            Some(Element::Diode { anode, cathode, vf })
        }
        "Q" => {
            let b = part.pin(&["B", "BASE"], None)?;
            let c = part.pin(&["C", "COLLECTOR"], None)?;
            let e = part.pin(&["E", "EMITTER"], None)?;
            let hfe = part.field(&["hfe", "beta"], "").unwrap_or(100.0);
            Some(Element::Bjt {
                b,
                c,
                e,
                pnp: part.says(value).contains("PNP"),
                hfe,
            })
        }
        _ => None,
    }
}

/// A net's held voltage: ground by its symbol or name, else a voltage in
/// its name on a power symbol or a named power net.
fn held_volts(drawing: &Drawing, netlist: &Netlist, net: usize) -> Option<f64> {
    let n = &netlist.nets[net];
    let styles: Vec<NetStyle> = n
        .labels
        .iter()
        .filter_map(|r| {
            let part = drawing
                .pages
                .iter()
                .flat_map(|p| &p.parts)
                .find(|p| p.id == r.part)?;
            part.items.get(r.item)?.net_style
        })
        .collect();
    let ground = styles.iter().any(|s| {
        matches!(
            s,
            NetStyle::Ground | NetStyle::SignalGround | NetStyle::Chassis
        )
    });
    let name = n.name.trim().to_uppercase();
    let ground_name = [
        "GND", "AGND", "DGND", "PGND", "SGND", "GNDA", "GNDD", "VSS", "0V",
    ]
    .contains(&name.as_str());
    if ground || (n.is_named && ground_name) {
        return Some(0.0);
    }
    if !n.is_named {
        return None;
    }
    let volts = voltage_in_name(&name)?;
    // "-12V", "VEE_-5V": negative.
    let negative = name.starts_with('-') || name.contains("_-");
    Some(if negative { -volts } else { volts })
}

/// The DC operating point of `drawing`.
pub fn solve(drawing: &Drawing, netlist: &Netlist) -> Values {
    let mut held: HashMap<usize, f64> = HashMap::new();
    for net in 0..netlist.nets.len() {
        if let Some(v) = held_volts(drawing, netlist, net) {
            held.insert(net, v);
        }
    }
    if held.is_empty() {
        return Values::default();
    }
    let mut elements: Vec<(Vec<Uuid>, Element)> = Vec::new();
    for (part, value) in fitted(drawing, netlist) {
        if let Some(element) = element(&part, &value) {
            elements.push((part.units.clone(), element));
        }
    }

    // Nets reached from a held one through the elements.
    let mut joined: HashMap<usize, Vec<usize>> = HashMap::new();
    for (_, element) in &elements {
        let nets: Vec<usize> = match *element {
            Element::Resistor { a, b, .. } => vec![a, b],
            Element::Diode { anode, cathode, .. } => vec![anode, cathode],
            Element::Bjt { b, c, e, .. } => vec![b, c, e],
        };
        for &x in &nets {
            joined.entry(x).or_default().extend(nets.iter().copied());
        }
    }
    let mut reached: HashSet<usize> = held.keys().copied().collect();
    let mut queue: Vec<usize> = reached.iter().copied().collect();
    while let Some(net) = queue.pop() {
        for &next in joined.get(&net).into_iter().flatten() {
            if reached.insert(next) {
                queue.push(next);
            }
        }
    }
    // The unknowns: nets reached and not held.
    let mut unknown: Vec<usize> = reached
        .iter()
        .copied()
        .filter(|n| !held.contains_key(n))
        .collect();
    unknown.sort_unstable();
    if unknown.len() > MOST_NETS {
        return Values::default();
    }
    let column: HashMap<usize, usize> = unknown.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let elements: Vec<(Vec<Uuid>, Element)> = elements
        .into_iter()
        .filter(|(_, e)| match *e {
            Element::Resistor { a, .. } => reached.contains(&a),
            Element::Diode { anode, .. } => reached.contains(&anode),
            Element::Bjt { b, .. } => reached.contains(&b),
        })
        .collect();

    let mut states: Vec<State> = elements
        .iter()
        .map(|(_, e)| match e {
            Element::Resistor { .. } => State::On,
            _ => State::Off,
        })
        .collect();
    let mut volts_of = vec![0.0; unknown.len()];
    let mut settled = false;
    for _ in 0..ROUNDS {
        volts_of = match nodal(&elements, &states, &held, &column, unknown.len()) {
            Some(v) => v,
            None => return Values::default(),
        };
        let v = |net: usize| {
            held.get(&net)
                .copied()
                .or_else(|| column.get(&net).map(|&i| volts_of[i]))
                .unwrap_or(0.0)
        };
        let next: Vec<State> = elements
            .iter()
            .zip(&states)
            .map(|((_, e), &state)| next_state(e, state, &v))
            .collect();
        if next == states {
            settled = true;
            break;
        }
        states = next;
    }

    let v = |net: usize| {
        held.get(&net)
            .copied()
            .or_else(|| column.get(&net).map(|&i| volts_of[i]))
            .unwrap_or(0.0)
    };
    let mut out = Values {
        held: held.keys().copied().collect(),
        unsettled: !settled,
        ..Values::default()
    };
    for &net in &reached {
        out.volts.insert(net, v(net));
    }
    for ((units, e), &state) in elements.iter().zip(&states) {
        let amps = current(e, state, &v);
        for id in units {
            out.amps.insert(*id, amps);
        }
    }
    out
}

/// A diode's current when conducting at `vd` across it.
fn diode_amps(vd: f64, vf: f64) -> f64 {
    (vd - vf) / R_ON
}

/// The current through an element in `state` (see [`Values::amps`]).
fn current(e: &Element, state: State, v: &dyn Fn(usize) -> f64) -> f64 {
    match *e {
        Element::Resistor { a, b, ohms } => (v(a) - v(b)) / ohms,
        Element::Diode { anode, cathode, vf } => match state {
            State::Off => 0.0,
            _ => diode_amps(v(anode) - v(cathode), vf).max(0.0),
        },
        Element::Bjt { b, c, e, pnp, hfe } => {
            let s = if pnp { -1.0 } else { 1.0 };
            match state {
                State::Off => 0.0,
                State::On => hfe * diode_amps(s * (v(b) - v(e)), VBE).max(0.0),
                State::Saturated => diode_amps(s * (v(c) - v(e)), VCE_SAT).max(0.0),
            }
        }
    }
}

const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.2;

/// The state an element's voltages call for.
fn next_state(e: &Element, state: State, v: &dyn Fn(usize) -> f64) -> State {
    match *e {
        Element::Resistor { .. } => State::On,
        Element::Diode { anode, cathode, vf } => {
            let vd = v(anode) - v(cathode);
            match state {
                State::Off if vd > vf => State::On,
                State::On if diode_amps(vd, vf) < 0.0 => State::Off,
                s => s,
            }
        }
        Element::Bjt { b, c, e, pnp, hfe } => {
            let s = if pnp { -1.0 } else { 1.0 };
            let vbe = s * (v(b) - v(e));
            let vce = s * (v(c) - v(e));
            let ib = diode_amps(vbe, VBE);
            match state {
                State::Off if vbe > VBE => State::On,
                State::Off => State::Off,
                _ if ib < 0.0 => State::Off,
                State::On if vce < VCE_SAT => State::Saturated,
                State::Saturated if diode_amps(vce, VCE_SAT) > hfe * ib => State::On,
                s => s,
            }
        }
    }
}

/// Solve the network for the unknown nets' voltages: `G v = i` by
/// Gaussian elimination. `None` if it can't be.
fn nodal(
    elements: &[(Vec<Uuid>, Element)],
    states: &[State],
    held: &HashMap<usize, f64>,
    column: &HashMap<usize, usize>,
    n: usize,
) -> Option<Vec<f64>> {
    let mut g = vec![vec![0.0; n]; n];
    let mut rhs = vec![0.0; n];
    for (i, row) in g.iter_mut().enumerate() {
        row[i] += G_LEAK;
    }
    // Current `coef · V(net)` leaving node `row`.
    let mut add = |row: usize, net: usize, coef: f64| {
        let Some(&r) = column.get(&row) else {
            return;
        };
        match column.get(&net) {
            Some(&c) => g[r][c] += coef,
            None => rhs[r] -= coef * held.get(&net).copied().unwrap_or(0.0),
        }
    };
    // A fixed current leaving `row` (as `rhs` holds what flows in).
    let mut fixed: Vec<(usize, f64)> = Vec::new();
    let conductance = |add: &mut dyn FnMut(usize, usize, f64), a: usize, b: usize, s: f64| {
        add(a, a, s);
        add(a, b, -s);
        add(b, b, s);
        add(b, a, -s);
    };
    for ((_, e), &state) in elements.iter().zip(states) {
        match *e {
            Element::Resistor { a, b, ohms } => conductance(&mut add, a, b, 1.0 / ohms),
            Element::Diode { anode, cathode, vf } => {
                if state == State::Off {
                    conductance(&mut add, anode, cathode, G_LEAK);
                } else {
                    // I = (Va - Vk - vf) / R_ON from anode to cathode.
                    conductance(&mut add, anode, cathode, 1.0 / R_ON);
                    fixed.push((anode, -vf / R_ON));
                    fixed.push((cathode, vf / R_ON));
                }
            }
            Element::Bjt { b, c, e, pnp, hfe } => {
                let s = if pnp { -1.0 } else { 1.0 };
                let g_on = 1.0 / R_ON;
                match state {
                    State::Off => {
                        conductance(&mut add, b, e, G_LEAK);
                        conductance(&mut add, c, e, G_LEAK);
                    }
                    State::On | State::Saturated => {
                        // Base-emitter: Ib = s·(s·(Vb - Ve) - VBE)·g_on out of b.
                        conductance(&mut add, b, e, g_on);
                        fixed.push((b, -s * VBE * g_on));
                        fixed.push((e, s * VBE * g_on));
                        if state == State::On {
                            // Ic = hfe·Ib from c to e (for an NPN).
                            let gm = hfe * g_on;
                            add(c, b, gm);
                            add(c, e, -gm);
                            add(e, b, -gm);
                            add(e, e, gm);
                            fixed.push((c, -s * hfe * VBE * g_on));
                            fixed.push((e, s * hfe * VBE * g_on));
                        } else {
                            conductance(&mut add, c, e, g_on);
                            fixed.push((c, -s * VCE_SAT * g_on));
                            fixed.push((e, s * VCE_SAT * g_on));
                        }
                    }
                }
            }
        }
    }
    for (net, amps) in fixed {
        if let Some(&r) = column.get(&net) {
            rhs[r] -= amps;
        }
    }
    gauss(g, rhs)
}

fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let pivot = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[pivot][k].abs() < 1e-30 {
            return None;
        }
        a.swap(k, pivot);
        b.swap(k, pivot);
        for i in k + 1..n {
            let f = a[i][k] / a[k][k];
            if f == 0.0 {
                continue;
            }
            for j in k..n {
                a[i][j] -= f * a[k][j];
            }
            b[i] -= f * b[k];
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let sum: f64 = (k + 1..n).map(|j| a[k][j] * x[j]).sum();
        x[k] = (b[k] - sum) / a[k][k];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}
