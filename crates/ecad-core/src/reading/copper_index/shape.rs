//! One piece of copper in the index: a pad, a straight piece of track or a
//! via, with the layers it's on, its net, and its outline.

use super::rows::Near;
use crate::board::Via;
use crate::board_copper::PadSite;
use crate::geometry::{polygon_contains, segment_distance};
use crate::geometry::{Geometry, Pt, Rect};

/// What a shape is on the board.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// A pad, by index into [`crate::BoardCopper::pads`].
    Pad(usize),
    /// Piece `piece` (between corners `piece` and `piece + 1`) of track
    /// `track`.
    Track {
        track: usize,
        piece: usize,
    },
    Via(usize),
    /// A keep-out that keeps tracks or vias out, by index into
    /// [`crate::BoardCopper::keepouts`]: no copper of its own, in the way
    /// of every net.
    Keepout(usize),
}

/// Its outline.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Outline {
    /// A straight piece, `half` its width either side of `a`–`b`.
    Piece {
        a: Pt,
        b: Pt,
        half: f64,
    },
    Round {
        centre: Pt,
        radius: f64,
    },
    Corners([Pt; 4]),
    /// A keep-out's or a polygon pad's outline.
    Area(Vec<Pt>),
}

/// A piece of copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub item: Item,
    /// Bitmask of the copper layers it's on.
    pub layers: u32,
    /// Its connected group (as [`crate::BoardCopper::group`]).
    pub group: usize,
    /// Its net, when it's joined to a pad on one.
    pub net: Option<usize>,
    pub bounds: Rect,
    /// A pad's own clearance ([`PadSite::clearance`]).
    pub(super) clearance: Option<f64>,
    pub(super) outline: Outline,
}

impl Shape {
    pub(super) fn pad(index: usize, pad: &PadSite, group: usize, net: Option<usize>) -> Self {
        // A bare hole has no copper, but nothing may cross it: it's in the
        // way on every layer, measured from the hole's edge.
        if pad.unplated {
            let half = pad.drill.unwrap_or(0.0) / 2.0;
            let outline = match pad.slot {
                Some((a, b)) => Outline::Piece { a, b, half },
                None => Outline::Round {
                    centre: pad.hole,
                    radius: half,
                },
            };
            return Self {
                clearance: pad.clearance,
                ..Self::new(Item::Pad(index), u32::MAX, outline, (group, net))
            };
        }
        let outline = match pad.corners {
            Some(_) if !pad.polygon.is_empty() => Outline::Area(pad.polygon.clone()),
            Some(corners) => Outline::Corners(corners),
            None => Outline::Round {
                centre: pad.center,
                radius: pad.radius,
            },
        };
        Self {
            clearance: pad.clearance,
            ..Self::new(Item::Pad(index), pad.layers, outline, (group, net))
        }
    }

    pub(super) fn piece(
        item: Item,
        layers: u32,
        (a, b, half): (Pt, Pt, f64),
        joined: (usize, Option<usize>),
    ) -> Self {
        Self::new(item, layers, Outline::Piece { a, b, half }, joined)
    }

    /// Keep-out `index`, in the way of every net on its layers.
    pub(super) fn keepout(index: usize, keepout: &crate::keepout::Keepout) -> Self {
        let outline = Outline::Area(keepout.outline.clone());
        Self::new(
            Item::Keepout(index),
            keepout.layer_bits(),
            outline,
            (usize::MAX, None),
        )
    }

    pub(super) fn via(index: usize, via: &Via, group: usize, net: Option<usize>) -> Self {
        let outline = Outline::Round {
            centre: via.at,
            radius: via.diameter / 2.0,
        };
        // A through via is on every layer; a blind or buried one on those
        // it spans.
        Self::new(Item::Via(index), via.layers(), outline, (group, net))
    }

