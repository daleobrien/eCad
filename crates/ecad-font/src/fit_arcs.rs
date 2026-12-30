//! Fits smooth arcs to a stroke font's short straight pieces ([`fit`]).
//!
//! A stroke is cut at its sharp corners, which stay as they are. Between them
//! the cheapest way along is searched for: from vertex to vertex by a straight
//! piece or by two arcs that meet smoothly (a biarc), passing no further than
//! [`TOLERANCE`] from the vertices skipped. Pieces join in the same direction,
//! except where two long straight ones meet.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

// Lengths are in font units: 9 to a capital's height.

/// Furthest a fitted curve passes from the font's own line, either way.
pub const TOLERANCE: f64 = 0.22;
/// A turn sharper than this many degrees is a corner.
const CORNER: f64 = 56.0;
/// Two straight pieces this long meet in a corner, however slight.
const LONG: f64 = 2.5;
const PIECE_COST: f64 = 0.35;
const KINK_COST: f64 = 8.0;
/// For how hard a piece bends: its sweep squared over its length.
const BEND_COST: f64 = 0.3;
/// For two arcs that meet with different radii, by the square of the ratio's
/// logarithm: a tight arc beside a flat one looks like a corner cut off.
const UNEVEN_COST: f64 = 0.5;
/// A piece this long, or level or upright, is one a curve may run into; the
/// directions of shorter ones only come from the font's grid.
const STEADY: f64 = 1.4;
/// For each vertex passed at `TOLERANCE`; less the nearer it is.
const MISS_COST: f64 = 1.0;
/// For bending an upright or level piece, by how far it passes `STRAIGHT`
/// long: a letter's sides stay straight, where a bracket's slanting pieces
/// needn't.
const STRAIGHT_COST: f64 = 1.0;
const STRAIGHT: f64 = 1.2;

pub type Point = (f64, f64);
/// A point, and the angle in radians the piece leaving it turns through:
/// anticlockwise positive, and 0 for a straight one.
pub type Vertex = (f64, f64, f64);

/// `points` with arcs along them.
pub fn fit(points: &[Point]) -> Vec<Vertex> {
    // A point given twice in a row has no direction to go.
    let mut points = points.to_vec();
    points.dedup();
    if points.len() < 3 {
        return points.iter().map(|p| (p.0, p.1, 0.0)).collect();
    }
    let sharp = |a: Point, b: Point, c: Point| {
        wrap(direction(b, c) - direction(a, b)).abs() > CORNER.to_radians()
    };
    let corners = |points: &[Point]| -> Vec<usize> {
        (1..points.len() - 1)
            .filter(|&i| sharp(points[i - 1], points[i], points[i + 1]))
            .collect()
    };
    let last = points.len() - 1;
    let mut cuts = corners(&points);
    let mut closed = points[0] == points[last] && !sharp(points[last - 1], points[0], points[1]);
    if let (true, Some(&first)) = (closed, cuts.first()) {
        // Start at a corner, so the curve through the old start is whole.
        points.pop();
        points.rotate_left(first);
        points.push(points[0]);
        cuts = corners(&points);
        closed = false;
    }
    cuts.insert(0, 0);
    cuts.push(last);
    let mut out = Vec::new();
    for cut in cuts.windows(2) {
        out.extend(fit_run(&points[cut[0]..=cut[1]], closed));
    }
    out.push((points[last].0, points[last].1, 0.0));
    out
}

/// Points along the arc from `a` to `b`, without `a`.
pub fn arc_points(a: Point, b: Point, sweep: f64) -> Vec<Point> {
    const STEP: f64 = 0.1;
    if sweep.abs() < 1e-9 {
        return vec![b];
    }
    let k = 0.5 / (sweep / 2.0).tan();
    let cx = (a.0 + b.0) / 2.0 - (b.1 - a.1) * k;
    let cy = (a.1 + b.1) / 2.0 + (b.0 - a.0) * k;
    let steps = (sweep.abs() / STEP).ceil().max(1.0) as u32;
    let (rx, ry) = (a.0 - cx, a.1 - cy);
    let mut out: Vec<Point> = (1..steps)
        .map(|i| {
            let (s, c) = (sweep * f64::from(i) / f64::from(steps)).sin_cos();
            (cx + rx * c - ry * s, cy + rx * s + ry * c)
        })
        .collect();
    out.push(b);
    out
}

