//! Calculators on parts (S9): small circuits recognised on the schematic,
//! with the figures that matter worked out from the parts' values (and the
//! voltages [`crate::dc`] finds), updating as the values change.
//!
//! - **Divider:** a net joined by exactly two resistors (and no diode),
//!   one of them to ground or both to known voltages: its ratio, the
//!   voltage out (unloaded), its source resistance, and with a capacitor
//!   from the middle to a held net, the cut-off that makes.
//! - **RC low-pass:** a net with one resistor in and a capacitor to a held
//!   net (ground or a rail): its cut-off, 1 / (2πRC), and time constant.
//! - **RC high-pass:** a net with one capacitor in and a resistor to a held
//!   net: the same figures.
//! - **LED resistor:** an LED and one resistor alone on a net between them:
//!   the LED's current from the voltages either side, the power in the
//!   resistor, and the resistor for a few usual currents.

use std::collections::HashMap;
use std::f64::consts::PI;

use uuid::Uuid;

use crate::dc::{element, fitted, Element, Values};
use crate::knowledge::{parse_value, show_value};
use crate::model::Drawing;
use crate::netlist::Netlist;

/// A circuit recognised, and what it works out to.
#[derive(Clone, Debug, PartialEq)]
pub struct Calc {
    /// Every unit of every part in it, to show it with each.
    pub parts: Vec<Uuid>,
    /// "Divider R1, R2", "Low-pass R3, C2", "LED D1 with R4".
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Resistor(f64),
    Capacitor(f64),
    Led {
        anode: usize,
        cathode: usize,
        vf: f64,
    },
}

/// A part the calculators know: its units, reference, what it is and the
/// two nets it joins.
struct Comp {
    units: Vec<Uuid>,
    reference: String,
    what: What,
    nets: (usize, usize),
}

impl Comp {
    fn other(&self, net: usize) -> usize {
        if self.nets.0 == net {
            self.nets.1
        } else {
            self.nets.0
        }
    }

    fn ohms(&self) -> Option<f64> {
        match self.what {
            What::Resistor(r) => Some(r),
            _ => None,
        }
    }

    fn farads(&self) -> Option<f64> {
        match self.what {
            What::Capacitor(c) => Some(c),
            _ => None,
        }
    }
}

fn comps(drawing: &Drawing, netlist: &Netlist) -> Vec<Comp> {
    let mut out = Vec::new();
    for (part, value) in fitted(drawing, netlist) {
        let prefix = part.info.prefix.trim().to_uppercase();
        let what = match prefix.as_str() {
            "C" => {
                let (Some(a), Some(b)) = (part.pin(&[], Some(1)), part.pin(&[], Some(2))) else {
                    continue;
                };
                match parse_value(&value, "f") {
                    Some(f) if f > 0.0 => (What::Capacitor(f), (a, b)),
                    _ => continue,
                }
            }
            _ => match element(&part, &value) {
                Some(Element::Resistor { a, b, ohms }) if prefix == "R" => {
                    (What::Resistor(ohms), (a, b))
                }
                Some(Element::Diode { anode, cathode, vf })
                    if prefix == "LED" || part.says(&value).contains("LED") =>
                {
                    (What::Led { anode, cathode, vf }, (anode, cathode))
                }
                _ => continue,
            },
        };
        if what.1 .0 == what.1 .1 {
            continue;
        }
        out.push(Comp {
            units: part.units.clone(),
            reference: part.info.reference(),
            what: what.0,
            nets: what.1,
        });
    }
    out
}

fn ohms(r: f64) -> String {
    show_value(r, "Ω")
}

fn volts(v: f64) -> String {
    if v.abs() < 5e-4 {
        "0 V".into()
    } else {
        format!("{v:.2} V")
    }
}

/// 1 / (2πRC), and RC.
fn rc_lines(r: f64, c: f64) -> Vec<String> {
    vec![
        format!("Cut-off {}", show_value(1.0 / (2.0 * PI * r * c), "Hz")),
        format!("Time constant {}", show_value(r * c, "s")),
    ]
}

