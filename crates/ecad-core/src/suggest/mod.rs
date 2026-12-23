//! Suggested routes (P5): the new router's way for each connection asked
//! for, each round the ones before, ready to show as ghosts and accept;
//! and, for one it can't route, why, in plain words, with a fix to try
//! where there's one ("A track needs 0.65 mm between U3 pad 2 and U3 pad 3;
//! there's 0.40 mm", "Move J1 0.3 mm right").

mod breaks;
mod bus;
mod candidates;
pub mod cost;
mod crew;
mod improve;
pub mod job;
mod mcts;
pub(crate) mod neck;
mod negotiate;
mod nudge;
mod overlap;
mod paint;
pub mod pair;
mod pour_link;
mod push;
mod reroute;
mod rip_up;
mod sketch;
#[cfg(test)]
mod tests;
mod why;

pub use bus::{bus_bundles, suggest_bus, Bused, BUS_LEAST, BUS_TRUNK_LEAST};
pub use candidates::{
    best_first, candidates_among, candidates_each, candidates_every, candidates_every_from,
    candidates_using, figures_of, ways_tried, Candidate, Resume, BUS_SHARE, MCTS_SHARE,
    PATHFINDER_SHARE,
};
pub use improve::{
    breed, improve, improve_steps, shorten_steps, BoardScore, Bred, Breed, CrossOutcome, CrossPair,
    CrossTrials, Improve, Improved, Population, Shorten,
};
pub use mcts::{suggest_mcts, Searched, MCTS_KNOT};
pub use negotiate::{suggest_negotiated, Negotiated};
pub use nudge::{nudge, nudge_using, nudge_with};
pub use paint::{paint_layer, paint_layer_using, paint_with, Painted};
pub use pour_link::{cost, plan_connection, plan_connection_along, plan_connection_in, Pours};
pub use push::plan_pushing;
pub use reroute::{
    for_issues, reroute, reroute_each, reroute_using, widen_where_clear, widenings, PourEnd,
    Reroute,
};
pub use rip_up::suggest_rip_up;
pub use sketch::{picked, sketch, sketch_each, sketch_using};
pub use why::diagnose;

use std::collections::HashMap;

use uuid::Uuid;

use crate::band::Style;
use crate::board::CopperLayer;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::connections::End;
use crate::engine::{self, Job, Run};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::laid::{Laying, PadRef};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
use crate::rules::{guessed_base, net_style};
use crate::topo::Steer;

/// The vias the new router adds (diameter and drill, millimetres), unless
/// the fab's least are bigger.
const VIA: (f64, f64) = (0.6, 0.3);

/// Why a route couldn't be found, where, and what might fix it.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub reason: String,
    /// Where it got stuck, board millimetres.
    pub at: Option<Pt>,
    pub fix: Option<MoveFix>,
}

impl Why {
    pub(crate) fn plain(reason: &str) -> Self {
        Self {
            reason: reason.to_string(),
            at: None,
            fix: None,
        }
    }
}

/// A fix to try: move a footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveFix {
    pub placement: Uuid,
    /// How far, board millimetres.
    pub by: Pt,
    /// In plain words: "Move J1 0.3 mm right".
    pub label: String,
}

/// A route asked for: from and to, on the layers given (a bitmask), or on
/// the pad's there when none are, `width` wide or its net's width.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Request {
    pub from: Pt,
    pub from_layers: Option<u32>,
    pub to: Pt,
    pub to_layers: Option<u32>,
    pub width: Option<f64>,
}

/// What the router needs of the board besides its copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub outline: Vec<Pt>,
    pub stack: Vec<CopperLayer>,
    /// The board's track width, for copper on no net with a width.
    pub track_width: f64,
    /// Its vias' diameter and drill.
    pub via: (f64, f64),
}

/// A suggestion: a connection, and its route or why there's none.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub from: End,
    pub to: End,
    pub result: Result<Laying, Why>,
}

/// The pads centred at `at`: usually one, but footprints on both faces
/// can put a pad on each at one spot.
fn pads_at(copper: &BoardCopper, at: Pt) -> impl Iterator<Item = usize> + '_ {
    copper
        .pads
        .iter()
        .enumerate()
        .filter(move |(_, pad)| pad.center.distance(at) < 1e-6)
        .map(|(i, _)| i)
}

/// The pads a connection from `a` to `b` joins: of the pads centred at
/// each, a pair on one net when there is one (footprints on both faces can
/// stack pads of different nets at one spot), else the first at each. Of
/// such pairs, two pads not joined yet come first: footprints on both
/// faces can also stack two pads of one net at one spot, a connection with
/// `a` and `b` the same that only a via makes, never one pad twice.
pub(crate) fn end_pads(copper: &BoardCopper, a: Pt, b: Pt) -> (Option<usize>, Option<usize>) {
    let pair = |apart: bool| {
        pads_at(copper, a).find_map(|i| {
            let net = copper.pads[i].net?;
            pads_at(copper, b)
                .find(|&j| {
                    copper.pads[j].net == Some(net)
                        && (!apart || copper.group[i] != copper.group[j])
                })
                .map(|j| (Some(i), Some(j)))
        })
    };
    pair(true)
        .or_else(|| pair(false))
        .unwrap_or((pads_at(copper, a).next(), pads_at(copper, b).next()))
}

