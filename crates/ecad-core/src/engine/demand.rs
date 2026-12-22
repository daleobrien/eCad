//! Where copper will be wanted (D1 of `docs/demand_map_plan.md`): a map of
//! the whole board, a value from 0 to 1 per layer and cell, that makes Maze
//! pay more to cross what later connections need. It only prices the grid
//! search ([`Toll`]); whether copper fits is still the exact geometry's to
//! say. Nothing but `ecad-eval` gives Maze one
//! ([`Steer::with_demand`](crate::topo::Steer::with_demand)), so the app
//! routes without.

use std::fmt::Debug;

use super::maze::{Toll, Window};
use crate::geometry::{Geometry, Pt};
use crate::tuning;

/// The most cells a layer of the map has; a larger board gets coarser ones.
const MOST_CELLS: f64 = 250_000.0;

/// How many points across a cell are looked at to tell how much of it a
/// track covers.
const ACROSS: usize = 4;

/// Says where copper will be wanted, as each connection is routed.
pub trait Demand: Debug + Sync {
    /// The map for the connection from `from` to `to`; `None` routes it as
    /// Maze does without one.
    fn map_for(&self, from: Pt, to: Pt) -> Option<DemandMap>;
}

/// How much of each cell will be wanted, 0 (none) to 1 (all of it), layer
/// by layer from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct DemandMap {
    origin: Pt,
    cell: f64,
    nx: usize,
    ny: usize,
    layers: usize,
    /// Row by row, a layer after another.
    wanted: Vec<f32>,
}

impl DemandMap {
    /// A map of nothing wanted over `outline`'s box, on `layers` layers, its
    /// cells `tuning.demand.cell` or coarser. `None` if the box has no
    /// extent.
    pub fn empty(outline: &[Pt], layers: usize) -> Option<Self> {
        let first = *outline.first()?;
        let (mut lo, mut hi) = (first, first);
        for p in outline {
            lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let cell = tuning::current()
            .demand
            .cell
            .max((w * h / MOST_CELLS).sqrt());
        let (nx, ny) = ((w / cell).ceil() as usize, (h / cell).ceil() as usize);
        Some(Self {
            origin: lo,
            cell,
            nx,
            ny,
            layers,
            wanted: vec![0.0; nx * ny * layers],
        })
    }

    pub fn layers(&self) -> usize {
        self.layers
    }

    /// The column or row `v` from the origin is in, of `n`.
    fn place(&self, v: f64, n: usize) -> usize {
        ((v / self.cell).max(0.0) as usize).min(n - 1)
    }

    /// The columns and rows the box from `lo` to `hi` touches.
    fn span(&self, lo: Pt, hi: Pt) -> [std::ops::RangeInclusive<usize>; 2] {
        let across = |v: f64| self.place(v - self.origin.x, self.nx);
        let down = |v: f64| self.place(v - self.origin.y, self.ny);
        [across(lo.x)..=across(hi.x), down(lo.y)..=down(hi.y)]
    }

    /// The share of each cell of `layer` that a line from `a` to `b`, `width`
    /// wide with round ends, covers: cells for [`add`](Self::add).
    pub fn line(&self, layer: usize, a: Pt, b: Pt, width: f64) -> Vec<(usize, f32)> {
        let half = width / 2.0;
        let lo = Pt::new(a.x.min(b.x) - half, a.y.min(b.y) - half);
        let hi = Pt::new(a.x.max(b.x) + half, a.y.max(b.y) + half);
        self.shares(layer, lo, hi, |p| {
            Geometry::distance_to_segment(p, a, b) <= half
        })
    }

    /// The share of each cell of `layer` in the box from `lo` to `hi`.
    pub fn area(&self, layer: usize, lo: Pt, hi: Pt) -> Vec<(usize, f32)> {
        self.shares(layer, lo, hi, |p| {
            p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y
        })
    }

    /// The share of each cell of `layer` round the box from `lo` to `hi`
    /// that's `inside`, from points spread over it.
    fn shares(
        &self,
        layer: usize,
        lo: Pt,
        hi: Pt,
        inside: impl Fn(Pt) -> bool,
    ) -> Vec<(usize, f32)> {
        let [columns, rows] = self.span(lo, hi);
        let step = self.cell / ACROSS as f64;
        let mut out = Vec::new();
        for j in rows {
            for i in columns.clone() {
                let corner = Pt::new(
                    self.origin.x + i as f64 * self.cell,
                    self.origin.y + j as f64 * self.cell,
                );
                let hit = (0..ACROSS * ACROSS)
                    .filter(|n| {
                        inside(Pt::new(
                            corner.x + ((n % ACROSS) as f64 + 0.5) * step,
                            corner.y + ((n / ACROSS) as f64 + 0.5) * step,
                        ))
                    })
                    .count();
                if hit > 0 {
                    let share = hit as f32 / (ACROSS * ACROSS) as f32;
                    out.push(((layer * self.ny + j) * self.nx + i, share));
                }
            }
        }
        out
    }

    /// `cells` wanted too; no cell goes past 1.
    pub fn add(&mut self, cells: &[(usize, f32)]) {
        for &(at, share) in cells {
            self.wanted[at] = (self.wanted[at] + share).min(1.0);
        }
    }

    /// `cells` wanted by what's on the map already: the larger of the two,
    /// not both (a net's own tracks, where they meet).
    pub fn cover(&mut self, cells: &[(usize, f32)]) {
        for &(at, share) in cells {
            self.wanted[at] = self.wanted[at].max(share);
        }
    }

    /// The cells anything is wanted of, for [`add`](Self::add).
    pub fn cells(&self) -> Vec<(usize, f32)> {
        let wanted = self.wanted.iter().copied().enumerate();
        wanted.filter(|(_, share)| *share > 0.0).collect()
    }

    /// How much of the cell at `p` is wanted on `layer`.
    pub fn at(&self, layer: usize, p: Pt) -> f32 {
        let i = self.place(p.x - self.origin.x, self.nx);
        let j = self.place(p.y - self.origin.y, self.ny);
        self.wanted[(layer * self.ny + j) * self.nx + i]
    }
}

/// What a [`DemandMap`] adds to a step on Maze's grid: a cell wholly wanted
/// costs `tuning.demand.strength` more. A via pays for the worst layer.
pub(crate) struct Wanted<'a> {
    map: &'a DemandMap,
    /// The map's column of each of the window's, and its row of each.
    columns: Vec<usize>,
    rows: Vec<usize>,
    strength: f64,
}

