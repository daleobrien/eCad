//! Maze (R10): an A* search over (cell, layer) on a fine grid round the
//! two ends, with vias where one fits, then the path it finds threaded onto
//! the map layer by layer.
//!
//! Cells are blocked once per layer per try, from the copper index: a cell
//! is free when a track of the route's width centred there keeps every
//! clearance. Only cell centres are tested, so a gap can be misjudged by up
//! to half a pitch; threading lays the exact copper on the topological map,
//! and falls back to threading the whole way at once if that fails.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use super::stage::{Finder, Staged};
use super::{thread, thread_layers, BandShaper, Can, Job, Run, THREAD_SLACK};
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::geometry::{Geometry, Pt, Rect};
use crate::topo::{Map, NoWay, Plan, Steer, OUTER, VIA_COST};

/// The finest pitch, millimetres.
pub const MAZE_PITCH: f64 = 0.1;

/// About the most cells per layer; a larger area gets a coarser pitch.
pub const MAZE_CELLS: usize = 1_000_000;

/// The margin round the two ends for the first try, millimetres.
pub const MAZE_MARGIN: f64 = 5.0;

/// The most states looked at in one try, all layers.
pub const MAZE_SEARCH_LIMIT: usize = 2_000_000;

/// Millimetres added at each change of direction, any angle.
const BEND_COST: f64 = 0.2;

/// What a straight step against the layer's preferred direction costs, per
/// millimetre; a diagonal step costs half as much more.
const AGAINST: f64 = 1.2;

/// `came` for a state reached by a via.
const VIA: u8 = 8;

/// `came` for a state the search started on.
const START: u8 = 9;

/// The eight steps, as (columns, rows); the even ones are straight.
const STEPS: [(i64, i64); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

const NO_WAY: &str = "No way found on the grid";

/// Finds a way on a fine grid on every layer, with vias.
pub struct MazeFinder {
    /// Whether each layer has a preferred direction: the top runs across,
    /// the bottom down, inner layers alternate.
    pub prefer: bool,
}

/// The cells searched: a square grid of `nx` × `ny` points from `origin`,
/// `pitch` apart. A cell is its centre point.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Window {
    origin: Pt,
    pitch: f64,
    nx: usize,
    ny: usize,
}

/// The box to search: with `Some(m)`, round `a` and `b` grown by `m` and
/// clipped to the outline's bounding box; with `None`, the whole bounding
/// box. None if the outline is empty or the box has no extent.
fn area(a: Pt, b: Pt, outline: &[Pt], margin: Option<f64>) -> Option<(Pt, Pt)> {
    let first = *outline.first()?;
    let (mut lo, mut hi) = (first, first);
    for p in outline {
        lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    if let Some(m) = margin {
        lo = Pt::new(lo.x.max(a.x.min(b.x) - m), lo.y.max(a.y.min(b.y) - m));
        hi = Pt::new(hi.x.min(a.x.max(b.x) + m), hi.y.min(a.y.max(b.y) + m));
    }
    (hi.x > lo.x && hi.y > lo.y).then_some((lo, hi))
}

impl Window {
    /// The window round `a` and `b` (see [`area`]), at [`MAZE_PITCH`] or
    /// coarser so it has about [`MAZE_CELLS`] cells at most.
    pub(crate) fn round(a: Pt, b: Pt, outline: &[Pt], margin: Option<f64>) -> Option<Window> {
        let (lo, hi) = area(a, b, outline, margin)?;
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        let pitch = MAZE_PITCH.max((w * h / MAZE_CELLS as f64).sqrt());
        Some(Window {
            origin: lo,
            pitch,
            nx: (w / pitch).ceil() as usize + 1,
            ny: (h / pitch).ceil() as usize + 1,
        })
    }

    fn cells(&self) -> usize {
        self.nx * self.ny
    }

    /// The centre of `cell`.
    pub(crate) fn at(&self, (i, j): (usize, usize)) -> Pt {
        Pt::new(
            self.origin.x + i as f64 * self.pitch,
            self.origin.y + j as f64 * self.pitch,
        )
    }

    /// `cell`'s place in a layer's flat vectors.
    pub(crate) fn index(&self, (i, j): (usize, usize)) -> usize {
        j * self.nx + i
    }

    fn cell(&self, index: usize) -> (usize, usize) {
        (index % self.nx, index / self.nx)
    }

    /// The cell nearest `p`.
    pub(crate) fn snap(&self, p: Pt) -> (usize, usize) {
        let cell = |v: f64, n: usize| ((v / self.pitch).round().max(0.0) as usize).min(n - 1);
        (
            cell(p.x - self.origin.x, self.nx),
            cell(p.y - self.origin.y, self.ny),
        )
    }

    /// `cell` and the cells round it, nearest `p` first.
    fn near(&self, cell: (usize, usize), p: Pt) -> Vec<(usize, usize)> {
        let mut cells = Vec::new();
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                let (i, j) = (cell.0 as i64 + di, cell.1 as i64 + dj);
                if i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny {
                    cells.push((i as usize, j as usize));
                }
            }
        }
        cells.sort_by(|a, b| self.at(*a).distance(p).total_cmp(&self.at(*b).distance(p)));
        cells
    }

    /// The distance between two cells along the eight ways: straight and
    /// diagonal steps.
    fn octile(&self, a: (usize, usize), b: (usize, usize)) -> f64 {
        let (dx, dy) = (a.0.abs_diff(b.0) as f64, a.1.abs_diff(b.1) as f64);
        (dx.max(dy) + (std::f64::consts::SQRT_2 - 1.0) * dx.min(dy)) * self.pitch
    }

    /// The box its cell centres span.
    fn rect(&self) -> Rect {
        Rect::from_corners(self.origin, self.at((self.nx - 1, self.ny - 1)))
    }

    /// The columns and rows whose centres are inside `r`, if any.
    fn span(&self, r: Rect) -> Option<((usize, usize), (usize, usize))> {
        // A hair's give, so a centre on the box's edge isn't lost to rounding.
        let first = |v: f64| ((v / self.pitch - 1e-9).ceil().max(0.0)) as usize;
        let last = |v: f64, n: usize| {
            let k = (v / self.pitch + 1e-9).floor();
            (k >= 0.0).then(|| (k as usize).min(n - 1))
        };
        let (i0, j0) = (first(r.x - self.origin.x), first(r.y - self.origin.y));
        let i1 = last(r.max_x() - self.origin.x, self.nx)?;
        let j1 = last(r.max_y() - self.origin.y, self.ny)?;
        (i0 <= i1 && j0 <= j1).then_some(((i0, i1), (j0, j1)))
    }
}

