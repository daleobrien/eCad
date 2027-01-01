//! Room for arcs: the last step of [`super::Style::Arcs`]. A tight path
//! bends right at the copper it goes round, with only the room it needs, and
//! an arc cuts inside its bend, so there would be none to draw, or a tight
//! one. Here bends close together that turn the same way, as round a pad's
//! corners, are made one where that's clear, and a bend is moved out as far
//! as its arc needs to go round the copper. The points stay sharp corners; the arcs are drawn in them by the
//! finish ([`crate::corners`]).

use crate::arc_path::{ArcPath, Piece};
use crate::board::CopperLayer;
use crate::corners::{self, SWEEP, TIGHTEST, TURNS};
use crate::geometry::{Geometry, Pt};
use crate::route::{Router, Start};

/// The furthest a bend is moved out, in track widths.
const OUT: f64 = 2.0;
/// An arc this wide, in track widths, is wide enough to leave its bend be.
const ENOUGH: f64 = 8.0;
/// How much of the way out is tried first: the least that's clear is taken.
const SHARES: [f64; 4] = [0.25, 0.5, 0.75, 1.0];
/// Bends nearer each other than this, in track widths, may be made one.
const CLOSE: f64 = 12.0;
/// The most a bend made of others may turn, radians.
const JOINED_TURN: f64 = 1.9;
/// How far past the ones it was made of it may be, in track widths.
const JOINED_OUT: f64 = 4.0;
/// What an arc that doesn't fit is made next, of its radius.
const LESS: f64 = 0.7;
/// Times the bends are gone over to settle where they go, as moving one
/// changes how far its neighbours turn.
const PASSES: usize = 4;

/// What's done with a bend.
#[derive(Copy, Clone, PartialEq)]
enum Bend {
    /// Left where it is.
    Stays,
    /// Moved out for an arc of at most `radius`, `share` of the way to
    /// where the arc passes through the old corner.
    Out { radius: f64, share: f64 },
}

impl Bend {
    /// Moved out for a tighter arc, or left when that's too tight.
    fn tighter(self, width: f64) -> Self {
        match self {
            Bend::Out { radius, share } if radius * LESS >= width * TIGHTEST => Bend::Out {
                radius: radius * LESS,
                share,
            },
            _ => Bend::Stays,
        }
    }
}

/// The arc in the bend at `at` between `a` and `b`, of at most `most` in
/// radius and no more than half of either piece.
struct Turn {
    /// Ways to `a` and to `b`, and into the bend.
    ways: [Pt; 2],
    inside: Pt,
    turn: f64,
    radius: f64,
}

impl Turn {
    /// `None` where the finish draws no arc: nearly straight on, or back.
    fn new(a: Pt, at: Pt, b: Pt, most: f64) -> Option<Self> {
        let ways = [(a - at).unit()?, (b - at).unit()?];
        let turn = (-ways[0].dot(ways[1])).clamp(-1.0, 1.0).acos();
        if !(TURNS.0..=TURNS.1).contains(&turn) {
            return None;
        }
        let room = a.distance(at).min(b.distance(at)) / 2.0;
        Some(Self {
            ways,
            inside: (ways[0] + ways[1]).unit()?,
            turn,
            radius: most.min(room / (turn / 2.0).tan()),
        })
    }

    /// How far inside the corner an arc of radius 1 passes.
    fn cut(&self) -> f64 {
        1.0 / (self.turn / 2.0).cos() - 1.0
    }

    /// The arc of `radius` in the bend at `at`, as short straight pieces.
    fn points(&self, at: Pt, radius: f64) -> Vec<Pt> {
        let reach = radius * (self.turn / 2.0).tan();
        let [a, b] = self.ways;
        ArcPath {
            start: at + a * reach,
            pieces: vec![Piece::Arc {
                end: at + b * reach,
                center: at + self.inside * (radius / (self.turn / 2.0).cos()),
                anticlockwise: a.x * b.y - a.y * b.x < 0.0,
            }],
        }
        .flat()
    }
}

