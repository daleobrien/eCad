//! A guide for the search (P5 sketching): a rough stroke drawn across the
//! board. The search keeps near it, so a route passes each obstacle on the
//! side the stroke does; how near is the guide's slack.

use crate::geometry::{Geometry, Pt};

/// How hard a guide pulls: each millimetre of track this many times more
/// for each millimetre it strays beyond the slack.
const PULL: f64 = 1.5;

/// The most a millimetre of track can cost, however far from the guide, so
/// a route can still reach an end well off the stroke.
const MOST: f64 = 25.0;

/// A stroke to keep near, board millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub stroke: Vec<Pt>,
    /// How far from the stroke costs nothing more.
    pub slack: f64,
}

impl Guide {
    pub fn new(stroke: Vec<Pt>, slack: f64) -> Self {
        Self { stroke, slack }
    }

    /// How far `p` is from the stroke.
    pub fn distance(&self, p: Pt) -> f64 {
        match self.stroke.as_slice() {
            [] => 0.0,
            [only] => only.distance(p),
            stroke => stroke
                .windows(2)
                .map(|w| Geometry::distance_to_segment(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min),
        }
    }

    /// What a millimetre of track at `p` costs: 1 near the stroke, more
    /// further off.
    pub fn factor(&self, p: Pt) -> f64 {
        (1.0 + PULL * (self.distance(p) - self.slack).max(0.0)).min(MOST)
    }

    /// How far along the stroke the point on it nearest `p` is.
    pub fn along(&self, p: Pt) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        let mut walked = 0.0;
        for w in self.stroke.windows(2) {
            let (a, b) = (w[0], w[1]);
            let length = a.distance(b);
            let t = if length > 1e-12 {
                ((p - a).dot(b - a) / (length * length)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = p.distance(a + (b - a) * t);
            if d < best.0 {
                best = (d, walked + t * length);
            }
            walked += length;
        }
        best.1
    }

    /// Which side of the stroke's start `p` is, and how far: positive to
    /// the left going along it.
    pub fn side(&self, p: Pt) -> f64 {
        let [a, b, ..] = self.stroke.as_slice() else {
            return 0.0;
        };
        let d = *b - *a;
        let length = d.x.hypot(d.y);
        if length < 1e-12 {
            return 0.0;
        }
        (d.x * (p.y - a.y) - d.y * (p.x - a.x)) / length
    }

    /// Whether the straight line from `a` to `b` crosses the stroke.
    pub fn crosses(&self, a: Pt, b: Pt) -> bool {
        self.stroke
            .windows(2)
            .any(|w| segments_cross(a, b, w[0], w[1]))
    }
}

/// Whether segments `a`–`b` and `c`–`d` cross (touching counts).
fn segments_cross(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let turn = |p: Pt, q: Pt, r: Pt| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (turn(c, d, a), turn(c, d, b));
    let (d3, d4) = (turn(a, b, c), turn(a, b, d));
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0 && !(d1 == 0.0 && d2 == 0.0)
}
