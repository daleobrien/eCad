//! The 90° finish: a tight any-angle path redrawn in level and upright
//! pieces only. As at 45° ([`super::diagonal`]), two-piece bends are tried
//! first, reaching as far along the path as they stay clear. Where one of
//! the path's corners can't be reached so, stepping along it would leave a
//! staircase, so the way is found afresh ([`Lines`]): a search along the
//! level and upright lines that just clear the copper near the path.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::geometry::{Geometry, Pt, Rect};
use crate::route::{square_bends, Router, Start};
use crate::tuning;

/// How far from the path copper may be for the search to go along its
/// edges, millimetres.
const NEAR: f64 = 3.0;

/// The most lines each way the search runs along: those of the copper
/// nearest the path.
const MOST_LINES: usize = 72;

/// Two lines nearer than this are one, millimetres.
const SAME_LINE: f64 = 1e-3;

/// How far past the room copper needs a line runs, millimetres: rounding.
const HAIR: f64 = 1e-5;

/// `tight` (from its start to its end) redrawn in level and upright pieces on
/// `layer`, `half` either side, and whether it could be. `tight` itself when
/// it couldn't.
pub(super) fn redraw(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    tight: &[Pt],
) -> (Vec<Pt>, bool) {
    let (Some(&first), Some(&end)) = (tight.first(), tight.last()) else {
        return (Vec::new(), true);
    };
    let clear = |from: Pt, way: &[Pt]| {
        router
            .in_the_way(start, layer, half, from, way, end)
            .is_none()
            && router.clear_of_edge(half, from, way)
    };
    if first.distance(end) < 1e-9 {
        return (tight.to_vec(), true);
    }
    if let Some(way) = by_bends(tight, &clear) {
        return (way, true);
    }
    match Lines::round(router, start, (layer, half), tight).way(first, end, &clear) {
        Some(way) => (way, true),
        None => (tight.to_vec(), false),
    }
}

/// `tight` by two-piece bends between its corners, each reaching as far
/// along it as is `clear`; `None` where one can't be reached.
fn by_bends(tight: &[Pt], clear: &impl Fn(Pt, &[Pt]) -> bool) -> Option<Vec<Pt>> {
    let mut out = vec![tight[0]];
    let mut i = 0;
    while i + 1 < tight.len() {
        let from = tight[i];
        let last = (i + super::diagonal::REACH).min(tight.len() - 1);
        let (j, way) = (i + 1..=last).rev().find_map(|j| {
            let mut ways = square_bends(from, tight[j]).into_iter();
            ways.find(|way| clear(from, way)).map(|way| (j, way))
        })?;
        out.extend(way);
        i = j;
    }
    Some(joined(out))
}

