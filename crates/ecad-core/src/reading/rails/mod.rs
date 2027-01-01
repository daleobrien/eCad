//! Rails: a power net seen as a supply. Its source (a regulator's output, a
//! connector or battery bringing power in) and its loads (the parts powered
//! from it), what each load draws and what the source can give, and the
//! total.
//!
//! A part says what it draws in its Current field (or, by pin, on its power
//! pins, when it takes power from more than one rail), and what it can give
//! in its Output current field, each like "15 mA" or "1.5 A". A part is the
//! rail's source if its pin on the rail is an output or named OUT, VOUT or
//! VO, or, taking no power from the rail, if it says what it can supply or
//! is a connector or battery (J, P, CN, BT); a load if it has a power pin on
//! the rail. A regulator on the rail draws what its own output rail draws,
//! besides its own. Parts that do neither — resistors, capacitors — aren't
//! listed.

mod parts;

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use self::parts::Physical;
pub use self::parts::{voltage_in_name, DRAW_FIELD, SUPPLY_FIELD};
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;

/// A part on a rail.
#[derive(Clone, Debug, PartialEq)]
pub struct RailPart {
    /// One of the part's units, to show it.
    pub part: Uuid,
    pub page: usize,
    /// Where it is, to show it.
    pub at: Pt,
    pub reference: String,
    /// What it draws (a load) or can give (a source), in amps, if it says.
    pub amps: Option<f64>,
    /// A load's draw is its part-wide figure shared between its rails.
    pub estimate: bool,
    /// The rails a load (a regulator) passes power on to, whose draw is in
    /// its own.
    pub feeds: Vec<String>,
}

/// A power net as a supply.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rail {
    /// The rail's voltage: set on the net, or read from its name (+3V3).
    pub voltage: Option<f64>,
    /// Whether the voltage was read from the name.
    pub voltage_from_name: bool,
    pub sources: Vec<RailPart>,
    pub loads: Vec<RailPart>,
}

impl Rail {
    /// What the loads that say draw, together, in amps.
    pub fn total(&self) -> f64 {
        self.loads.iter().filter_map(|load| load.amps).sum()
    }

    /// How many loads don't say what they draw.
    pub fn unknown(&self) -> usize {
        self.loads.iter().filter(|load| load.amps.is_none()).count()
    }

    /// What the sources can give together, if they all say.
    pub fn limit(&self) -> Option<f64> {
        if self.sources.is_empty() {
            return None;
        }
        self.sources.iter().map(|source| source.amps).sum()
    }

    /// Whether the loads draw more than the sources can give.
    pub fn overloaded(&self) -> bool {
        self.limit()
            .is_some_and(|limit| self.total() > limit + 1e-12)
    }
}

/// The rail that net `index` of `netlist` is.
pub fn rail(drawing: &Drawing, netlist: &Netlist, index: usize) -> Option<Rail> {
    rail_from(drawing, netlist, index, &mut BTreeSet::new())
}

/// [`rail`], not following regulators back onto rails in `seen` (so a loop
/// of them ends).
fn rail_from(
    drawing: &Drawing,
    netlist: &Netlist,
    index: usize,
    seen: &mut BTreeSet<usize>,
) -> Option<Rail> {
    let net = netlist.nets.get(index)?;
    seen.insert(index);
    let props = drawing.net_props(&net.name);
    let (voltage, voltage_from_name) = match props.voltage {
        Some(volts) => (Some(volts), false),
        None => {
            let read = net.is_named.then(|| voltage_in_name(&net.name)).flatten();
            (read, read.is_some())
        }
    };
    // Each physical part once, by its reference.
    let mut parts: BTreeMap<String, Physical> = BTreeMap::new();
    for pin in &net.pins {
        if let Some(found) = Physical::of(drawing, netlist, *pin) {
            parts.entry(found.info.reference()).or_insert(found);
        }
    }
    let mut rail = Rail {
        voltage,
        voltage_from_name,
        ..Rail::default()
    };
    for (reference, found) in parts {
        let entry = RailPart {
            part: found.part,
            page: found.page,
            at: found.at,
            reference,
            amps: None,
            estimate: false,
            feeds: Vec::new(),
        };
        if found.is_source(index) {
            rail.sources.push(RailPart {
                amps: found.limit(),
                ..entry
            });
            continue;
        }
        if !found.takes_on(index) {
            continue;
        }
        let own = found.own_draw(index);
        // A regulator draws what its output rails draw, too.
        let mut fed = 0.0;
        let mut feeds = Vec::new();
        for output in found.outputs_besides(index) {
            if seen.contains(&output) {
                continue;
            }
            if let Some(downstream) = rail_from(drawing, netlist, output, seen) {
                fed += downstream.total();
                feeds.push(netlist.nets[output].name.clone());
            }
        }
        let amps = match own {
            Some((amps, _)) => Some(amps + fed),
            None if !feeds.is_empty() => Some(fed),
            None => None,
        };
        rail.loads.push(RailPart {
            amps,
            estimate: own.is_some_and(|(_, estimate)| estimate),
            feeds,
            ..entry
        });
    }
    Some(rail)
}

#[cfg(test)]
mod tests;
