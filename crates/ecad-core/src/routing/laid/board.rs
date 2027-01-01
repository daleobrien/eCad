//! Re-flowing a board's routes when parts move: which routes a move
//! carries, each laid again ([`super::reflow`]) on the board as it is now,
//! and the result put back in place of the old copper.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::reflow::along;
use super::{fingerprint, lay, reflow, Anchor, Ends, LaidRoute, Laying, PadRef};
use crate::board::{Board, CopperLayer, Track, Via};
use crate::board_copper::layer_bit;
use crate::copper_index::Item;
use crate::engine::neck;
use crate::footprint::Footprint;
use crate::geometry::{Pt, Rect};
use crate::model::Drawing;
use crate::request::Setup;
use crate::route::Router;
use crate::topo::Map;

/// A route laid again: the old record, and what replaces its copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Reflowed {
    pub old: LaidRoute,
    pub laying: Laying,
    /// Whether it went the same way round.
    pub kept: bool,
}

impl LaidRoute {
    /// Whether moving the placements `moved` moves it: its ends are on
    /// their pads, or it bends round one.
    pub fn carried_by(&self, moved: &HashSet<Uuid>) -> bool {
        let on = |pad: Option<super::PadRef>| pad.is_some_and(|p| moved.contains(&p.placement));
        on(self.from_pad)
            || on(self.to_pad)
            || self.legs.iter().flat_map(|leg| &leg.wraps).any(|wrap| {
                matches!(wrap.around, Anchor::Pad { placement, .. } if moved.contains(&placement))
            })
    }

    /// Whether any of its copper is still on `board`.
    fn has_copper(&self, board: &Board) -> bool {
        board.tracks.iter().any(|t| self.tracks.contains(&t.id))
            || board.vias.iter().any(|v| self.vias.contains(&v.id))
    }
}

/// Whether `route` (its copper on `board`) now runs too close to a pad or
/// hole of the placements `moved`, as `router` sees the board: a footprint
/// moved, or flipped, onto it.
pub(super) fn landed_on(
    board: &Board,
    router: &Router,
    route: &LaidRoute,
    moved: &HashSet<Uuid>,
) -> bool {
    let Some(first) = route.legs.first() else {
        return false;
    };
    let start = router.start_at(route.from, first.layer);
    let copper = router.copper();
    let index = router.index();
    route
        .tracks
        .iter()
        .filter_map(|id| board.tracks.iter().find(|t| t.id == *id))
        .any(|track| {
            let half = track.width / 2.0;
            track.segments().into_iter().any(|(a, b)| {
                let area = Rect::from_corners(a, b).inset(half);
                index
                    .near(layer_bit(track.layer), area)
                    .into_iter()
                    .map(|s| &index.shapes[s])
                    .filter(|shape| !start.owns(shape))
                    .filter(|shape| {
                        matches!(shape.item, Item::Pad(p) if moved.contains(&copper.pads[p].placement))
                    })
                    .any(|shape| {
                        shape.distance_to_segment(a, b) - half < router.needs(start, shape) - 1e-3
                    })
            })
        })
}

/// Why a route a move carries wasn't laid again.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LeftWhy {
    /// Its copper was changed by hand since it was laid.
    ChangedByHand,
    /// There's no way for it now.
    NoWay,
}

/// The routes a move carries: those laid again, and those left as they
/// were.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reflow {
    pub laid: Vec<Reflowed>,
    pub left: Vec<(LaidRoute, LeftWhy)>,
}

/// The routes on the board in `drawing` that moving `moved` carries, or
/// that it lands on, each laid again round the board as it is now. Routes
/// changed by hand, or with no way now, are left out.
pub fn reflow_routes(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    moved: &HashSet<Uuid>,
) -> Vec<Reflowed> {
    reflow_all(drawing, footprints, moved).laid
}

/// [`reflow_routes`], with the routes left out and why. One with no way is
/// tried again once others are laid, as their old copper can be what's in its
/// way: a part's pads can land on it.
pub fn reflow_all(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    moved: &HashSet<Uuid>,
) -> Reflow {
    let mut out = Reflow::default();
    let Some(board) = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
    else {
        return out;
    };
    if moved.is_empty() || board.routes.is_empty() {
        return out;
    }
    let (intact, changed): (Vec<_>, Vec<_>) = board.routes.iter().partition(|r| r.intact(board));
    out.left = changed
        .into_iter()
        .filter(|route| route.carried_by(moved) && route.has_copper(board))
        .map(|route| (route.clone(), LeftWhy::ChangedByHand))
        .collect();
    let Some(router) = Router::new(drawing, footprints) else {
        return out;
    };
    let mut carried: Vec<&LaidRoute> = intact
        .into_iter()
        .filter(|route| route.carried_by(moved) || landed_on(board, &router, route, moved))
        .collect();
    let stack = CopperLayer::stack(board.layer_count);
    let mut lay_on = |board: &Board, router: &Router, routes: Vec<&'_ LaidRoute>| {
        let had = out.laid.len();
        let mut no_way = Vec::new();
        for route in routes {
            match reflow_one(board, router, &stack, route) {
                Some(reflowed) => out.laid.push(reflowed),
                None => no_way.push(route.id),
            }
        }
        (no_way, out.laid[had..].to_vec())
    };
    let (mut no_way, mut laid) = lay_on(board, &router, carried.clone());
    if no_way.is_empty() {
        return out;
    }
    let mut now = drawing.clone();
    while !no_way.is_empty() && !laid.is_empty() {
        let page = now.board_page_index();
        if let Some(board) = page.and_then(|page| now.pages[page].board.as_mut()) {
            board.apply_reflows(&laid);
        }
        let board = page.and_then(|page| now.pages[page].board.as_ref());
        let (Some(board), Some(router)) = (board, Router::new(&now, footprints)) else {
            break;
        };
        carried.retain(|route| no_way.contains(&route.id));
        (no_way, laid) = lay_on(board, &router, carried.clone());
    }
    carried.retain(|route| no_way.contains(&route.id));
    let left = carried.into_iter().map(|r| (r.clone(), LeftWhy::NoWay));
    out.left.extend(left);
    out
}