/// The circuits recognised in `drawing`, with `values` its DC operating
/// point (for the voltages).
pub fn calculators(drawing: &Drawing, netlist: &Netlist, values: &Values) -> Vec<Calc> {
    let comps = comps(drawing, netlist);
    let mut on: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, comp) in comps.iter().enumerate() {
        on.entry(comp.nets.0).or_default().push(i);
        on.entry(comp.nets.1).or_default().push(i);
    }
    let held = |net: usize| values.held.contains(&net);
    let ground = |net: usize| held(net) && values.volts.get(&net).is_some_and(|v| v.abs() < 1e-9);
    let v = |net: usize| values.volts.get(&net).copied();

    let mut out = Vec::new();
    let mut nets: Vec<usize> = on.keys().copied().collect();
    nets.sort_unstable();
    for net in nets {
        if held(net) {
            continue;
        }
        let here = &on[&net];
        let rs: Vec<&Comp> = here
            .iter()
            .map(|&i| &comps[i])
            .filter(|c| c.ohms().is_some())
            .collect();
        let cs: Vec<&Comp> = here
            .iter()
            .map(|&i| &comps[i])
            .filter(|c| c.farads().is_some())
            .collect();
        let leds: Vec<&Comp> = here
            .iter()
            .map(|&i| &comps[i])
            .filter(|c| matches!(c.what, What::Led { .. }))
            .collect();
        // Capacitors from here to a held net.
        let held_cs: Vec<&&Comp> = cs.iter().filter(|c| held(c.other(net))).collect();
        let held_c: f64 = held_cs.iter().filter_map(|c| c.farads()).sum();

        if rs.len() == 2 && leds.is_empty() {
            if let Some(calc) = divider(net, rs[0], rs[1], &held_cs, held_c, &ground, &v) {
                out.push(calc);
            }
        } else if rs.len() == 1
            && leds.is_empty()
            && !held_cs.is_empty()
            && cs.len() == held_cs.len()
        {
            let r = rs[0];
            let mut parts = r.units.clone();
            let names: Vec<&str> = held_cs.iter().map(|c| c.reference.as_str()).collect();
            for c in &held_cs {
                parts.extend(c.units.iter().copied());
            }
            let mut lines = rc_lines(r.ohms().unwrap_or(0.0), held_c);
            if held_cs.len() > 1 {
                lines.push(format!(
                    "{} together: {}",
                    names.join(" + "),
                    show_value(held_c, "F")
                ));
            }
            out.push(Calc {
                parts,
                title: format!("Low-pass {}, {}", r.reference, names.join(", ")),
                lines,
            });
        } else if rs.len() == 1
            && cs.len() == 1
            && leds.is_empty()
            && held(rs[0].other(net))
            && !held(cs[0].other(net))
        {
            let (r, c) = (rs[0], cs[0]);
            let mut parts = c.units.clone();
            parts.extend(r.units.iter().copied());
            out.push(Calc {
                parts,
                title: format!("High-pass {}, {}", c.reference, r.reference),
                lines: rc_lines(r.ohms().unwrap_or(0.0), c.farads().unwrap_or(0.0)),
            });
        } else if rs.len() == 1 && leds.len() == 1 && cs.is_empty() {
            if let Some(calc) = led_resistor(net, rs[0], leds[0], &v) {
                out.push(calc);
            }
        }
    }
    out
}

fn divider(
    mid: usize,
    a: &Comp,
    b: &Comp,
    held_cs: &[&&Comp],
    held_c: f64,
    ground: &dyn Fn(usize) -> bool,
    v: &dyn Fn(usize) -> Option<f64>,
) -> Option<Calc> {
    let (na, nb) = (a.other(mid), b.other(mid));
    if na == nb {
        return None;
    }
    // The bottom resistor: the one to ground, else to the lower voltage.
    let (top, bottom) = if ground(nb) {
        (a, b)
    } else if ground(na) {
        (b, a)
    } else {
        match (v(na), v(nb)) {
            (Some(x), Some(y)) if x >= y => (a, b),
            (Some(_), Some(_)) => (b, a),
            _ => return None,
        }
    };
    let (rt, rb) = (top.ohms()?, bottom.ohms()?);
    let ratio = rb / (rt + rb);
    let mut lines = vec![format!(
        "Ratio {ratio:.3}: {} / ({} + {})",
        bottom.reference, top.reference, bottom.reference
    )];
    if let (Some(vt), Some(vb)) = (v(top.other(mid)), v(bottom.other(mid))) {
        let out = vb + (vt - vb) * ratio;
        lines.push(format!("{} in, {} out (unloaded)", volts(vt), volts(out)));
    }
    let source = rt * rb / (rt + rb);
    lines.push(format!("Source resistance {}", ohms(source)));
    let mut parts = top.units.clone();
    parts.extend(bottom.units.iter().copied());
    if !held_cs.is_empty() {
        let names: Vec<&str> = held_cs.iter().map(|c| c.reference.as_str()).collect();
        lines.push(format!(
            "With {}: cut-off {}",
            names.join(" + "),
            show_value(1.0 / (2.0 * PI * source * held_c), "Hz")
        ));
        for c in held_cs {
            parts.extend(c.units.iter().copied());
        }
    }
    Some(Calc {
        parts,
        title: format!("Divider {}, {}", top.reference, bottom.reference),
        lines,
    })
}

fn led_resistor(
    net: usize,
    r: &Comp,
    led: &Comp,
    v: &dyn Fn(usize) -> Option<f64>,
) -> Option<Calc> {
    let What::Led { anode, cathode, vf } = led.what else {
        return None;
    };
    let ohms_r = r.ohms()?;
    let far = r.other(net);
    // The voltage left across the resistor.
    let (supply, ground_side) = if net == anode {
        (v(far)?, v(cathode)?)
    } else {
        (v(anode)?, v(far)?)
    };
    let across = supply - vf - ground_side;
    let mut lines = Vec::new();
    let mut parts = led.units.clone();
    parts.extend(r.units.iter().copied());
    if across <= 0.0 {
        lines.push(format!(
            "Too little voltage to light it: {} between them, {} Vf",
            volts(supply - ground_side),
            volts(vf)
        ));
    } else {
        let amps = across / ohms_r;
        lines.push(format!(
            "LED current {}: {} across {}",
            show_value(amps, "A"),
            volts(across),
            ohms(ohms_r)
        ));
        lines.push(format!(
            "{} dissipates {}",
            r.reference,
            show_value(amps * amps * ohms_r, "W")
        ));
        let for_each: Vec<String> = [2e-3, 5e-3, 10e-3, 20e-3]
            .iter()
            .map(|&i| format!("{}: {}", show_value(i, "A"), ohms(across / i)))
            .collect();
        lines.push(format!("For {}", for_each.join(", ")));
    }
    Some(Calc {
        parts,
        title: format!("LED {} with {}", led.reference, r.reference),
        lines,
    })
}
