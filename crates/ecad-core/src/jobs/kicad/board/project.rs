//! A board's rules as a KiCad project file (`.kicad_pro`, JSON), to go beside
//! the board `write.rs` makes: `rules.rs` the other way round. The fab's
//! minimums are the board's constraints, and each net is in a class with the
//! width and gap its rules come to here, whatever they come from.
//!
//! KiCad has one least gap for all copper, one for every hole and one least
//! ring, where eCad tells pads, vias and bare holes apart. The least of each
//! is written, so nothing eCad allows is an error there, but for a part's pads
//! near its own bare holes, which eCad leaves to its footprint.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::board::Board;
use crate::model::Drawing;
use crate::net_props::BaseClass;
use crate::netlist::Netlist;
use crate::rules::{class_values, guessed_base, net_rules, NetLimits};

/// The class KiCad puts every net in, whose priority is the last.
const DEFAULT: &str = "Default";
const LAST: i64 = i32::MAX as i64;

/// A net class's numbers, millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Values {
    width: f64,
    gap: f64,
    /// The gap between the two nets of a differential pair.
    pair: Option<f64>,
}

/// The rules of `board`, `drawing`'s, as a `.kicad_pro`'s text.
pub(super) fn project(drawing: &Drawing, board: &Board, netlist: &Netlist) -> String {
    let limits = board.limits();
    let pairs = NetLimits::new(drawing, netlist, board);
    let (width, gap) = class_values(drawing, board, BaseClass::Signal.name());
    let usual = Values {
        width: width.max(limits.track),
        gap: gap.max(limits.gap),
        pair: None,
    };

    // The drawing's own classes come whether or not a net is in them.
    let mut classes: Vec<(String, Values)> = vec![(DEFAULT.to_string(), usual)];
    for class in &drawing.net_classes {
        let (width, gap) = class_values(drawing, board, &class.name);
        let values = Values {
            width: width.max(limits.track),
            gap: gap.max(limits.gap),
            pair: None,
        };
        add(&mut classes, &class.name, values);
    }
    let mut assigned: BTreeMap<&str, Value> = BTreeMap::new();
    for (n, net) in netlist.nets.iter().enumerate() {
        let rules = net_rules(drawing, board, &net.name, guessed_base(drawing, net));
        let values = Values {
            width: rules.track_width.value,
            gap: rules.clearance.value,
            pair: pairs.partner(n).and_then(|other| pairs.pair_gap(n, other)),
        };
        if values == usual && rules.class == BaseClass::Signal.name() {
            continue;
        }
        let class = add(&mut classes, &rules.class, values);
        assigned.insert(&net.name, json!([class]));
    }

    let least_gap = classes
        .iter()
        .map(|(_, v)| v.gap)
        .fold(f64::INFINITY, f64::min);
    let (via, drill) = board.new_via();
    // A fab's ring is for parts' holes: a via may have less.
    let small = board.smaller_via().unwrap_or((via, drill));
    let ring = [(via, drill), small]
        .into_iter()
        .map(|(across, hole)| (across - hole) / 2.0)
        .fold(limits.ring, f64::min);
    // With no gap of its own, a bare hole has the plated ones', but KiCad asks
    // it of vias' holes too, which a thin ring may leave nearer to copper.
    let by_via = ring + limits.via_gap.max(least_gap);
    let bare = limits.bare_hole.unwrap_or(limits.hole_track.min(by_via));
    let hole = limits.plated_hole.map_or(bare, |plated| plated.min(bare));
    let copper = [
        limits.gap,
        limits.pad_gap,
        limits.via_gap,
        limits.hole_track,
    ];

    let classes: Vec<Value> = classes
        .iter()
        .enumerate()
        .map(|(i, (name, values))| {
            // In order by name, like the rest here: whether serde_json sorts
            // them itself depends on what else is in the build.
            let mut class: BTreeMap<&str, Value> = BTreeMap::new();
            class.insert("name", json!(name));
            let priority = if i == 0 { LAST } else { i as i64 - 1 };
            class.insert("priority", json!(priority));
            class.insert("track_width", mm(values.width));
            class.insert("clearance", mm(values.gap));
            class.insert("diff_pair_width", mm(values.width));
            class.insert("diff_pair_gap", mm(values.pair.unwrap_or(values.gap)));
            // The rest of a class may be left to Default, which needs it all.
            if i == 0 {
                class.insert("via_diameter", mm(via));
                class.insert("via_drill", mm(drill));
                class.insert("microvia_diameter", json!(0.3));
                class.insert("microvia_drill", json!(0.1));
                class.insert("wire_width", json!(6));
                class.insert("bus_width", json!(12));
                class.insert("line_style", json!(0));
            }
            json!(class)
        })
        .collect();
    let project = json!({
        "board": {
            "design_settings": {
                "meta": { "version": 2 },
                "rules": {
                    "min_clearance": mm(copper.into_iter().fold(f64::INFINITY, f64::min)),
                    "min_copper_edge_clearance": mm(limits.edge),
                    "min_hole_clearance": mm(hole),
                    "min_hole_to_hole": mm(limits.hole_gap),
                    // A pad need only be joined to its pour.
                    "min_resolved_spokes": 1,
                    "min_through_hole_diameter": mm(limits.drill),
                    "min_track_width": mm(limits.track),
                    "min_via_annular_width": mm(ring),
                    "min_via_diameter": mm(limits.via_diameter),
                },
            },
        },
        "meta": { "version": 3 },
        "net_settings": {
            "classes": classes,
            "meta": { "version": 4 },
            "netclass_assignments": assigned,
            "netclass_patterns": [],
        },
    });
    format!("{project:#}\n")
}

/// The class called `name`, or about that, with `values`: one there already,
/// or a new one. Nets of a class may have rules of their own, which in KiCad
/// takes a class each: "Power", "Power 2".
fn add(classes: &mut Vec<(String, Values)>, name: &str, values: Values) -> String {
    let mut n = 1;
    loop {
        let called = if n == 1 {
            name.to_string()
        } else {
            format!("{name} {n}")
        };
        match classes.iter().find(|(known, _)| *known == called) {
            Some((_, known)) if *known == values && called != DEFAULT => return called,
            Some(_) => n += 1,
            None => {
                classes.push((called.clone(), values));
                return called;
            }
        }
    }
}

/// Millimetres to KiCad's nanometre.
fn mm(value: f64) -> Value {
    json!((value * 1e6).round() / 1e6)
}