/// Which cells of `window` on `layer` a track of `map`'s width can't be
/// centred on (true is blocked): off the board, too near its edge, or too
/// near another net's copper or a keep-out.
pub(crate) fn blocked(job: &Job, map: &Map, window: &Window, layer: CopperLayer) -> Vec<bool> {
    let (half, start) = (map.half(), map.start());
    let router = job.router;
    let limits = router.limits();
    let outline = &job.setup.outline;
    let mut blocked = vec![true; window.cells()];

    // The board: open the cells inside the outline, row by row (even-odd).
    let n = outline.len();
    for j in 0..window.ny {
        let y = window.at((0, j)).y;
        let mut xs: Vec<f64> = (0..n)
            .filter_map(|k| {
                let (p, q) = (outline[k], outline[(k + 1) % n]);
                ((p.y > y) != (q.y > y)).then_some(p.x + (y - p.y) * (q.x - p.x) / (q.y - p.y))
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        for &[x0, x1] in xs.as_chunks::<2>().0 {
            let first = ((x0 - window.origin.x) / window.pitch).floor().max(0.0) as usize;
            let last = ((x1 - window.origin.x) / window.pitch).ceil().max(0.0) as usize;
            for i in first..=last.min(window.nx - 1) {
                let c = window.at((i, j));
                if c.x > x0 && c.x < x1 {
                    blocked[window.index((i, j))] = false;
                }
            }
        }
    }

    // The board's edge.
    let edge = limits.fab.edge + half;
    for k in 0..n {
        let (p, q) = (outline[k], outline[(k + 1) % n]);
        let Some(((i0, i1), (j0, j1))) = window.span(Rect::from_corners(p, q).inset(edge)) else {
            continue;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                if Geometry::distance_to_segment(window.at((i, j)), p, q) < edge {
                    blocked[window.index((i, j))] = true;
                }
            }
        }
    }

    // Other nets' copper and keep-outs.
    let index = router.index();
    let reach = window.rect().inset(half + limits.widest_gap());
    for s in index.near(layer_bit(layer), reach) {
        let shape = &index.shapes[s];
        if start.owns(shape) {
            continue;
        }
        let grow = router.needs(start, shape) + half;
        let Some(((i0, i1), (j0, j1))) = window.span(shape.bounds.inset(grow)) else {
            continue;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                let at = window.index((i, j));
                if blocked[at] {
                    continue;
                }
                let c = window.at((i, j));
                if shape.distance_to_segment(c, c) < grow - 1e-6 {
                    blocked[at] = true;
                }
            }
        }
    }
    blocked
}

/// A state waiting to be looked at: smallest estimate first, and on a tie
/// the larger cost so far.
struct Open {
    guess: f64,
    cost: f64,
    state: u32,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    // Reversed for the guess, so the heap gives the smallest first.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .guess
            .total_cmp(&self.guess)
            .then(self.cost.total_cmp(&other.cost))
    }
}

