//! How crowded each part of the board is: a grid over the connections,
//! counting how many of them pass through each square. Squares many
//! connections share are where routing will be tight.

use std::collections::HashSet;

use super::Connection;
use crate::geometry::{Pt, Rect};

/// Most squares across the longer side of the grid.
const MOST_ACROSS: f64 = 40.0;
/// Smallest square, board millimetres.
const SMALLEST_CELL: f64 = 1.0;

/// Connections through each square of a grid over the board.
#[derive(Clone, Debug, Default)]
pub struct Congestion {
    /// The grid's top-left corner, board millimetres.
    pub origin: Pt,
    /// Each square's side, board millimetres.
    pub cell: f64,
    pub columns: usize,
    pub rows: usize,
    /// Row by row.
    pub counts: Vec<u32>,
}

impl Congestion {
    /// The grid over `list`'s connections.
    pub fn new(list: &[Connection]) -> Self {
        let Some(bounds) = bounds(list) else {
            return Self::default();
        };
        let cell = (bounds.w.max(bounds.h) / MOST_ACROSS).max(SMALLEST_CELL);
        let columns = (bounds.w / cell).floor() as usize + 1;
        let rows = (bounds.h / cell).floor() as usize + 1;
        let mut grid = Self {
            origin: Pt::new(bounds.x, bounds.y),
            cell,
            columns,
            rows,
            counts: vec![0; columns * rows],
        };
        for c in list {
            for square in grid.squares_on(c.from.at, c.to.at) {
                grid.counts[square] += 1;
            }
        }
        grid
    }

    /// The most connections through one square.
    pub fn most(&self) -> u32 {
        self.counts.iter().copied().max().unwrap_or(0)
    }

    /// Each square some connection passes through, with its count.
    pub fn squares(&self) -> impl Iterator<Item = (Rect, u32)> + '_ {
        self.counts
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(i, n)| {
                let (column, row) = (i % self.columns, i / self.columns);
                let r = Rect {
                    x: self.origin.x + column as f64 * self.cell,
                    y: self.origin.y + row as f64 * self.cell,
                    w: self.cell,
                    h: self.cell,
                };
                (r, *n)
            })
    }

    /// The squares the segment `a`–`b` passes through, each once.
    fn squares_on(&self, a: Pt, b: Pt) -> HashSet<usize> {
        let steps = ((a.distance(b) / (self.cell / 4.0)).ceil() as usize).max(1);
        (0..=steps)
            .filter_map(|i| {
                let p = a + (b - a) * (i as f64 / steps as f64);
                self.square_at(p)
            })
            .collect()
    }

    fn square_at(&self, p: Pt) -> Option<usize> {
        let column = ((p.x - self.origin.x) / self.cell).floor();
        let row = ((p.y - self.origin.y) / self.cell).floor();
        if column < 0.0 || row < 0.0 {
            return None;
        }
        let (column, row) = (column as usize, row as usize);
        (column < self.columns && row < self.rows).then_some(row * self.columns + column)
    }
}

fn bounds(list: &[Connection]) -> Option<Rect> {
    let mut points = list.iter().flat_map(|c| [c.from.at, c.to.at]);
    let first = points.next()?;
    let r = points.fold(Rect::from_corners(first, first), |r, p| {
        r.union(Rect::from_corners(p, p))
    });
    Some(r)
}
