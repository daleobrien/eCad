//! Pushing aside in Route, Suggest and Best of all (R16b): a connection the
//! engine can't route is tried again on Maze's grid, where other nets'
//! copper that may move is soft. The way may run through the room that
//! copper needs (at a toll, [`PUSH_TOLL`]) but never over the copper
//! itself, so it can always be pushed to one side. The way is laid round
//! the copper that can't move, then the copper in its room is shoved aside
//! ([`crate::shove`]) and Design Check run, as for a click of the Route
//! tool. Maze finds the way whichever engine was chosen: only a grid can
//! be told what may be crossed at a price.

use std::collections::HashMap;

use super::{setup, style_of, Request, Why};
use crate::board_copper::layer_bit;
use crate::copper_index::{Item, Shape};
use crate::engine::{
    blocked_for, find_path, lay_runs, runs_of, Job, Ready, Run, Toll, Window, MAZE_MARGIN, NO_WAY,
};
use crate::footprint::Footprint;
use crate::geometry::{Pt, Rect};
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
use crate::shove::{check_shove, shove, Pushable};
use crate::topo::NoWay;

/// A grid step (or via) in another route's room costs this many free ones.
pub const PUSH_TOLL: f64 = 4.0;

/// The toll for a pushing way on Maze's grid: a step onto a cell in the
/// room of copper that may move (`near`, per stack layer) costs
/// [`PUSH_TOLL`], and so does a via on a cell in such room on any layer
/// (`any`); everything else costs as Maze's own.
pub(crate) struct Soft {
    pub(crate) near: Vec<Vec<bool>>,
    pub(crate) any: Vec<bool>,
}

impl Toll for Soft {
    fn step(&self, k: usize, cell: usize) -> f64 {
        if self.near[k][cell] {
            PUSH_TOLL
        } else {
            1.0
        }
    }

    fn via(&self, cell: usize) -> f64 {
        if self.any[cell] {
            PUSH_TOLL
        } else {
            1.0
        }
    }
}

/// The route `request` asks for on the board in `drawing` (whose copper
/// `router` knows), made by pushing aside copper in `may`: a way found on
/// Maze's grid that may cross other routes' room (at [`PUSH_TOLL`]) but
/// not their copper, laid round the fixed copper only, then the copper in
/// its room shoved aside and Design Check run. The laying with its
/// `shoved`; or why not.
pub fn plan_pushing(
    router: &Router,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    request: Request,
    may: &Pushable,
) -> Result<Laying, Why> {
    let board = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
        .ok_or_else(|| Why::plain("There's no board"))?;
    let setup = setup(drawing).ok_or_else(|| Why::plain("There's no board"))?;
    let style = style_of(drawing, netlist);
    // Only what may still move, as the shove will take it.
    let now = Pushable::on(board, router.copper());
    let soft_may = Pushable {
        tracks: may.tracks.intersection(&now.tracks).copied().collect(),
        vias: may.vias.intersection(&now.vias).copied().collect(),
    };
    let soft = router.without(&soft_may.tracks, &soft_may.vias);
    let job = Job {
        router: &soft,
        setup: &setup,
        style_of: &style,
    };
    let ready = Ready::new(&job, request)?;
    let outline = &setup.outline;
    let (from, to) = (ready.from, ready.to);
    let no_way = |no: NoWay| Why {
        reason: no.reason,
        at: no.near.map(|(at, _)| at),
        fix: None,
    };
    let first = Window::round(from.0, to.0, outline, Some(MAZE_MARGIN))
        .ok_or_else(|| Why::plain("The board has no outline"))?;
    let runs = match search(&job, router, &ready, &first, &soft_may) {
        Err(no) if no.reason == NO_WAY => match Window::round(from.0, to.0, outline, None) {
            Some(all) if all != first => {
                search(&job, router, &ready, &all, &soft_may).map_err(no_way)?
            }
            _ => return Err(no_way(no)),
        },
        found => found.map_err(no_way)?,
    };
    let laying = lay_runs(&job, request, &runs)?;
    // The real start: the soft router left the groups as they were.
    let layer = setup
        .stack
        .iter()
        .copied()
        .find(|l| from.1 & layer_bit(*l) != 0)
        .unwrap_or(crate::board::CopperLayer::Top);
    let start = router.start_at(from.0, layer);
    let shoved = shove(board, router, start, (&laying.tracks, &laying.vias), may)?;
    check_shove(drawing, footprints, &shoved, (&laying.tracks, &laying.vias))?;
    Ok(Laying { shoved, ..laying })
}

