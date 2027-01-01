//! Suggested routes (P5): the new router's way for each connection asked
//! for, each round the ones before, ready to show as ghosts and accept;
//! and, for one it can't route, why, in plain words, with a fix to try
//! where there's one ("A track needs 0.65 mm between U3 pad 2 and U3 pad 3;
//! there's 0.40 mm", "Move J1 0.3 mm right").
//!
//! Words used in the app, where the module's name doesn't say:
//!
//! - Compare's ways and Best of all's: `candidates.rs`; tree search:
//!   `mcts.rs`; push fallback: `push.rs`; Paint layer: `paint.rs`
//! - the Route and Improve buttons' runs, and the server's: `job.rs`
//! - Route, Improve and Combine as one run: `improve/thorough.rs`; Combine is
//!   breeding: `improve/population.rs`
//! - Shorten Tracks: `improve/shorten.rs`; Swap all: `improve/swap_all.rs`
//! - the last pass over what a run hands over: `improve/spare.rs` (copper it can
//!   do without), `improve/turns.rs` (needless turns), `improve/neaten.rs`
//!   (neater for nothing), `improve/neaten/bundle.rs` (Looks: neater)

mod breaks;
mod bus;
mod candidates;
mod crew;
mod improve;
pub mod job;
mod mcts;
mod mend;
mod negotiate;
mod nudge;
mod paint;
pub mod pair;
mod pour_link;
mod push;
mod rematch;
mod reroute;
mod rip_up;
mod run_ahead;
mod shared_pour;
mod sketch;
#[cfg(test)]
mod tests;

pub use crate::engine::{cost, route_along, route_with};
pub use crate::request::{diagnose, setup, MoveFix, Request, Setup, Why};
pub use bus::{bus_bundles, suggest_bus, Bused, BUS_LEAST, BUS_TRUNK_LEAST};
pub use candidates::{
    best_first, candidates_among, candidates_each, candidates_every, candidates_every_from,
    candidates_using, figures_of, lay_best_again, ways_tried, Candidate, Resume, BUS_SHARE,
    MCTS_SHARE, MEND_SHARE, PATHFINDER_SHARE, RE_LAY_SHARE,
};
pub use improve::{
    breed, free_play, improve, improve_steps, laid_in_bundles, laid_neatly, scope_steps,
    shorten_steps, slid_at_random, suggestions_with_fewer_turns, swap_all, thorough, BoardScore,
    Bred, Breed, CrossOutcome, CrossPair, CrossTrials, Doing, Effort, FreePlay, Improve, Improved,
    Population, Progress, Scope, Shorten, Start, SwapDoing, SwapStage, SwappedAll, SwapsJudged,
    Thorough, Worthy,
};
pub use mcts::{suggest_mcts, Searched, MCTS_KNOT};
pub use negotiate::{suggest_negotiated, Negotiated};
pub use nudge::{nudge, nudge_using, nudge_with};
pub use paint::{paint_layer, paint_layer_using, paint_with, Painted};
pub use pour_link::{cost, plan_connection, plan_connection_along, plan_connection_in, Pours};
pub use push::plan_pushing;
pub use rematch::{Loosened, Rematch, Rematched};
pub use reroute::{
    for_issues, reroute, reroute_each, reroute_using, widen_where_clear, widenings, PourEnd,
    Reroute,
};
pub use rip_up::suggest_rip_up;
pub use shared_pour::{sharing, Sharing};
pub use sketch::{picked, sketch, sketch_each, sketch_using};

use std::collections::HashMap;

use crate::band::Style;
use crate::connections::End;
use crate::engine::{self, Job, Run};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::laid::pad_ref;
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::request::{end_layers, end_pads};
use crate::route::Router;
use crate::rules::{guessed_base, net_style};
use crate::topo::Steer;

/// A suggestion: a connection, and its route or why there's none.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub from: End,
    pub to: End,
    pub result: Result<Laying, Why>,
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