/// How far `p` is from `line`.
pub fn to_line(p: Point, line: &[Point]) -> f64 {
    let far = line.windows(2).map(|ends| to_segment(p, ends[0], ends[1]));
    far.fold(f64::INFINITY, f64::min)
}

fn to_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// `angle` within half a turn of 0.
fn wrap(angle: f64) -> f64 {
    let within = angle % TAU;
    if within > PI {
        within - TAU
    } else if within < -PI {
        within + TAU
    } else {
        within
    }
}

fn direction(a: Point, b: Point) -> f64 {
    (b.1 - a.1).atan2(b.0 - a.0)
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Arcs leaving `a` in direction `ta` and reaching `b` in `tb`.
fn biarc(a: Point, ta: f64, b: Point, tb: f64) -> Option<Vec<Vertex>> {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let chord = vy.atan2(vx);
    let (first, last) = (wrap(chord - ta), wrap(tb - chord));
    if first.abs() > FRAC_PI_2 || last.abs() > FRAC_PI_2 {
        return None;
    }
    if (first - last).abs() < 1e-6 {
        return Some(vec![(a.0, a.1, first + last)]);
    }
    let (ax, ay, bx, by) = (ta.cos(), ta.sin(), tb.cos(), tb.sin());
    let along = vx * (ax + bx) + vy * (ay + by);
    let apart = 2.0 * (1.0 - (ax * bx + ay * by));
    let square = vx * vx + vy * vy;
    let d = if apart >= 1e-9 {
        ((along * along + apart * square).sqrt() - along) / apart
    } else if along > 1e-9 {
        square / (2.0 * along)
    } else {
        return None;
    };
    let middle = (
        (a.0 + b.0 + d * (ax - bx)) / 2.0,
        (a.1 + b.1 + d * (ay - by)) / 2.0,
    );
    Some(vec![
        (a.0, a.1, 2.0 * wrap(direction(a, middle) - ta)),
        (middle.0, middle.1, 2.0 * wrap(tb - direction(middle, b))),
    ])
}

/// Each of `pieces` with where it ends, the last at `end`.
fn with_ends(pieces: &[Vertex], end: Point) -> impl Iterator<Item = (Vertex, Point)> + '_ {
    let ends = pieces.iter().skip(1).map(|p| (p.0, p.1));
    pieces.iter().copied().zip(ends.chain([end]))
}

/// How badly `pieces` follow `line`, or none where they stray. They may turn
/// only the ways `line` does: `left`, `right`.
fn error(pieces: &[Vertex], line: &[Point], left: bool, right: bool) -> Option<f64> {
    let slack = 1f64.to_radians();
    let strays = |sweep: f64| (sweep > slack && !left) || (sweep < -slack && !right);
    if pieces.iter().any(|p| strays(p.2)) {
        return None;
    }
    let mut drawn = vec![line[0]];
    for ((x, y, sweep), end) in with_ends(pieces, line[line.len() - 1]) {
        drawn.extend(arc_points((x, y), end, sweep));
    }
    let inner = &drawn[1..drawn.len() - 1];
    if inner.iter().any(|&p| to_line(p, line) > TOLERANCE) {
        return None;
    }
    let mut total = 0.0;
    for &p in &line[1..line.len() - 1] {
        let off = to_line(p, &drawn);
        if off > TOLERANCE {
            return None;
        }
        total += MISS_COST * (off / TOLERANCE).powi(2);
    }
    Some(total)
}

/// What `pieces`, the last ending at `end`, cost for how they bend.
fn bending(pieces: &[Vertex], end: Point) -> f64 {
    let mut total = 0.0;
    let mut before: Option<f64> = None;
    for ((x, y, sweep), to) in with_ends(pieces, end) {
        let half = sweep.abs() / 2.0;
        // Straight, near enough: a curve of a hundred capitals' radius.
        let curve = (2.0 * half.sin() / distance((x, y), to).max(1e-9)).max(1e-3);
        total += BEND_COST * sweep.abs() * curve;
        if let Some(before) = before {
            total += UNEVEN_COST * (before / curve).ln().powi(2);
        }
        before = Some(curve);
    }
    total
}