/// `points` without repeats or corners it goes straight on at.
fn joined(points: Vec<Pt>) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_some_and(|q| q.distance(p) < 1e-9) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let (u, v) = (b - a, p - b);
            let level = u.y.abs() < 1e-9 && v.y.abs() < 1e-9 && u.x * v.x > 0.0;
            let upright = u.x.abs() < 1e-9 && v.x.abs() < 1e-9 && u.y * v.y > 0.0;
            if level || upright {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// The lines a search runs along: upright ones at `xs`, level ones at `ys`,
/// each in order.
struct Lines {
    xs: Vec<f64>,
    ys: Vec<f64>,
}

/// Where the search is: a crossing (its column and row), and whether it came
/// there along a level line (`None` at the start).
type At = (usize, usize, Option<bool>);

impl Lines {
    /// The lines through `tight`'s corners, and along the edges of the room
    /// the copper near it needs.
    fn round(
        router: &Router,
        start: Start,
        (layer, half): (CopperLayer, f64),
        tight: &[Pt],
    ) -> Lines {
        let mut lines = Lines {
            xs: Vec::new(),
            ys: Vec::new(),
        };
        // The ends first, so nothing else stands in for them.
        let ends = [tight[0], tight[tight.len() - 1]];
        for p in ends.iter().chain(tight) {
            add(&mut lines.xs, p.x);
            add(&mut lines.ys, p.y);
        }
        let index = router.index();
        let reach = NEAR + half + router.limits().widest_gap();
        let mut near: Vec<(f64, usize)> = Vec::new();
        for w in tight.windows(2) {
            let area = Rect::from_corners(w[0], w[1]).inset(reach);
            for s in index.near(layer_bit(layer), area) {
                let shape = &index.shapes[s];
                if start.owns(shape) {
                    continue;
                }
                let (c, b) = (shape.bounds.center(), shape.bounds);
                let size = (b.max_x() - b.min_x()).hypot(b.max_y() - b.min_y()) / 2.0;
                let off = Geometry::distance_to_segment(c, w[0], w[1]) - size;
                if off < reach {
                    near.push((off, s));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, s) in near {
            let shape = &index.shapes[s];
            let room = shape.bounds.inset(router.needs(start, shape) + half + HAIR);
            for x in [room.min_x(), room.max_x()] {
                add(&mut lines.xs, x);
            }
            for y in [room.min_y(), room.max_y()] {
                add(&mut lines.ys, y);
            }
            if lines.xs.len() >= MOST_LINES && lines.ys.len() >= MOST_LINES {
                break;
            }
        }
        lines.xs.sort_by(f64::total_cmp);
        lines.ys.sort_by(f64::total_cmp);
        lines
    }

    /// The shortest way from `from` to `to` along the lines, a bend costing
    /// as much as Maze's, each piece `clear`.
    fn way(&self, from: Pt, to: Pt, clear: &impl Fn(Pt, &[Pt]) -> bool) -> Option<Vec<Pt>> {
        let place = |p: Pt| Some((on(&self.xs, p.x)?, on(&self.ys, p.y)?));
        let ((i, j), goal) = (place(from)?, place(to)?);
        let point = |(i, j): (usize, usize)| Pt::new(self.xs[i], self.ys[j]);
        let far = |at: (usize, usize)| {
            let (p, q) = (point(at), point(goal));
            (p.x - q.x).abs() + (p.y - q.y).abs()
        };
        let bend = tuning::current().maze.bend_cost;
        // Costs are never negative, so their bits order as they do.
        let mut open = BinaryHeap::from([Reverse((far((i, j)).to_bits(), (i, j, None)))]);
        let mut best: HashMap<At, (f64, Option<At>)> = HashMap::from([((i, j, None), (0.0, None))]);
        let mut done: std::collections::HashSet<At> = Default::default();
        let mut asked: HashMap<(usize, usize, bool), bool> = HashMap::new();
        while let Some(Reverse((_, at))) = open.pop() {
            if !done.insert(at) {
                continue;
            }
            let (i, j, came) = at;
            let cost = best[&at].0;
            if (i, j) == goal {
                let mut points = vec![to];
                let mut now = best[&at].1;
                while let Some(before) = now {
                    points.push(point((before.0, before.1)));
                    now = best[&before].1;
                }
                points.reverse();
                points[0] = from;
                return Some(joined(points));
            }
            let steps = [
                (i.checked_sub(1).map(|i| (i, j)), true),
                ((i + 1 < self.xs.len()).then_some((i + 1, j)), true),
                (j.checked_sub(1).map(|j| (i, j)), false),
                ((j + 1 < self.ys.len()).then_some((i, j + 1)), false),
            ];
            for (next, level) in steps {
                let Some(next) = next else { continue };
                let state = (next.0, next.1, Some(level));
                if done.contains(&state) {
                    continue;
                }
                let turned = came.is_some_and(|was| was != level);
                let there =
                    cost + point((i, j)).distance(point(next)) + if turned { bend } else { 0.0 };
                if best.get(&state).is_some_and(|(was, _)| *was <= there) {
                    continue;
                }
                let piece = (i.min(next.0), j.min(next.1), level);
                let free = *asked
                    .entry(piece)
                    .or_insert_with(|| clear(point((i, j)), &[point(next)]));
                if free {
                    best.insert(state, (there, Some(at)));
                    open.push(Reverse(((there + far(next)).to_bits(), state)));
                }
            }
        }
        None
    }
}

/// Put a line at `v` among `lines`, unless one is there or there are enough.
fn add(lines: &mut Vec<f64>, v: f64) {
    if lines.len() < MOST_LINES && lines.iter().all(|l| (l - v).abs() >= SAME_LINE) {
        lines.push(v);
    }
}

/// The line `v` is on.
fn on(lines: &[f64], v: f64) -> Option<usize> {
    lines.iter().position(|l| (l - v).abs() < SAME_LINE)
}