/// `tight` on `layer`, `half` either side, with the bends that have no room
/// for an arc moved out to where they do. One that already has room for an
/// arc as wide as Rounded corners' stays, so doing it again changes little.
pub(super) fn redraw(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    tight: &[Pt],
) -> Vec<Pt> {
    if tight.len() < 3 {
        return tight.to_vec();
    }
    let width = half * 2.0;
    let end = tight[tight.len() - 1];
    let clear = |from: Pt, way: &[Pt]| {
        router
            .in_the_way(start, layer, half, from, way, end)
            .is_none()
            && clear_of_edge(router, half, (tight[0], end), from, way)
    };
    let tight = &joined(tight, width, &clear)[..];
    let n = tight.len();
    let arc_clear = |points: &[Pt], i: usize, most: f64| {
        Turn::new(points[i - 1], points[i], points[i + 1], most).is_none_or(|turn| {
            // Every tighter one too, or it might pass the far side of what
            // the track goes round.
            let radii = std::iter::successors(Some(turn.radius), |r| Some(r * LESS));
            radii.take_while(|r| *r >= width * TIGHTEST).all(|radius| {
                let arc = turn.points(points[i], radius);
                clear(arc[0], &arc[1..])
            })
        })
    };
    let mut bends = vec![Bend::Stays; n];
    for i in 1..n - 1 {
        if arc_clear(tight, i, width * ENOUGH) {
            continue;
        }
        let out = |share: f64| {
            let radius = width * SWEEP;
            Bend::Out { radius, share }
        };
        let fits = |share: &f64| {
            let mut alone = vec![Bend::Stays; n];
            alone[i] = out(*share);
            let points = moved_out(tight, &alone, width);
            arc_clear(&points, i, most_out(&points, i, width))
        };
        bends[i] = out(SHARES.into_iter().find(fits).unwrap_or(1.0));
    }
    // Each time round at least one bend is tightened, or it's done.
    loop {
        let points = moved_out(tight, &bends, width);
        let mut next = bends.clone();
        for i in 1..n - 1 {
            if let Bend::Out { radius, .. } = bends[i] {
                if !arc_clear(&points, i, radius.min(most_out(&points, i, width))) {
                    next[i] = bends[i].tighter(width);
                }
            }
        }
        for i in 0..n - 1 {
            let as_it_was = bends[i] == Bend::Stays && bends[i + 1] == Bend::Stays;
            if !as_it_was && !clear(points[i], &points[i + 1..=i + 1]) {
                for j in [i, i + 1] {
                    if next[j] == bends[j] {
                        next[j] = bends[j].tighter(width);
                    }
                }
            }
        }
        if next == bends {
            return points;
        }
        bends = next;
    }
}

/// Whether `from` along `way` keeps the fab's room from the board's edge, or
/// at least as much as the one of the track's `ends` it's at has, on a pad by
/// the edge. [`Router::clear_of_edge`] would let a bend near the edge excuse
/// itself.
fn clear_of_edge(router: &Router, half: f64, ends: (Pt, Pt), from: Pt, way: &[Pt]) -> bool {
    let outline = router.outline();
    if outline.len() < 3 {
        return true;
    }
    let points: Vec<Pt> = std::iter::once(from).chain(way.iter().copied()).collect();
    let gap = |at: Pt| {
        (0..outline.len())
            .map(|i| {
                let (p, q) = (outline[i], outline[(i + 1) % outline.len()]);
                Geometry::distance_to_segment(at, p, q)
            })
            .fold(f64::INFINITY, f64::min)
    };
    let least = [ends.0, ends.1]
        .into_iter()
        .filter(|end| points.contains(end))
        .map(gap)
        .fold(half + router.limits().fab.edge, f64::min);
    corners::clear_of_edge(outline, &points, least)
}

/// `points` with bends close together that turn the same way made one, where
/// the pieces either side meet, if the way there is `clear`.
fn joined(points: &[Pt], width: f64, clear: &dyn Fn(Pt, &[Pt]) -> bool) -> Vec<Pt> {
    let mut points = points.to_vec();
    let mut i = 1;
    while i + 2 < points.len() {
        let (a, p, q, b) = (points[i - 1], points[i], points[i + 1], points[i + 2]);
        let one = (p.distance(q) < width * CLOSE)
            .then(|| meeting(a, p, q, b))
            .flatten()
            .filter(|at| at.distance(p).min(at.distance(q)) <= width * JOINED_OUT)
            .filter(|at| clear(a, &[*at, b]));
        match one {
            Some(at) => {
                points.splice(i..=i + 1, [at]);
                // It may join the one before it too.
                i = i.saturating_sub(1).max(1);
            }
            None => i += 1,
        }
    }
    points
}

/// Where `a`–`p` carried on meets `b`–`q` carried on, when the bends at `p`
/// and `q` turn the same way and no more than [`JOINED_TURN`] between them.
fn meeting(a: Pt, p: Pt, q: Pt, b: Pt) -> Option<Pt> {
    let cross = |u: Pt, v: Pt| u.x * v.y - u.y * v.x;
    let (into, along, out) = ((p - a).unit()?, (q - p).unit()?, (b - q).unit()?);
    let whole = cross(into, out);
    let same_way = cross(into, along) * whole > 0.0 && cross(along, out) * whole > 0.0;
    if !same_way || into.dot(out) < JOINED_TURN.cos() || whole.abs() < 1e-6 {
        return None;
    }
    let on = cross(q - p, out) / whole;
    (on > 0.0).then(|| p + into * on)
}

/// The widest arc bend `i` of `points` is moved out for: one that moves it
/// [`OUT`] widths.
fn most_out(points: &[Pt], i: usize, width: f64) -> f64 {
    Turn::new(points[i - 1], points[i], points[i + 1], width * SWEEP)
        .map_or(0.0, |turn| width * OUT / turn.cut())
}

/// `tight` with its `bends` moved out, each so that its arc passes through
/// where the corner was. The copper it went round was all inside the
/// corner, so it's inside the arc too.
fn moved_out(tight: &[Pt], bends: &[Bend], width: f64) -> Vec<Pt> {
    let mut points = tight.to_vec();
    for _ in 0..PASSES {
        for i in 1..tight.len() - 1 {
            let Bend::Out { radius, share } = bends[i] else {
                continue;
            };
            let (a, b) = (points[i - 1], points[i + 1]);
            let Some(turn) = Turn::new(a, points[i], b, radius) else {
                points[i] = tight[i];
                continue;
            };
            let out = (turn.radius * turn.cut()).min(width * OUT) * share;
            points[i] = tight[i] - turn.inside * out;
        }
    }
    points
}