/// After placements `moved` moved: lay the routes they carry again, in
/// place, on the board in `drawing`.
pub fn settle(
    drawing: &mut Drawing,
    footprints: &HashMap<String, Footprint>,
    moved: &HashSet<Uuid>,
) -> Reflow {
    let reflow = reflow_all(drawing, footprints, moved);
    if reflow.laid.is_empty() {
        return reflow;
    }
    let page = drawing.board_page_index();
    if let Some(board) = page.and_then(|page| drawing.pages[page].board.as_mut()) {
        board.apply_reflows(&reflow.laid);
    }
    reflow
}

/// `route` laid again on `board` (whose copper `router` knows): one with a
/// narrow end the same way round at its narrow width, then widened from
/// where its full width fits; and one with no way at its width now, found
/// afresh with narrow ends where its net may have them.
pub(super) fn reflow_one(
    board: &Board,
    router: &Router,
    stack: &[CopperLayer],
    route: &LaidRoute,
) -> Option<Reflowed> {
    let old_vias: Vec<&Via> = route
        .vias
        .iter()
        .filter_map(|id| board.vias.iter().find(|v| v.id == *id))
        .collect();
    let via = old_vias
        .first()
        .map_or_else(|| board.new_via(), |v| (v.diameter, v.drill));
    let first = route.legs.first()?.layer;
    let from = pad_at(router, route.from_pad).unwrap_or(route.from);
    let start = router.start_at(from, first);
    let area = board.area();
    let map = |half: f64| Map::new(router, start, half, via.0, &area, stack);
    let setup = Setup {
        outline: area.clone(),
        stack: stack.to_vec(),
        track_width: board.track_width,
        via,
    };
    let replaced = |mut laying: Laying, kept: bool| {
        laying.route.id = route.id;
        Reflowed {
            old: route.clone(),
            laying,
            kept,
        }
    };
    let to = pad_at(router, route.to_pad).unwrap_or(route.to);
    let afresh = || {
        let laying = neck::afresh((router, &setup), route, from, to).ok()?;
        Some(replaced(laying, false))
    };
    if neck::has_narrow_end(route, board) {
        let again = start
            .net
            .and_then(|net| neck::narrowest(router.limits(), net, route.width))
            .and_then(|least| along(route, router, &map(least / 2.0), from, to))
            .and_then(|banded| neck::along_again((router, &setup), start, route, &banded.pieces));
        return again.map(|laying| replaced(laying, true)).or_else(afresh);
    }
    let map = map(route.width / 2.0);
    let Ok(relaid) = reflow(route, router, &map) else {
        return start
            .net
            .filter(|&net| neck::may_narrow(router.limits(), net))
            .and_then(|_| afresh());
    };
    let laying = match &relaid.plan {
        // Found afresh: laid as new, with new bends, under the same id.
        Some(plan) => {
            let ends = Ends {
                from: relaid.from,
                from_pad: route.from_pad,
                to: relaid.to,
                to_pad: route.to_pad,
            };
            let mut laying = lay(router, &map, plan, (route.style, route.width), ends, via);
            laying.route.id = route.id;
            if !laying.tracks.iter().all(|t| route.style.allows(&t.points)) {
                return afresh();
            }
            laying
        }
        // The same way round: new tracks, the same vias and bends.
        None => {
            let tracks: Vec<Track> = relaid
                .banded
                .pieces
                .iter()
                .filter(|piece| piece.points.len() >= 2)
                .map(|piece| Track::new(piece.layer, route.width, piece.points.clone()))
                .collect();
            let record = LaidRoute {
                from: relaid.from,
                to: relaid.to,
                tracks: tracks.iter().map(|t| t.id).collect(),
                fingerprint: fingerprint(&tracks, old_vias.iter().copied()),
                ..route.clone()
            };
            Laying {
                tracks,
                vias: Vec::new(),
                route: record,
                more: Vec::new(),
                shoved: Default::default(),
            }
        }
    };
    Some(Reflowed {
        old: route.clone(),
        laying,
        kept: relaid.kept,
    })
}

/// Where `pad` is now, if it's still on the board.
fn pad_at(router: &Router, pad: Option<PadRef>) -> Option<Pt> {
    let pad = pad?;
    let mut pads = router.copper().pads.iter();
    pads.find(|p| p.placement == pad.placement && p.index == pad.pad)
        .map(|p| p.center)
}

impl Board {
    /// Put `reflowed` routes in place of their old copper.
    pub fn apply_reflows(&mut self, reflowed: &[Reflowed]) {
        for r in reflowed {
            let keep_vias: HashSet<Uuid> = r.laying.route.vias.iter().copied().collect();
            self.tracks.retain(|t| !r.old.tracks.contains(&t.id));
            self.vias
                .retain(|v| !r.old.vias.contains(&v.id) || keep_vias.contains(&v.id));
            self.tracks.extend(r.laying.tracks.iter().cloned());
            self.vias.extend(r.laying.vias.iter().cloned());
            match self.routes.iter_mut().find(|route| route.id == r.old.id) {
                Some(route) => *route = r.laying.route.clone(),
                None => self.routes.push(r.laying.route.clone()),
            }
        }
    }
}
