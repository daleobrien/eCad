//! A guide for the search (P5 sketching): a rough stroke drawn across the
//! board. The search keeps near it, so a route passes each obstacle on the
//! side the stroke does; how near is the guide's slack.

use crate::board::CopperLayer;
use crate::engine::{Demand, RouteEngine};
use crate::geometry::{Geometry, Pt};
use crate::shove::Pushable;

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
    /// Whether it's the very way to take, found already on another
    /// engine's grid, not a stroke to keep near.
    pub exact: bool,
}

impl Guide {
    pub fn new(stroke: Vec<Pt>, slack: f64) -> Self {
        Self {
            stroke,
            slack,
            exact: false,
        }
    }

    /// The way `line`, found already, to turn into a corridor.
    pub fn exact(line: Vec<Pt>, slack: f64) -> Self {
        Self {
            exact: true,
            ..Self::new(line, slack)
        }
    }

    /// How far `p` is from the stroke.
    pub fn distance(&self, p: Pt) -> f64 {
        distance_to_line(&self.stroke, p)
    }

    /// The point of the segment `a`–`b` nearest the stroke: where they
    /// cross, if they do. `a`–`b`'s middle for no stroke.
    pub fn nearest_on(&self, a: Pt, b: Pt) -> Pt {
        let on = |p: Pt, (a, b): (Pt, Pt)| {
            let along = b - a;
            let length = along.dot(along);
            let t = if length > 1e-24 {
                ((p - a).dot(along) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            a + along * t
        };
        let mut best = (f64::INFINITY, (a + b) * 0.5);
        for w in self.stroke.windows(2) {
            let (c, d) = (w[0], w[1]);
            // Two segments that don't cross are nearest at an end of one.
            let (side, line) = (b - a, d - c);
            let cross = side.x * line.y - side.y * line.x;
            if cross.abs() > 1e-12 {
                let to = c - a;
                let t = (to.x * line.y - to.y * line.x) / cross;
                let u = (to.x * side.y - to.y * side.x) / cross;
                if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                    return a + side * t;
                }
            }
            for p in [a, b, on(c, (a, b)), on(d, (a, b))] {
                let far = p.distance(on(p, (c, d)));
                if far < best.0 {
                    best = (far, p);
                }
            }
        }
        best.1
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

/// How far `p` is from the polyline `line` (0 for none).
fn distance_to_line(line: &[Pt], p: Pt) -> f64 {
    match line {
        [] => 0.0,
        [only] => only.distance(p),
        line => line
            .windows(2)
            .map(|w| Geometry::distance_to_segment(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// What a millimetre of track costs inside a painted area on any layer
/// but the painted one: enough that a route takes a via or two to be on
/// the painted layer there, unless that's far out of its way.
const OFF_PAINT: f64 = 30.0;

/// An area brushed onto a layer (P5 layer painting): routes through it
/// should be on that layer there.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerPaint {
    /// The brush's path, board millimetres.
    pub stroke: Vec<Pt>,
    /// How far either side of its path the brush reaches.
    pub radius: f64,
    pub layer: CopperLayer,
}

impl LayerPaint {
    /// Whether the brush covered `p`.
    pub fn covers(&self, p: Pt) -> bool {
        !self.stroke.is_empty() && distance_to_line(&self.stroke, p) <= self.radius
    }

    /// Whether the segment from `a` to `b` passes through what the brush
    /// covered.
    pub fn touches(&self, a: Pt, b: Pt) -> bool {
        if self.covers(a) || self.covers(b) {
            return true;
        }
        match self.stroke.as_slice() {
            [only] => Geometry::distance_to_segment(*only, a, b) <= self.radius,
            stroke => stroke.windows(2).any(|w| {
                segments_cross(a, b, w[0], w[1])
                    || Geometry::distance_to_segment(w[0], a, b) <= self.radius
                    || Geometry::distance_to_segment(w[1], a, b) <= self.radius
            }),
        }
    }
}

/// What steers a search besides distance: a guide to keep near, and a
/// painted area to be on a layer in. A step never costs less than its
/// length, so the search stays A*.
#[derive(Copy, Clone, Debug, Default)]
pub struct Steer<'a> {
    pub guide: Option<&'a Guide>,
    pub paint: Option<&'a LayerPaint>,
    /// The engine to route with; `None` is the default engine.
    pub engine: Option<&'static dyn RouteEngine>,
    /// The copper a connection the engine can't route may push aside
    /// (R16b), as the run began; `None` never pushes.
    pub push: Option<&'a Pushable>,
    /// Where copper will be wanted, for Maze to leave room; `None` (always,
    /// but in the routing eval) leaves none.
    pub demand: Option<&'a dyn Demand>,
    /// No narrow ends at tight pads, for a run that lays all it can at full
    /// width first.
    pub full_width: bool,
}

impl<'a> Steer<'a> {
    /// Kept near `guide`.
    pub fn guided(guide: &'a Guide) -> Self {
        Self {
            guide: Some(guide),
            paint: None,
            engine: None,
            push: None,
            demand: None,
            full_width: false,
        }
    }

    /// The same, with narrow ends at tight pads or (`full_width`) without.
    pub fn with_full_width(self, full_width: bool) -> Self {
        Self { full_width, ..self }
    }

    /// The same, routed by `engine` (`None` is the default engine).
    pub fn with_engine(self, engine: Option<&'static dyn RouteEngine>) -> Self {
        Self { engine, ..self }
    }

    /// The same, pushing aside copper in `push` where the engine finds no
    /// way (`None` never pushes).
    pub fn with_push(self, push: Option<&'a Pushable>) -> Self {
        Self { push, ..self }
    }

    /// The same, Maze paying more to cross where `demand` says copper will
    /// be wanted.
    pub fn with_demand(self, demand: Option<&'a dyn Demand>) -> Self {
        Self { demand, ..self }
    }

    /// What a millimetre of track at `p` on `layer` costs.
    pub fn factor(&self, p: Pt, layer: CopperLayer) -> f64 {
        let near = self.guide.map_or(1.0, |g| g.factor(p));
        let painted = self
            .paint
            .filter(|paint| paint.layer != layer && paint.covers(p))
            .map_or(1.0, |_| OFF_PAINT);
        near * painted
    }

    /// Whether it steers at all.
    pub fn any(&self) -> bool {
        self.guide.is_some() || self.paint.is_some()
    }
}

/// Whether segments `a`–`b` and `c`–`d` cross (touching counts).
fn segments_cross(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let turn = |p: Pt, q: Pt, r: Pt| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (turn(c, d, a), turn(c, d, b));
    let (d3, d4) = (turn(a, b, c), turn(a, b, d));
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0 && !(d1 == 0.0 && d2 == 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segments_nearest_point_to_the_stroke_is_where_they_cross_or_come_closest() {
        let stroke = vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
        let guide = Guide::new(stroke, 0.5);
        let near = |a: (f64, f64), b: (f64, f64), want: (f64, f64)| {
            let p = guide.nearest_on(Pt::new(a.0, a.1), Pt::new(b.0, b.1));
            assert!(p.distance(Pt::new(want.0, want.1)) < 1e-9, "{p:?}");
        };
        near((4.0, -3.0), (4.0, 30.0), (4.0, 0.0));
        // Its end, on open board; and beside a corner of the stroke.
        near((4.0, 2.0), (4.0, 30.0), (4.0, 2.0));
        near((12.0, 0.0), (10.0, -2.0), (11.0, -1.0));
        let none = Guide::new(Vec::new(), 0.5);
        assert_eq!(
            none.nearest_on(Pt::new(0.0, 0.0), Pt::new(2.0, 0.0)),
            Pt::new(1.0, 0.0)
        );
    }
}