/// Whether `layer` (at `k` in the stack) prefers running across (x).
fn across(layer: CopperLayer, k: usize) -> bool {
    match layer {
        CopperLayer::Top => true,
        CopperLayer::Bottom => false,
        CopperLayer::Inner(_) => k % 2 == 0,
    }
}

/// Whether `b` is on the straight run from `a` to `c`.
fn collinear(a: Pt, b: Pt, c: Pt) -> bool {
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    cross.abs() < 1e-9
}

/// `line` without the points in the middle of straight runs.
fn straighten(points: Vec<Pt>) -> Vec<Pt> {
    let mut line: Vec<Pt> = Vec::new();
    for p in points {
        while line.len() >= 2 && collinear(line[line.len() - 2], line[line.len() - 1], p) {
            line.pop();
        }
        line.push(p);
    }
    line
}

impl MazeFinder {
    /// One try on `window`: the runs of the way found, layer by layer.
    fn search(
        &self,
        job: &Job,
        map: &Map,
        window: &Window,
        from: (Pt, u32),
        to: (Pt, u32),
    ) -> Result<Vec<Run>, NoWay> {
        let stack = &job.setup.stack;
        let first_of = |layers: u32| {
            stack
                .iter()
                .copied()
                .find(|layer| layers & layer_bit(*layer) != 0)
        };
        // Each layer's blocked cells.
        let shut: Vec<Vec<bool>> = stack
            .iter()
            .map(|layer| blocked(job, map, window, *layer))
            .collect();
        let n = window.cells();
        let inner = stack.iter().any(|l| matches!(l, CopperLayer::Inner(_)));
        let face: Vec<f64> = stack
            .iter()
            .map(|l| {
                if inner && !matches!(l, CopperLayer::Inner(_)) {
                    OUTER
                } else {
                    1.0
                }
            })
            .collect();
        let prefer = |k: usize, step: usize| -> f64 {
            if !self.prefer {
                return 1.0;
            }
            let (di, dj) = STEPS[step];
            if di != 0 && dj != 0 {
                1.0 + (AGAINST - 1.0) / 2.0
            } else if (dj == 0) == across(stack[k], k) {
                1.0
            } else {
                AGAINST
            }
        };

        let states = stack.len() * n;
        let mut cost = vec![f32::INFINITY; states];
        let mut parent = vec![u32::MAX; states];
        let mut closed = vec![false; states];
        let mut came = vec![START; states];
        let mut heap = BinaryHeap::new();

        let goal = window.snap(to.0);
        let goals: Vec<usize> = (0..stack.len())
            .filter(|k| to.1 & layer_bit(stack[*k]) != 0)
            .flat_map(|k| {
                window
                    .near(goal, to.0)
                    .into_iter()
                    .map(move |cell| k * n + window.index(cell))
            })
            .filter(|s| !shut[s / n][s % n])
            .collect();
        let guess = |k: usize, cell: (usize, usize)| {
            let off = if to.1 & layer_bit(stack[k]) == 0 {
                VIA_COST
            } else {
                0.0
            };
            window.octile(cell, goal) + off
        };

        for k in 0..stack.len() {
            if from.1 & layer_bit(stack[k]) == 0 {
                continue;
            }
            for cell in window.near(window.snap(from.0), from.0) {
                let at = window.index(cell);
                if shut[k][at] {
                    continue;
                }
                let g = from.0.distance(window.at(cell)) * face[k];
                let s = k * n + at;
                if (g as f32) < cost[s] {
                    cost[s] = g as f32;
                    heap.push(Open {
                        guess: g + guess(k, cell),
                        cost: g,
                        state: s as u32,
                    });
                }
            }
        }
        if heap.is_empty() {
            return Err(NoWay {
                reason: "The start is too close to another net's copper".into(),
                near: first_of(from.1).map(|layer| (from.0, layer)),
            });
        }
        if goals.is_empty() {
            return Err(NoWay {
                reason: "The end is too close to another net's copper".into(),
                near: first_of(to.1).map(|layer| (to.0, layer)),
            });
        }

        let mut fits = vec![0u8; n];
        let mut looked = 0;
        let mut nearest: Option<(f64, Pt, CopperLayer)> = None;
        let mut found = None;
        while let Some(Open { state, .. }) = heap.pop() {
            let s = state as usize;
            if closed[s] {
                continue;
            }
            closed[s] = true;
            looked += 1;
            let (k, at) = (s / n, s % n);
            let cell = window.cell(at);
            let here = window.at(cell);
            let left = here.distance(to.0);
            if nearest.is_none_or(|(best, _, _)| left < best) {
                nearest = Some((left, here, stack[k]));
            }
            if goals.contains(&s) {
                found = Some(s);
                break;
            }
            if looked > MAZE_SEARCH_LIMIT {
                break;
            }
            let g = f64::from(cost[s]);
            let came_here = came[s];
            let mut relax = |next: usize, g: f64, how: u8, heap: &mut BinaryHeap<Open>| {
                if closed[next] || (g as f32) >= cost[next] {
                    return;
                }
                cost[next] = g as f32;
                parent[next] = state;
                came[next] = how;
                let (k2, c2) = (next / n, window.cell(next % n));
                heap.push(Open {
                    guess: g + guess(k2, c2),
                    cost: g,
                    state: next as u32,
                });
            };
            let here_shut = &shut[k];
            for (d, (di, dj)) in STEPS.iter().enumerate() {
                let (i, j) = (cell.0 as i64 + di, cell.1 as i64 + dj);
                if i < 0 || j < 0 || i as usize >= window.nx || j as usize >= window.ny {
                    continue;
                }
                let next = (i as usize, j as usize);
                if here_shut[window.index(next)] {
                    continue;
                }
                let diagonal = *di != 0 && *dj != 0;
                if diagonal
                    && (here_shut[window.index((next.0, cell.1))]
                        || here_shut[window.index((cell.0, next.1))])
                {
                    continue;
                }
                let length = if diagonal {
                    std::f64::consts::SQRT_2
                } else {
                    1.0
                };
                let mut step = window.pitch * length * face[k] * prefer(k, d);
                if came_here < VIA && usize::from(came_here) != d {
                    step += BEND_COST;
                }
                relax(k * n + window.index(next), g + step, d as u8, &mut heap);
            }
            if stack.len() > 1 && came_here != VIA {
                if fits[at] == 0 {
                    fits[at] = if map.via_fits(job.router, here) { 1 } else { 2 };
                }
                if fits[at] == 1 {
                    for (k2, other) in shut.iter().enumerate() {
                        if k2 != k && !other[at] {
                            relax(k2 * n + at, g + VIA_COST, VIA, &mut heap);
                        }
                    }
                }
            }
        }

        let Some(last) = found else {
            return Err(NoWay {
                reason: NO_WAY.into(),
                near: nearest.map(|(_, at, layer)| (at, layer)),
            });
        };
        let mut path = vec![last];
        while parent[*path.last().unwrap_or(&last)] != u32::MAX {
            path.push(parent[*path.last().unwrap_or(&last)] as usize);
        }
        path.reverse();
        let mut runs = Vec::new();
        let mut run = Run {
            layer: stack[path[0] / n],
            line: vec![from.0],
        };
        for s in path {
            let (layer, p) = (stack[s / n], window.at(window.cell(s % n)));
            if layer != run.layer {
                let next = Run {
                    layer,
                    line: vec![p],
                };
                runs.push(std::mem::replace(&mut run, next));
            } else {
                run.line.push(p);
            }
        }
        run.line.push(to.0);
        runs.push(run);
        for run in &mut runs {
            run.line = straighten(std::mem::take(&mut run.line));
        }
        Ok(runs)
    }
}