/// Directions a smooth curve may pass a vertex in, between the pieces before
/// and after it: each its direction, and whether it may be run into.
fn between(before: (f64, bool), after: (f64, bool)) -> Vec<f64> {
    let turn = wrap(after.0 - before.0);
    let mut out = vec![before.0 + turn / 2.0];
    out.extend([before, after].iter().filter(|way| way.1).map(|way| way.0));
    for quarter in 0..4 {
        let part = wrap(f64::from(quarter) * FRAC_PI_2 - before.0);
        if turn != 0.0 && part / turn > 0.0 && part / turn < 1.0 {
            out.push(before.0 + part);
        }
    }
    out
}

/// A way on from a vertex, passed in one of its directions (`from`), to
/// another (`to`), passed in one of that one's (`into`).
struct Step {
    from: usize,
    to: usize,
    into: usize,
    cost: f64,
    pieces: Vec<Vertex>,
}

/// What it costs to have come this far, and how.
type Way = (f64, Vec<Vertex>);

/// A stretch with no sharp corner inside.
struct Run {
    /// Each piece's length.
    size: Vec<f64>,
    /// The directions each vertex may be passed in.
    passing: Vec<Vec<f64>>,
    /// The ways on from each vertex, whatever comes before.
    steps: Vec<Vec<Step>>,
}

/// Fits a run with no sharp corner inside; one that's `closed` has none at
/// its ends either. Gives no vertex for the last point.
fn fit_run(points: &[Point], closed: bool) -> Vec<Vertex> {
    let straight = |points: &[Point]| points.iter().map(|p| (p.0, p.1, 0.0)).collect();
    let rest = &points[..points.len() - 1];
    if rest.len() == 1 {
        return straight(rest);
    }
    let run = Run::new(points, closed);
    let found = if closed {
        // It has to end in the direction it starts in.
        let ways = (0..run.passing[0].len()).filter_map(|way| run.search(Some(way)));
        cheapest(ways)
    } else {
        run.search(None)
    };
    found.map_or_else(|| straight(rest), |(_, pieces)| pieces)
}

fn cheapest(ways: impl Iterator<Item = Way>) -> Option<Way> {
    ways.min_by(|a, b| a.0.total_cmp(&b.0))
}

impl Run {
    fn new(points: &[Point], closed: bool) -> Self {
        let n = points.len();
        let pairs = || points.windows(2).map(|p| (p[0], p[1]));
        let way: Vec<f64> = pairs().map(|(a, b)| direction(a, b)).collect();
        let size: Vec<f64> = pairs().map(|(a, b)| distance(a, b)).collect();
        // The lengths of those that are level or upright.
        let square: Vec<f64> = pairs()
            .zip(&size)
            .map(|((a, b), &size)| {
                let square = (a.0 - b.0).abs() < 1e-9 || (a.1 - b.1).abs() < 1e-9;
                if square {
                    size
                } else {
                    0.0
                }
            })
            .collect();
        let mut turn = vec![0.0];
        turn.extend(way.windows(2).map(|w| wrap(w[1] - w[0])));
        turn.push(0.0);
        let run_into = |i: usize| (way[i], size[i] >= STEADY || square[i] > 0.0);

        let (first, last) = if closed {
            let ends = between(run_into(n - 2), run_into(0));
            (ends.clone(), ends)
        } else {
            // A curve's end carries on turning as it did at the next vertex.
            (
                vec![way[0], way[0] - turn[1] / 2.0],
                vec![way[n - 2], way[n - 2] + turn[n - 2] / 2.0],
            )
        };
        let mut passing = vec![first];
        passing.extend((1..n - 1).map(|i| between(run_into(i - 1), run_into(i))));
        passing.push(last);

        let mut steps = Vec::new();
        for i in 0..n - 1 {
            let mut on = Vec::new();
            for j in i + 1..n {
                let line = &points[i..=j];
                let found = on.len();
                for (from, &ta) in passing[i].iter().enumerate() {
                    for (into, &tb) in passing[j].iter().enumerate() {
                        let ends = [wrap(way[i] - ta), wrap(tb - way[j - 1])];
                        let inner = || ends.iter().chain(&turn[i + 1..j]);
                        let left = inner().any(|&t| t > 1e-6);
                        let right = inner().any(|&t| t < -1e-6);
                        let Some(pieces) = biarc(points[i], ta, points[j], tb) else {
                            continue;
                        };
                        let Some(error) = error(&pieces, line, left, right) else {
                            continue;
                        };
                        // Bending what the font has straight costs by its length.
                        let mut bent = 0.0;
                        if pieces.iter().any(|p| p.2.abs() > 1e-6) {
                            let over = square[i..j].iter().map(|s| (s - STRAIGHT).max(0.0));
                            bent = STRAIGHT_COST * over.map(|s| s * s).sum::<f64>();
                            bent += bending(&pieces, points[j]);
                        }
                        on.push(Step {
                            from,
                            to: j,
                            into,
                            cost: error + bent + PIECE_COST * pieces.len() as f64,
                            pieces,
                        });
                    }
                }
                if on.len() == found && j > i + 2 {
                    break;
                }
            }
            steps.push(on);
        }
        Self {
            size,
            passing,
            steps,
        }
    }