/// Whether `shape` (in `router`'s index) is copper in `may`.
fn soft_shape(router: &Router, may: &Pushable, shape: &Shape) -> bool {
    let copper = router.copper();
    match shape.item {
        Item::Track { track, .. } => may.tracks.contains(&copper.tracks[track].id),
        Item::Via(v) => may.vias.contains(&copper.vias[v].id),
        Item::Pad(_) | Item::Keepout(_) => false,
    }
}

/// The cells of `window` a track `half` either side, of a route started on
/// `start`, can't be centred on (one Vec per stack layer of `job`'s soft
/// router: as Maze blocks them, plus those over copper in `may`, filed in
/// `real`), and the toll: cells in the room of copper in `may` (within
/// the gap it needs) but not over it.
pub(super) fn soft_grid(
    job: &Job,
    real: &Router,
    (start, half): (crate::route::Start, f64),
    window: &Window,
    may: &Pushable,
) -> (Vec<Vec<bool>>, Soft) {
    let stack = &job.setup.stack;
    let n = window.cells();
    let mut shut: Vec<Vec<bool>> = stack
        .iter()
        .map(|layer| blocked_for(job, start, half, window, *layer))
        .collect();
    let mut near = vec![vec![false; n]; stack.len()];
    let origin = window.at((0, 0));
    let pitch = window.pitch();
    let box_of = Rect::from_corners(origin, window.at((window.nx() - 1, window.ny() - 1)));
    let index = real.index();
    let reach = half + real.limits().widest_gap();
    // The columns or rows of the cells from `lo` to `hi` along one axis.
    let span = |lo: f64, hi: f64, count: usize| {
        let first = ((lo / pitch).ceil().max(0.0)) as usize;
        let last = (hi / pitch).floor();
        (last >= 0.0).then(|| (first, (last as usize).min(count - 1)))
    };
    for (k, layer) in stack.iter().enumerate() {
        for s in index.near(layer_bit(*layer), box_of.inset(reach)) {
            let shape = &index.shapes[s];
            if start.owns(shape) || !soft_shape(real, may, shape) {
                continue;
            }
            let grow = real.needs(start, shape) + half;
            let r = shape.bounds.inset(grow);
            let (Some((i0, i1)), Some((j0, j1))) = (
                span(r.x - origin.x, r.max_x() - origin.x, window.nx()),
                span(r.y - origin.y, r.max_y() - origin.y, window.ny()),
            ) else {
                continue;
            };
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let cell = window.index((i, j));
                    let c = window.at((i, j));
                    let d = shape.distance_to_segment(c, c);
                    if d < half {
                        // Over its copper: never, so a shove can push it
                        // to one side.
                        shut[k][cell] = true;
                    } else if d < grow - 1e-6 {
                        near[k][cell] = true;
                    }
                }
            }
        }
    }
    for (k, layer) in near.iter_mut().enumerate() {
        for (cell, n) in layer.iter_mut().enumerate() {
            *n &= !shut[k][cell];
        }
    }
    let any: Vec<bool> = (0..n).map(|cell| near.iter().any(|l| l[cell])).collect();
    (shut, Soft { near, any })
}

/// One try on `window`: the runs of the way found on the grid of `job`'s
/// (soft) router, with the copper in `may` (filed in `real`) soft.
fn search(
    job: &Job,
    real: &Router,
    ready: &Ready,
    window: &Window,
    may: &Pushable,
) -> Result<Vec<Run>, NoWay> {
    let stack = &job.setup.stack;
    let (start, half) = (ready.start, ready.half);
    let n = window.cells();
    let (shut, soft) = soft_grid(job, real, (start, half), window, may);
    let index = real.index();
    // A via fits where the soft map says and its centre is off soft copper
    // by its own radius; worked out when first asked.
    let radius = job.setup.via.0 / 2.0;
    let mut known = vec![0u8; n];
    let mut fits = |at: usize, here: Pt| {
        if known[at] == 0 {
            let off_soft = index
                .near(u32::MAX, Rect::from_corners(here, here).inset(radius))
                .into_iter()
                .map(|s| &index.shapes[s])
                .filter(|shape| !start.owns(shape) && soft_shape(real, may, shape))
                .all(|shape| shape.distance_to_segment(here, here) >= radius);
            known[at] = if off_soft && ready.map.via_fits(job.router, here) {
                1
            } else {
                2
            };
        }
        known[at] == 1
    };
    let path = find_path(
        job,
        window,
        &shut,
        &mut fits,
        (ready.from, ready.to),
        false,
        Some(&soft),
    )?;
    Ok(runs_of(window, stack, &path, ready.from.0, ready.to.0))
}
