//! The grid engine (R4): an example engine. It searches a square grid on
//! one layer with A*, then threads the path it finds onto the map. It isn't
//! meant to be good; it shows how a new way of finding is added.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use super::stage::{Finder, Staged};
use super::{thread, BandShaper, Can, Job, THREAD_SLACK};
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::geometry::Pt;
use crate::route::Step;
use crate::topo::{Map, NoWay, Plan, Steer};

/// The distance between grid points, millimetres.
pub const GRID_PITCH: f64 = 0.25;

/// The most cells along a side; a larger board gets a coarser pitch.
const GRID_CELLS: usize = 400;

/// The most cells the search looks at before it gives up.
pub const GRID_SEARCH_LIMIT: usize = 200_000;

/// Finds a way on a grid, on one layer.
pub struct GridFinder;

/// A square grid over the board's bounds.
struct Grid {
    origin: Pt,
    pitch: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    /// The grid over `outline`, or none if it has no extent.
    fn over(outline: &[Pt]) -> Option<Self> {
        let first = *outline.first()?;
        let (mut lo, mut hi) = (first, first);
        for p in outline {
            lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        let span = (GRID_CELLS - 1) as f64;
        let pitch = GRID_PITCH.max(w / span).max(h / span);
        Some(Self {
            origin: lo,
            pitch,
            nx: (w / pitch).floor() as usize + 1,
            ny: (h / pitch).floor() as usize + 1,
        })
    }

    fn at(&self, (i, j): (usize, usize)) -> Pt {
        Pt::new(
            self.origin.x + i as f64 * self.pitch,
            self.origin.y + j as f64 * self.pitch,
        )
    }

    fn index(&self, (i, j): (usize, usize)) -> usize {
        j * self.nx + i
    }

    /// The cell nearest `p`.
    fn snap(&self, p: Pt) -> (usize, usize) {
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
}

/// A cell waiting in the open set, cheapest first.
struct Open {
    score: f64,
    cell: (usize, usize),
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.score.total_cmp(&other.score) == Ordering::Equal
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.score.total_cmp(&self.score)
    }
}

/// Whether a route of `map`'s width can run straight from `a` to `b` on
/// `layer`. A step that has to go round something isn't straight, so it
/// counts as closed: only the way `[b]` (or no way, for a standstill) is open.
fn open(job: &Job, map: &Map, layer: CopperLayer, a: Pt, b: Pt) -> bool {
    match job.router.step(map.start(), layer, map.half(), a, b) {
        Step::Clear(way) => match way.as_slice() {
            [] => true,
            [only] => only.distance(b) < 1e-9,
            _ => false,
        },
        Step::Blocked(_) => false,
    }
}

/// Whether `line` has `b` on the straight run from `a` to `c`.
fn collinear(a: Pt, b: Pt, c: Pt) -> bool {
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    cross.abs() < 1e-9
}

impl Finder for GridFinder {
    fn find(
        &self,
        job: &Job,
        map: &Map,
        from: (Pt, u32),
        to: (Pt, u32),
        _steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        let shared = from.1 & to.1;
        let Some(layer) = job
            .setup
            .stack
            .iter()
            .copied()
            .find(|layer| shared & layer_bit(*layer) != 0)
        else {
            return Err(NoWay {
                reason: "The grid engine routes on one layer".into(),
                near: None,
            });
        };
        let lost = |near: Option<Pt>| NoWay {
            reason: "No way found on the grid".into(),
            near: near.map(|p| (p, layer)),
        };
        let Some(grid) = Grid::over(&job.setup.outline) else {
            return Err(lost(None));
        };
        let (a, b) = (from.0, to.0);
        let goal = grid.snap(b);
        let ends: Vec<(usize, usize)> = grid
            .near(goal, b)
            .into_iter()
            .filter(|cell| open(job, map, layer, grid.at(*cell), b))
            .collect();

        let cells = grid.nx * grid.ny;
        let mut cost = vec![f64::INFINITY; cells];
        let mut parent: Vec<Option<(usize, usize)>> = vec![None; cells];
        let mut done = vec![false; cells];
        let mut heap = BinaryHeap::new();
        for cell in grid.near(grid.snap(a), a) {
            if open(job, map, layer, a, grid.at(cell)) {
                let g = a.distance(grid.at(cell));
                cost[grid.index(cell)] = g;
                heap.push(Open {
                    score: g + grid.octile(cell, goal),
                    cell,
                });
            }
        }

        let mut expanded = 0;
        let mut best: Option<((usize, usize), f64)> = None;
        let mut found = None;
        while let Some(Open { cell, .. }) = heap.pop() {
            let at = grid.index(cell);
            if done[at] {
                continue;
            }
            done[at] = true;
            expanded += 1;
            let here = grid.at(cell);
            let gap = here.distance(b);
            if best.is_none_or(|(_, least)| gap < least) {
                best = Some((cell, gap));
            }
            if ends.contains(&cell) {
                found = Some(cell);
                break;
            }
            if expanded > GRID_SEARCH_LIMIT {
                break;
            }
            for dj in -1i64..=1 {
                for di in -1i64..=1 {
                    let (i, j) = (cell.0 as i64 + di, cell.1 as i64 + dj);
                    if (di == 0 && dj == 0)
                        || i < 0
                        || j < 0
                        || i as usize >= grid.nx
                        || j as usize >= grid.ny
                    {
                        continue;
                    }
                    let next = (i as usize, j as usize);
                    let n = grid.index(next);
                    if done[n] {
                        continue;
                    }
                    let g = cost[at] + here.distance(grid.at(next));
                    if g >= cost[n] || !open(job, map, layer, here, grid.at(next)) {
                        continue;
                    }
                    cost[n] = g;
                    parent[n] = Some(cell);
                    heap.push(Open {
                        score: g + grid.octile(next, goal),
                        cell: next,
                    });
                }
            }
        }

        let Some(last) = found else {
            return Err(lost(best.map(|(cell, _)| grid.at(cell))));
        };
        let mut cells = vec![last];
        while let Some(before) = parent[grid.index(*cells.last().unwrap_or(&last))] {
            cells.push(before);
        }
        cells.reverse();
        let mut points = vec![a];
        points.extend(cells.into_iter().map(|cell| grid.at(cell)));
        points.push(b);
        let mut line: Vec<Pt> = Vec::new();
        for p in points {
            while line.len() >= 2 && collinear(line[line.len() - 2], line[line.len() - 1], p) {
                line.pop();
            }
            line.push(p);
        }
        let bit = layer_bit(layer);
        thread(job, map, &line, (a, bit), (b, bit), THREAD_SLACK)
    }
}

/// Searches a grid on one layer, then follows that path.
pub static GRID: Staged = Staged {
    id: "grid",
    name: "Grid (example)",
    about: "Searches a 0.25 mm grid on one layer, then follows that path",
    can: Can {
        steer: false,
        vias: false,
    },
    finder: &GridFinder,
    shaper: &BandShaper,
};
