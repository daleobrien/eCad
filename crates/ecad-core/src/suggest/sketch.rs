//! Sketching a path (P5): a rough stroke drawn across several connections
//! routes them along it as a bundle. The stroke picks the connections it
//! crosses (unless some are chosen), and which side of each obstacle they
//! pass; they're routed in turn across the stroke, from one side to the
//! other, each round the ones before, so they lie side by side in pin
//! order rather than crossing. The two connections of a differential pair
//! in the bundle go as one ([`super::pair`]): the first leaving room for
//! its partner, the partner along it.

use std::collections::HashMap;

use super::{plan_route_with, put, Request, Suggestion};
use crate::board::CopperLayer;
use crate::connections::End;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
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
    let mut out = Vec::new();
    sketch_each(drawing, footprints, wanted, stroke, &mut |s| {
        out.push(s);
        true
    });
    out
}

/// [`sketch`], handing each suggestion to `each` as soon as it's worked
/// out; it stops when `each` says not to go on.
pub fn sketch_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    stroke: &[Pt],
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    sketch_using(drawing, footprints, wanted, stroke, None, each);
}

/// [`sketch_each`], each route laid by `engine` (`None` is the default
/// engine).
pub fn sketch_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    stroke: &[Pt],
    engine: Option<&'static dyn RouteEngine>,
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    let netlist = Netlist::new(drawing);
    let ordered = in_order(wanted, stroke);
    let partners = partners(drawing, footprints, &netlist, &ordered);
    let mut drawing = drawing.clone();
    let mut done = vec![false; ordered.len()];
    let mut i = 0;
    for k in 0..ordered.len() {
        if done[k] {
            continue;
        }
        done[k] = true;
        let (from, to) = ordered[k].clone();
        let guide = Guide::new(stroke.to_vec(), SLACK + SPREAD * i as f64);
        i += 1;
        if let Some(p) = partners[k].filter(|p| !done[*p]) {
            done[p] = true;
            i += 1;
            let go_on = super::pair::route_pair(
                &mut drawing,
                footprints,
                &netlist,
                (&ordered[k], &ordered[p]),
                Steer::guided(&guide).with_engine(engine),
                each,
            );
            if !go_on {
                return;
            }
            continue;
        }
        let request = Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        };
        let result = plan_route_with(
            &drawing,
            footprints,
            &netlist,
            request,
            Steer::guided(&guide).with_engine(engine),
        );
        if let Ok(laying) = &result {
            put(&mut drawing, laying);
        }
        if !each(Suggestion { from, to, result }) {
            return;
        }
    }
}

/// For each of `ordered`, the connection among them of the net it pairs
/// with whose ends lie nearest its own, if there is one.
fn partners(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    ordered: &[(End, End)],
) -> Vec<Option<usize>> {
    let Some(router) = Router::new(drawing, footprints) else {
        return vec![None; ordered.len()];
    };
    let nets: Vec<Option<usize>> = ordered
        .iter()
        .map(|(from, _)| router.start_at(from.at, CopperLayer::Top).net)
        .collect();
    matched(ordered, &nets, &crate::lengths::pairs(drawing, netlist))
}

/// For each of `ordered` (on nets `nets`), the connection among them of
/// the net it pairs with (by `pairs`) whose ends lie nearest its own.
pub(super) fn matched(
    ordered: &[(End, End)],
    nets: &[Option<usize>],
    pairs: &[(usize, usize)],
) -> Vec<Option<usize>> {
    let mut out = vec![None; ordered.len()];
    let partner_of = |n: usize| {
        pairs
            .iter()
            .find_map(|&(a, b)| (a == n).then_some(b).or((b == n).then_some(a)))
    };
    let apart = |a: &(End, End), b: &(End, End)| a.0.at.distance(b.0.at) + a.1.at.distance(b.1.at);
    for (k, net) in nets.iter().enumerate() {
        if out[k].is_some() {
            continue;
        }
        let Some(other) = net.and_then(partner_of) else {
            continue;
        };
        let nearest = (0..ordered.len())
            .filter(|&j| j != k && out[j].is_none() && nets[j] == Some(other))
            .min_by(|&x, &y| {
                apart(&ordered[k], &ordered[x]).total_cmp(&apart(&ordered[k], &ordered[y]))
            });
        if let Some(j) = nearest {
            out[k] = Some(j);
            out[j] = Some(k);
        }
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
