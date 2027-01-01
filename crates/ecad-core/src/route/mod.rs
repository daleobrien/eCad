//! Net-aware routing: a track started on copper takes up that copper's net,
//! points the way to the nearest pad of the net not yet joined, and won't
//! come closer to another net's copper than the rules allow. A step that
//! would is bent the other way round, or round the copper in the way, and
//! only refused, with the reason, when neither works.
//!
//! The copper is the board's as it was when routing started; the track being
//! routed isn't in it until it's finished. [`Router`] itself, and what's in the
//! way, are in `clearance`; here it takes steps and lays routes.

mod bends;
#[cfg(test)]
mod tests;

pub use crate::clearance::{Router, Start};
pub(crate) use bends::{bends, square_bends};

use std::collections::HashSet;

use uuid::Uuid;

use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::copper_index::{Clash, Item, Shape, SLACK};
use crate::geometry::{Pt, Rect};
use crate::laid::Laying;

/// Where the next piece of a route goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// These corners (after the start) are clear.
    Clear(Vec<Pt>),
    Blocked(Blocked),
}

/// A step refused.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocked {
    /// The way it would have gone, after the start.
    pub points: Vec<Pt>,
    /// Where the copper in the way is, board millimetres.
    pub at: Pt,
    /// Why, in plain words.
    pub reason: String,
}

impl Router {
    /// Add `laying`'s copper, a route from pad `pad` (an index into the
    /// copper's pads), as if the router were made again with it on the
    /// board: its tracks and vias go after the others, in the pad's group
    /// (it's the pad's net), the copper it pushes aside is moved, and the
    /// copper is filed again.
    pub fn lay(&mut self, laying: &Laying, pad: usize) {
        self.add(&laying.tracks, &laying.vias, pad);
        self.replace(&laying.shoved.tracks, &laying.shoved.vias);
        self.refile();
    }

    /// The tracks and vias that `laying`, of a route started on `start`,
    /// comes nearer than the rules this router keeps, by id.
    pub(crate) fn too_near(&self, start: Start, laying: &Laying) -> HashSet<Uuid> {
        let mut near = HashSet::new();
        let reach = self.limits().widest_gap().max(self.limits().fab.hole_gap);
        let mut file = |shape: &Shape| match shape.item {
            Item::Track { track, .. } => drop(near.insert(self.copper().tracks[track].id)),
            Item::Via(v) => drop(near.insert(self.copper().vias[v].id)),
            Item::Pad(_) | Item::Keepout(_) => {}
        };
        for track in &laying.tracks {
            let half = track.width / 2.0;
            for (a, b) in track.segments() {
                let area = Rect::from_corners(a, b).inset(half + reach);
                for s in self.index().near(layer_bit(track.layer), area) {
                    let shape = &self.index().shapes[s];
                    let has = shape.distance_to_segment(a, b) - half;
                    if !start.owns(shape) && has < self.needs(start, shape) - SLACK {
                        file(shape);
                    }
                }
            }
        }
        for via in &laying.vias {
            let radius = via.diameter / 2.0;
            let area = Rect::from_corners(via.at, via.at).inset(radius + reach);
            for s in self.index().near(u32::MAX, area) {
                let shape = &self.index().shapes[s];
                let needs = self.via_needs(start, shape, radius);
                let has = shape.distance_to(via.at) - radius;
                if !start.owns(shape) && needs.is_some_and(|needs| has < needs - SLACK) {
                    file(shape);
                }
            }
        }
        near
    }

    /// The nearest pad to `from` on the route's net that isn't joined to
    /// where it started: where it's heading.
    pub fn guide(&self, start: Start, from: Pt) -> Option<Pt> {
        let net = start.net?;
        self.copper()
            .pads
            .iter()
            .enumerate()
            .filter(|(i, pad)| {
                pad.net == Some(net)
                    && pad.layers != 0
                    && Some(self.copper().group[*i]) != start.group
            })
            .map(|(_, pad)| pad.center)
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
    }

    /// The next piece of a route that started on `start`, on `layer`,
    /// `half` its width either side, from `from` towards `to`: the way
    /// round that's clear, or the reason there's none.
    pub fn step(&self, start: Start, layer: CopperLayer, half: f64, from: Pt, to: Pt) -> Step {
        let mut refused: Option<(Vec<Pt>, Clash)> = None;
        for way in bends(from, to) {
            match self.in_the_way(start, layer, half, from, &way, to) {
                None => return Step::Clear(way),
                Some(clash) => {
                    refused.get_or_insert((way, clash));
                }
            }
        }
        let Some((points, clash)) = refused else {
            return Step::Clear(Vec::new());
        };
        if let Some(way) = self.round(start, layer, half, (from, to), &clash) {
            return Step::Clear(way);
        }
        Step::Blocked(Blocked {
            points,
            at: self.index().shapes[clash.shape].bounds.center(),
            reason: self.reason(&clash),
        })
    }

    /// A way round the copper of `clash`: by one of the corners of the room
    /// it needs, the shortest that's clear.
    fn round(
        &self,
        start: Start,
        layer: CopperLayer,
        half: f64,
        (from, to): (Pt, Pt),
        clash: &Clash,
    ) -> Option<Vec<Pt>> {
        let room = self.index().shapes[clash.shape]
            .bounds
            .inset(clash.needs + half + 0.05);
        let corners = [
            Pt::new(room.min_x(), room.min_y()),
            Pt::new(room.max_x(), room.min_y()),
            Pt::new(room.max_x(), room.max_y()),
            Pt::new(room.min_x(), room.max_y()),
        ];
        let mut ways: Vec<Vec<Pt>> = Vec::new();
        for corner in corners {
            for first in bends(from, corner) {
                for second in bends(corner, to) {
                    ways.push(first.iter().chain(&second).copied().collect());
                }
            }
        }
        let length = |way: &Vec<Pt>| {
            let mut a = from;
            way.iter().fold(0.0, |sum, &b| {
                let piece = a.distance(b);
                a = b;
                sum + piece
            })
        };
        ways.sort_by(|x, y| length(x).total_cmp(&length(y)));
        ways.into_iter()
            .find(|way| self.in_the_way(start, layer, half, from, way, to).is_none())
    }
}