/// The pad centred at `at` on any of `layers` (a bitmask), as a reference
/// that moves with its footprint.
pub(crate) fn pad_ref(copper: &BoardCopper, at: Pt, layers: u32) -> Option<PadRef> {
    pads_at(copper, at)
        .find(|&i| copper.pads[i].layers & layers != 0)
        .map(|i| PadRef {
            placement: copper.pads[i].placement,
            pad: copper.pads[i].index,
        })
}

/// The copper layers (a bitmask) of the pads a connection from `a` to `b`
/// joins (see [`end_pads`]); the top for an end that isn't a pad.
pub(crate) fn end_layers(copper: &BoardCopper, a: Pt, b: Pt) -> (u32, u32) {
    let (x, y) = end_pads(copper, a, b);
    let layers =
        |p: Option<usize>| p.map_or(layer_bit(CopperLayer::Top), |p| copper.pads[p].layers);
    (layers(x), layers(y))
}

/// Where a route ending at pad `pad` ends when a via of the pad's net is
/// in it already, and the copper layers (a bitmask) it may end on there:
/// the via joins the pad to every layer it's on, so the route reaches it
/// on any of them with no via of its own (where it would add a second via
/// beside the first, with a stub of track to the pad's middle). A via
/// whose copper covers the pad's middle is ended at there (with the layers
/// of every such via); else the one nearest the middle, at its own centre.
/// `None` when there's none.
pub(crate) fn pad_via(router: &Router, pad: usize) -> Option<(Pt, u32)> {
    let copper = router.copper();
    let site = &copper.pads[pad];
    let net = site.net?;
    let base = copper.track_base() + copper.tracks.len();
    let vias: Vec<_> = copper
        .vias
        .iter()
        .enumerate()
        .filter(|(v, via)| site.contains(via.at) && router.start_of(base + v).net == Some(net))
        .map(|(_, via)| via)
        .collect();
    let over = vias
        .iter()
        .filter(|via| via.at.distance(site.center) <= via.diameter / 2.0)
        .fold(0, |layers, via| layers | via.layers());
    if over != 0 {
        return Some((site.center, over));
    }
    vias.iter()
        .min_by(|a, b| {
            a.at.distance(site.center)
                .total_cmp(&b.at.distance(site.center))
        })
        .map(|via| (via.at, via.layers()))
}

/// The route `request` asks for, round the copper `router` knows, styled by
/// `style_of` its net; or why there's none.
pub fn route_with(
    router: &Router,
    setup: &Setup,
    style_of: impl Fn(usize) -> Style + Sync,
    request: Request,
) -> Result<Laying, Why> {
    route_along(router, setup, style_of, request, Steer::default())
}

/// The route `request` asks for as [`route_with`] finds it, steered by
/// `steer` (a guide to keep near, a layer painted on). With no way at its
/// net's width, one with narrow ends at its pads ([`neck`]), unless
/// `steer` says full width only.
pub fn route_along(
    router: &Router,
    setup: &Setup,
    style_of: impl Fn(usize) -> Style + Sync,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    // Pads overlapping on opposite faces: one via in both makes it.
    if let Some(laying) = overlap::overlap_laying(router, setup, &style_of, request) {
        return Ok(laying);
    }
    let job = Job {
        router,
        setup,
        style_of: &style_of,
    };
    let engine = steer.engine.unwrap_or_else(engine::default_engine);
    engine.route(&job, request, steer).or_else(|why| {
        let narrow = (!steer.full_width)
            .then(|| neck::with_narrow_ends(&job, engine, request, steer))
            .flatten();
        narrow.ok_or(why)
    })
}

/// The hole of a new route's via, on a board with the fab's limits `fab`.
pub(crate) fn via_drill(fab: &crate::rules::FabLimits) -> f64 {
    VIA.1.max(fab.drill)
}

/// The board's setup in `drawing`, if it has a board.
pub fn setup(drawing: &Drawing) -> Option<Setup> {
    let page = drawing.board_page_index()?;
    let board = drawing.pages[page].board.as_ref()?;
    let limits = board.limits();
    Some(Setup {
        outline: board.outline.clone(),
        stack: CopperLayer::stack(board.layer_count),
        track_width: board.track_width,
        via: (VIA.0.max(limits.via_diameter), VIA.1.max(limits.drill)),
    })
}

/// The route `request` asks for on the board in `drawing` (whose nets are
/// `netlist`), in its net class's style; or why there's none.
pub fn plan_route(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    request: Request,
) -> Result<Laying, Why> {
    plan_route_with(drawing, footprints, netlist, request, Steer::default())
}

/// The route `request` asks for as [`plan_route`] finds it, steered by
/// `steer` (and routed by its engine).
pub fn plan_route_with(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let router = Router::new(drawing, footprints).ok_or_else(|| Why::plain("There's no board"))?;
    plan_route_in(&router, drawing, netlist, request, steer)
}

