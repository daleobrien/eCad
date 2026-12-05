//! Sketching a path (P5): a rough stroke drawn across several connections
//! routes them along it as a bundle. The stroke picks the connections it
//! crosses (unless some are chosen), and which side of each obstacle they
//! pass; they're routed in turn across the stroke, from one side to the
//! other, each round the ones before, so they lie side by side in pin
//! order rather than crossing.

use std::collections::HashMap;

use super::{plan_along, put, Request, Suggestion};
use crate::connections::End;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::topo::{Guide, Steer};

/// How far from the stroke the first route may stray for nothing.
const SLACK: f64 = 1.0;

/// How much more each route after the first may stray, as the bundle
/// widens beside the stroke.
const SPREAD: f64 = 0.8;

/// The connections among `wanted` whose straight line crosses `stroke`.
pub fn picked(wanted: &[(End, End)], stroke: &[Pt]) -> Vec<(End, End)> {
    let guide = Guide::new(stroke.to_vec(), SLACK);
    wanted
        .iter()
        .filter(|(from, to)| guide.crosses(from.at, to.at))
        .cloned()
        .collect()
}

/// Suggestions for `wanted` routed along `stroke` as a bundle, on the board
/// in `drawing`, in the order they lie across it. Each runs from the end
/// nearer the stroke's start.
pub fn sketch(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    stroke: &[Pt],
) -> Vec<Suggestion> {
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    let mut out = Vec::new();
    for (i, (from, to)) in in_order(wanted, stroke).into_iter().enumerate() {
        let guide = Guide::new(stroke.to_vec(), SLACK + SPREAD * i as f64);
        let request = Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        };
        let result = plan_along(
            &drawing,
            footprints,
            &netlist,
            request,
            Steer::guided(&guide),
        );
        if let Ok(laying) = &result {
            put(&mut drawing, laying);
        }
        out.push(Suggestion { from, to, result });
    }
    out
}

/// `wanted`, each turned to start from its end nearer the stroke's start,
/// in order across the stroke (right to left, going along it).
pub(super) fn in_order(wanted: &[(End, End)], stroke: &[Pt]) -> Vec<(End, End)> {
    let guide = Guide::new(stroke.to_vec(), SLACK);
    let mut out: Vec<(End, End)> = wanted
        .iter()
        .map(|(a, b)| {
            if guide.along(b.at) < guide.along(a.at) {
                (b.clone(), a.clone())
            } else {
                (a.clone(), b.clone())
            }
        })
        .collect();
    out.sort_by(|a, b| guide.side(a.0.at).total_cmp(&guide.side(b.0.at)));
    out
}
