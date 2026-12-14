//! Re-flowing a board's routes when parts move: which routes a move
//! carries, each laid again ([`super::reflow`]) on the board as it is now,
//! and the result put back in place of the old copper.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::{fingerprint, lay, reflow, Anchor, Ends, LaidRoute, Laying};
use crate::board::{Board, CopperLayer, Track, Via};
use crate::board_copper::layer_bit;
use crate::copper_index::Item;
use crate::footprint::Footprint;
use crate::geometry::Rect;
use crate::model::Drawing;
use crate::route::Router;
use crate::topo::Map;

/// The size of a via (diameter, drill) when a route has none to copy.
const VIA: (f64, f64) = (0.6, 0.3);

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

/// The routes on the board in `drawing` that moving `moved` carries, or
/// that it lands on, each laid again round the board as it is now. Routes
/// changed by hand, or with no way now, are left out.
pub fn reflow_routes(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    moved: &HashSet<Uuid>,
) -> Vec<Reflowed> {
    let Some(board) = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
    else {
        return Vec::new();
    };
    if moved.is_empty() || board.routes.is_empty() {
        return Vec::new();
    }
    let Some(router) = Router::new(drawing, footprints) else {
        return Vec::new();
    };
    let carried: Vec<&LaidRoute> = board
        .routes
        .iter()
        .filter(|route| route.intact(board))
        .filter(|route| route.carried_by(moved) || landed_on(board, &router, route, moved))
        .collect();
    if carried.is_empty() {
        return Vec::new();
    }
    let stack = CopperLayer::stack(board.layer_count);
    carried
        .into_iter()
        .filter_map(|route| reflow_one(board, &router, &stack, route))
        .collect()
}

/// `route` laid again on `board` (whose copper `router` knows).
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
    let via = old_vias.first().map_or(VIA, |v| (v.diameter, v.drill));
    let first = route.legs.first()?.layer;
    let from = route
        .from_pad
        .and_then(|pad| {
            router
                .copper()
                .pads
                .iter()
                .find(|p| p.placement == pad.placement && p.index == pad.pad)
                .map(|p| p.center)
        })
        .unwrap_or(route.from);
    let start = router.start_at(from, first);
    let map = Map::new(
        router,
        start,
        route.width / 2.0,
        via.0,
        &board.outline,
        stack,
    );
    let relaid = reflow(route, router, &map).ok()?;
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