impl<'a> Wanted<'a> {
    pub(crate) fn new(map: &'a DemandMap, window: &Window) -> Self {
        let columns = (0..window.nx())
            .map(|i| map.place(window.at((i, 0)).x - map.origin.x, map.nx))
            .collect();
        let rows = (0..window.ny())
            .map(|j| map.place(window.at((0, j)).y - map.origin.y, map.ny))
            .collect();
        Self {
            map,
            columns,
            rows,
            strength: tuning::current().demand.strength,
        }
    }
}

impl Toll for Wanted<'_> {
    fn step(&self, k: usize, cell: usize) -> f64 {
        let n = self.columns.len();
        let at = (k * self.map.ny + self.rows[cell / n]) * self.map.nx + self.columns[cell % n];
        1.0 + self.strength * f64::from(self.map.wanted[at])
    }

    fn via(&self, cell: usize) -> f64 {
        (0..self.map.layers).fold(1.0, |worst, k| self.step(k, cell).max(worst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Vec<Pt> {
        vec![
            Pt::new(1.0, 2.0),
            Pt::new(11.0, 2.0),
            Pt::new(11.0, 7.0),
            Pt::new(1.0, 7.0),
        ]
    }

    #[test]
    fn a_map_holds_what_was_added_and_no_more_than_all_of_a_cell() {
        let mut map = DemandMap::empty(&board(), 2).unwrap();
        assert_eq!((map.nx, map.ny, map.layers()), (20, 10, 2));
        let across = map.line(1, Pt::new(1.0, 4.25), Pt::new(11.0, 4.25), 0.5);
        map.add(&across);
        assert_eq!(map.at(1, Pt::new(6.0, 4.25)), 1.0);
        assert_eq!(map.at(0, Pt::new(6.0, 4.25)), 0.0);
        assert_eq!(map.at(1, Pt::new(6.0, 5.25)), 0.0);
        map.add(&across);
        assert_eq!(map.at(1, Pt::new(6.0, 4.25)), 1.0);
        // Half a cell.
        map.add(&map.area(0, Pt::new(1.0, 2.0), Pt::new(1.25, 2.5)));
        assert_eq!(map.at(0, Pt::new(1.1, 2.1)), 0.5);
        // Off the board is its nearest cell, and no panic.
        assert_eq!(map.at(0, Pt::new(-9.0, -9.0)), 0.5);
        assert!(DemandMap::empty(&[Pt::ORIGIN], 1).is_none());
    }

    #[test]
    fn a_wanted_cell_costs_more_and_never_less_than_its_own() {
        let outline = board();
        let mut map = DemandMap::empty(&outline, 2).unwrap();
        map.add(&map.line(1, Pt::new(1.0, 4.25), Pt::new(11.0, 4.25), 0.5));
        let (a, b) = (Pt::new(2.0, 4.25), Pt::new(10.0, 4.25));
        let window = Window::round(a, b, &outline, None).unwrap();
        let toll = Wanted::new(&map, &window);
        let on = window.index(window.snap(Pt::new(6.0, 4.25)));
        let off = window.index(window.snap(Pt::new(6.0, 6.25)));
        let full = 1.0 + tuning::current().demand.strength;
        assert_eq!((toll.step(1, on), toll.step(0, on)), (full, 1.0));
        assert_eq!((toll.via(on), toll.via(off)), (full, 1.0));
    }
}