    fn new(
        item: Item,
        layers: u32,
        outline: Outline,
        (group, net): (usize, Option<usize>),
    ) -> Self {
        let bounds = match &outline {
            Outline::Piece { a, b, half } => Rect::from_corners(*a, *b).inset(*half),
            Outline::Round { centre, radius } => {
                Rect::from_corners(*centre, *centre).inset(*radius)
            }
            Outline::Corners(corners) => corners[1..]
                .iter()
                .fold(Rect::from_corners(corners[0], corners[0]), |r, p| {
                    r.union(Rect::from_corners(*p, *p))
                }),
            Outline::Area(points) => points[1..]
                .iter()
                .fold(Rect::from_corners(points[0], points[0]), |r, p| {
                    r.union(Rect::from_corners(*p, *p))
                }),
        };
        Self {
            item,
            layers,
            group,
            net,
            bounds,
            clearance: None,
            outline,
        }
    }

    /// Whether it's joined to `other`: in the same connected group, or on
    /// the same net.
    pub fn joined_to(&self, other: &Shape) -> bool {
        self.group == other.group || (self.net.is_some() && self.net == other.net)
    }

    /// How far its edge is from `p` (0 inside it): just what
    /// [`Self::distance_to_segment`] says from `p` to `p`, for less.
    pub fn distance_to(&self, p: Pt) -> f64 {
        match &self.outline {
            Outline::Piece { a, b, half } => {
                let ends = p.distance(*a).min(p.distance(*b));
                (Geometry::distance_to_segment(p, *a, *b).min(ends) - half).max(0.0)
            }
            Outline::Round { centre, radius } => (centre.distance(p) - radius).max(0.0),
            Outline::Corners(corners) if polygon_contains(corners, p) => 0.0,
            Outline::Corners(corners) => Geometry::distance_to_ring(p, corners),
            Outline::Area(points) if polygon_contains(points, p) => 0.0,
            Outline::Area(points) => Geometry::distance_to_ring(p, points),
        }
    }

    /// Where it's under `within` from its edge or in it, by rows, put in
    /// `sides` first; `None` when it isn't sure to be convex.
    pub(crate) fn rows<'s>(&self, within: f64, sides: &'s mut Vec<(Pt, Pt)>) -> Option<Near<'s>> {
        sides.clear();
        let half = match &self.outline {
            Outline::Piece { a, b, half } => {
                sides.push((*a, *b));
                *half
            }
            Outline::Round { centre, radius } => {
                sides.push((*centre, *centre));
                *radius
            }
            Outline::Corners([a, b, c, d]) => {
                // A rectangle, but for a pad drawn otherwise.
                let off = *a + *c - *b - *d;
                if off.dot(off) > 1e-12 {
                    return None;
                }
                sides.extend([(*a, *b), (*b, *c), (*c, *d), (*d, *a)]);
                0.0
            }
            Outline::Area(_) => return None,
        };
        // Its own edge is no nearer than nothing: only what's past it counts.
        (within > 0.0).then_some(Near {
            sides,
            reach: half + within,
        })
    }

    /// How far its edge is from the segment `a`–`b` (0 when they meet).
    pub fn distance_to_segment(&self, a: Pt, b: Pt) -> f64 {
        match &self.outline {
            Outline::Piece { a: c, b: d, half } => (segment_distance(a, b, *c, *d) - half).max(0.0),
            Outline::Round { centre, radius } => {
                (Geometry::distance_to_segment(*centre, a, b) - radius).max(0.0)
            }
            Outline::Corners(corners) => {
                if polygon_contains(corners, a) || polygon_contains(corners, b) {
                    return 0.0;
                }
                (0..4)
                    .map(|i| segment_distance(a, b, corners[i], corners[(i + 1) % 4]))
                    .fold(f64::MAX, f64::min)
            }
            Outline::Area(points) => {
                if polygon_contains(points, a) || polygon_contains(points, b) {
                    return 0.0;
                }
                let n = points.len();
                (0..n)
                    .map(|i| segment_distance(a, b, points[i], points[(i + 1) % n]))
                    .fold(f64::MAX, f64::min)
            }
        }
    }
}