impl Finder for MazeFinder {
    fn find(
        &self,
        job: &Job,
        map: &Map,
        from: (Pt, u32),
        to: (Pt, u32),
        _steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        let outline = &job.setup.outline;
        let Some(window) = Window::round(from.0, to.0, outline, Some(MAZE_MARGIN)) else {
            return Err(NoWay {
                reason: "The board has no outline".into(),
                near: None,
            });
        };
        let runs = match self.search(job, map, &window, from, to) {
            Err(no) if no.reason == NO_WAY => {
                let near = area(from.0, to.0, outline, Some(MAZE_MARGIN));
                let whole = area(from.0, to.0, outline, None);
                match Window::round(from.0, to.0, outline, None) {
                    Some(all) if near != whole => self.search(job, map, &all, from, to)?,
                    _ => return Err(no),
                }
            }
            found => found?,
        };
        thread_layers(job, map, &runs, THREAD_SLACK).or_else(|_| {
            let mut every: Vec<Pt> = Vec::new();
            for p in runs.iter().flat_map(|run| run.line.iter().copied()) {
                if every.last() != Some(&p) {
                    every.push(p);
                }
            }
            thread(job, map, &every, from, to, THREAD_SLACK)
        })
    }
}

/// Searches a fine grid on every layer, then follows that path.
pub static MAZE: Staged = Staged {
    id: "maze",
    name: "Maze",
    about: "Searches a fine grid on every layer, vias included",
    can: Can {
        steer: false,
        vias: true,
    },
    finder: &MazeFinder { prefer: false },
    shaper: &BandShaper,
};