/// [`plan_route_with`] round the copper `router` knows (made from
/// `drawing`, and grown with what a run has laid since), rather than a
/// router made afresh.
pub fn plan_route_in(
    router: &Router,
    drawing: &Drawing,
    netlist: &Netlist,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let setup = setup(drawing).ok_or_else(|| Why::plain("There's no board"))?;
    route_along(router, &setup, style_of(drawing, netlist), request, steer)
}

/// The style each net's tracks are laid in on the board in `drawing`
/// (whose nets are `netlist`): its net class's.
fn style_of<'a>(drawing: &'a Drawing, netlist: &'a Netlist) -> impl Fn(usize) -> Style + Sync + 'a {
    |net: usize| {
        netlist
            .nets
            .get(net)
            .map(|n| net_style(drawing, &n.name, guessed_base(drawing, n)))
            .unwrap_or_default()
    }
}

/// The route `request` asks for along `runs`, a way found on Maze's grid
/// (by PathFinder), threaded onto the map round the copper `router` knows
/// and pulled tight, in its net class's style; or why it can't be.
pub(crate) fn lay_found(
    router: &Router,
    drawing: &Drawing,
    netlist: &Netlist,
    request: Request,
    runs: &[Run],
) -> Result<Laying, Why> {
    let setup = setup(drawing).ok_or_else(|| Why::plain("There's no board"))?;
    let style_of = style_of(drawing, netlist);
    let job = Job {
        router,
        setup: &setup,
        style_of: &style_of,
    };
    engine::lay_runs(&job, request, runs)
}

/// A suggestion for each of `wanted` (pairs of pads) on the board in
/// `drawing`, in turn, each round the ones before; on a net with a pour,
/// through the pour where that's shorter. One an earlier one (or the pour)
/// already joined is left out.
pub fn suggest(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
) -> Vec<Suggestion> {
    let mut out = Vec::new();
    suggest_each(drawing, footprints, wanted, &mut |s| {
        out.push(s);
        true
    });
    out
}

/// [`suggest`], handing each suggestion to `each` as soon as it's worked
/// out; it stops when `each` says not to go on.
pub fn suggest_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    suggest_steered(drawing, footprints, wanted, Steer::default(), each);
}

/// [`suggest_each`], each track steered by `steer`.
pub fn suggest_steered(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    steer: Steer<'_>,
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    let mut router = Router::new(&drawing, footprints);
    let mut pours = Pours::default();
    for (from, to) in wanted {
        if joined(&drawing, footprints, &mut pours, from.at, to.at) {
            continue;
        }
        let request = Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        };
        let result = match &router {
            Some(router) => plan_connection_in(
                router, &drawing, footprints, &netlist, &mut pours, request, steer,
            ),
            None => Err(Why::plain("There's no board")),
        };
        if let Ok(laying) = &result {
            pours.put(&mut drawing, laying);
            grow(&mut router, &drawing, footprints, laying, request);
        }
        let go_on = each(Suggestion {
            from: from.clone(),
            to: to.clone(),
            result,
        });
        if !go_on {
            return;
        }
    }
}

/// Grow `router` with `laying`, the route `request` asked for, just put on
/// the board in `drawing`; made again from `drawing` if its `from` isn't a
/// pad (each end of a laying is one, so that shouldn't happen).
pub(crate) fn grow(
    router: &mut Option<Router>,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    laying: &Laying,
    request: Request,
) {
    let Some(grown) = router.as_mut() else {
        return;
    };
    match end_pads(grown.copper(), request.from, request.to).0 {
        Some(pad) => grown.lay(laying, pad),
        None => *router = Router::new(drawing, footprints),
    }
}

/// Whether the pads centred at `a` and `b` on the board in `drawing` are
/// joined already, by copper or a pour.
pub fn joined(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    pours: &mut Pours,
    a: Pt,
    b: Pt,
) -> bool {
    let copper = if pours.reach(drawing, footprints, a, b) {
        pours.with_copper(drawing, footprints).1
    } else {
        pours.bare_copper(drawing, footprints)
    };
    match end_pads(copper, a, b) {
        (Some(x), Some(y)) => copper.group[x] == copper.group[y],
        _ => false,
    }
}

/// Put `laying` on the board in `drawing`: the copper it pushes aside
/// moved first, then its own copper and records.
pub fn put(drawing: &mut Drawing, laying: &Laying) {
    let Some(page) = drawing.board_page_index() else {
        return;
    };
    if let Some(board) = drawing.pages[page].board.as_mut() {
        board.put(laying);
    }
}

/// Put every suggestion that found a way on the board in `drawing`, in
/// turn. How many there were.
pub fn lay(drawing: &mut Drawing, suggestions: &[Suggestion]) -> usize {
    let mut laid = 0;
    for laying in suggestions.iter().filter_map(|s| s.result.as_ref().ok()) {
        put(drawing, laying);
        laid += 1;
    }
    laid
}