    /// The cheapest way along it all; if `start` is given, starting and
    /// ending in that one of the first vertex's directions.
    fn search(&self, start: Option<usize>) -> Option<Way> {
        let is_end = |way: usize| start.is_none_or(|start| way == start);
        // The cheapest way to each vertex in each direction, so far.
        let mut best: Vec<Vec<Option<Way>>> =
            self.passing.iter().map(|p| vec![None; p.len()]).collect();
        for (way, best) in best[0].iter_mut().enumerate() {
            *best = is_end(way).then(|| (0.0, Vec::new()));
        }
        for (i, steps) in self.steps.iter().enumerate() {
            if i > 0 {
                // From any direction into any other, for the price of a kink.
                let Some((cost, pieces)) = cheapest(best[i].iter().flatten().cloned()) else {
                    continue;
                };
                let long = self.size[i - 1].min(self.size[i]) >= LONG;
                let kinked = cost + if long { 0.0 } else { KINK_COST };
                for way in &mut best[i] {
                    if way.as_ref().is_none_or(|way| way.0 > kinked) {
                        *way = Some((kinked, pieces.clone()));
                    }
                }
            }
            for step in steps {
                let Some((cost, so_far)) = &best[i][step.from] else {
                    continue;
                };
                let total = cost + step.cost;
                let old = &best[step.to][step.into];
                if old.as_ref().is_none_or(|old| total < old.0 - 1e-9) {
                    let pieces = [so_far.as_slice(), &step.pieces].concat();
                    best[step.to][step.into] = Some((total, pieces));
                }
            }
        }
        let last = best.pop()?.into_iter().enumerate();
        cheapest(last.filter(|(way, _)| is_end(*way)).filter_map(|(_, w)| w))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An octagon has no sharp corner, so it's made round; a square keeps
    /// its corners.
    #[test]
    fn slight_turns_are_smoothed_and_sharp_ones_kept() {
        let ring = |sides: u32| -> Vec<Point> {
            (0..=sides)
                .map(|i| {
                    let angle = f64::from(i % sides) * TAU / f64::from(sides);
                    (angle.cos(), angle.sin())
                })
                .collect()
        };
        let round = fit(&ring(8));
        let turned: f64 = round.iter().map(|p| p.2).sum();
        assert!((turned - TAU).abs() < 1e-6, "{round:?}");
        let square = fit(&ring(4));
        assert_eq!(square.len(), 5);
        assert!(square.iter().all(|p| p.2 == 0.0));
    }

    #[test]
    fn an_arc_goes_round_the_side_its_sweep_says() {
        let half = arc_points((1.0, 0.0), (-1.0, 0.0), PI);
        assert!(half.iter().any(|p| (p.1 - 1.0).abs() < 0.01), "{half:?}");
        assert!(half.iter().all(|p| p.1 > -1e-9));
        assert_eq!(half.last(), Some(&(-1.0, 0.0)));
    }
}
