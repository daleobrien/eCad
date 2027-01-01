//! Laying several parts (or footprints) out in a row, a column or a grid:
//! Arrange in the details of a multiple selection. Each keeps its own size
//! (its bounds, labels and all) and they go a [`Spacing`] apart, across and
//! down — a gap edge to edge, or a pitch from one start to the next, like key
//! switches 19.05 mm apart — filling rows or columns first, in the order
//! asked for, starting from the top-left corner of where they are now. On
//! the schematic each moves by a whole number of grid steps, so its pins
//! stay on the grid.

use std::cmp::Ordering;

use crate::geometry::{Pt, Rect};

/// How the parts are laid out.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Side by side, left to right.
    Row,
    /// One under another, top to bottom.
    Column,
    /// Rows of this many, left to right then top to bottom.
    Grid(usize),
}

impl Layout {
    /// How many parts go across.
    fn across(self, count: usize) -> usize {
        match self {
            Layout::Row => count.max(1),
            Layout::Column => 1,
            Layout::Grid(columns) => columns.max(1),
        }
    }
}

/// The order cells fill in.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Fill {
    /// Along each row, then down to the next.
    Across,
    /// Down each column, then across to the next.
    Down,
}

/// How far apart neighbours go, across (`h`) and down (`v`).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Spacing {
    /// This much between them, edge to edge.
    Gap { h: f64, v: f64 },
    /// This much from one's start to the next's, whatever their sizes.
    Pitch { h: f64, v: f64 },
}

/// The row and column of the `i`th of `count` boxes, `across` to a row.
fn cell(i: usize, count: usize, across: usize, fill: Fill) -> (usize, usize) {
    match fill {
        Fill::Across => (i / across, i % across),
        Fill::Down => {
            let rows = count.div_ceil(across).max(1);
            (i % rows, i / rows)
        }
    }
}

/// How far each box in `boxes` (millimetres, y up, already in the order
/// wanted) moves to lay them out as `layout`, filling cells as `fill` says,
/// `spacing` apart, from the top-left of them all. Each move is a whole
/// number of `grid` steps (any distance when `grid` is 0).
pub fn arrange(boxes: &[Rect], layout: Layout, fill: Fill, spacing: Spacing, grid: f64) -> Vec<Pt> {
    let Some(all) = boxes.iter().copied().reduce(|a, b| a.union(b)) else {
        return Vec::new();
    };
    let count = boxes.len();
    let across = layout.across(count);
    let cells: Vec<(usize, usize)> = (0..count).map(|i| cell(i, count, across, fill)).collect();
    let rows = cells.iter().map(|(row, _)| row + 1).max().unwrap_or(1);
    let columns = cells
        .iter()
        .map(|(_, column)| column + 1)
        .max()
        .unwrap_or(1);
    let mut widths = vec![0.0_f64; columns];
    let mut heights = vec![0.0_f64; rows];
    for (b, &(row, column)) in boxes.iter().zip(&cells) {
        widths[column] = widths[column].max(b.w);
        heights[row] = heights[row].max(b.h);
    }
    // A pitch is a cell of that size each, with nothing between.
    let (h, v) = match spacing {
        Spacing::Gap { h, v } => (h, v),
        Spacing::Pitch { h, v } => {
            widths.fill(h);
            heights.fill(v);
            (0.0, 0.0)
        }
    };
    let lefts: Vec<f64> = starts(all.x, &widths, h);
    let tops: Vec<f64> = starts(0.0, &heights, v)
        .into_iter()
        .map(|down| all.max_y() - down)
        .collect();
    boxes
        .iter()
        .zip(&cells)
        .map(|(b, &(row, column))| {
            Pt::new(lefts[column] - b.x, tops[row] - b.max_y()).snapped(grid)
        })
        .collect()
}

/// Where each of a run of `sizes` starts, from `from`, `gap` apart.
fn starts(from: f64, sizes: &[f64], gap: f64) -> Vec<f64> {
    let mut at = from;
    sizes
        .iter()
        .map(|size| {
            let start = at;
            at += size + gap;
            start
        })
        .collect()
}

/// Compare two references' prefixes and numbers: by prefix, then by number,
/// numbered before unnumbered, so R2 comes before R10.
pub fn reference_cmp(a: (&str, Option<i32>), b: (&str, Option<i32>)) -> Ordering {
    let number = |n: Option<i32>| n.map_or((1, 0), |n| (0, n));
    a.0.cmp(b.0).then(number(a.1).cmp(&number(b.1)))
}

/// Compare two boxes by where they are: top to bottom (rows within half a
/// `pitch`), then left to right.
pub fn place_cmp(a: &Rect, b: &Rect, pitch: f64) -> Ordering {
    let row = |r: &Rect| (-r.max_y() / pitch.max(1e-9) * 2.0).round() as i64;
    row(a).cmp(&row(b)).then(a.x.total_cmp(&b.x))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x, y, w, h)
    }

    /// The same gap across and down.
    fn gap(g: f64) -> Spacing {
        Spacing::Gap { h: g, v: g }
    }

    const PITCH: Spacing = Spacing::Pitch { h: 19.05, v: 19.05 };

    fn placed(boxes: &[Rect], moves: &[Pt]) -> Vec<(f64, f64)> {
        boxes
            .iter()
            .zip(moves)
            .map(|(b, d)| (b.x + d.x, b.max_y() + d.y))
            .collect()
    }

    #[test]
    fn a_row_goes_left_to_right_edge_to_edge() {
        let boxes = [
            rect(50.0, 0.0, 10.0, 5.0),
            rect(0.0, 20.0, 10.0, 10.0),
            rect(30.0, 40.0, 20.0, 5.0),
        ];
        let moves = arrange(&boxes, Layout::Row, Fill::Across, gap(5.0), 0.0);
        // From the top-left of them all: x 0, top 45.
        assert_eq!(
            placed(&boxes, &moves),
            vec![(0.0, 45.0), (15.0, 45.0), (30.0, 45.0)]
        );
    }

    #[test]
    fn a_column_stacks_downwards() {
        let boxes = [rect(0.0, 0.0, 10.0, 5.0), rect(5.0, 0.0, 10.0, 8.0)];
        let moves = arrange(&boxes, Layout::Column, Fill::Across, gap(2.0), 0.0);
        assert_eq!(placed(&boxes, &moves), vec![(0.0, 8.0), (0.0, 1.0)]);
    }

    #[test]
    fn a_grid_lines_up_its_columns_and_rows() {
        let boxes = [
            rect(0.0, 0.0, 10.0, 4.0),
            rect(0.0, 0.0, 6.0, 4.0),
            rect(0.0, 0.0, 8.0, 6.0),
        ];
        let moves = arrange(&boxes, Layout::Grid(2), Fill::Across, gap(1.0), 0.0);
        // Column widths 10 and 6, row heights 4 and 6.
        assert_eq!(
            placed(&boxes, &moves),
            vec![(0.0, 6.0), (11.0, 6.0), (0.0, 1.0)]
        );
    }

    #[test]
    fn a_pitch_spaces_starts_evenly_whatever_the_sizes() {
        let boxes = [
            rect(0.0, 0.0, 18.0, 17.0),
            rect(40.0, 3.0, 15.0, 15.0),
            rect(9.0, 30.0, 18.0, 17.0),
        ];
        let moves = arrange(&boxes, Layout::Grid(2), Fill::Across, PITCH, 0.0);
        let at = placed(&boxes, &moves);
        assert!((at[1].0 - at[0].0 - 19.05).abs() < 1e-9);
        assert!((at[0].1 - at[2].1 - 19.05).abs() < 1e-9);
        assert_eq!(at[0].0, at[2].0);
    }

    #[test]
    fn gaps_across_and_down_differ() {
        let boxes = [rect(0.0, 0.0, 10.0, 4.0); 3];
        let spacing = Spacing::Gap { h: 1.0, v: 3.0 };
        let moves = arrange(&boxes, Layout::Grid(2), Fill::Across, spacing, 0.0);
        assert_eq!(
            placed(&boxes, &moves),
            vec![(0.0, 4.0), (11.0, 4.0), (0.0, -3.0)]
        );
    }

    #[test]
    fn filling_down_goes_down_each_column_first() {
        let boxes = [rect(0.0, 0.0, 10.0, 4.0); 5];
        let moves = arrange(&boxes, Layout::Grid(2), Fill::Down, gap(0.0), 0.0);
        // Two across, so three rows: 1 2 3 down the first column, 4 5 the next.
        assert_eq!(
            placed(&boxes, &moves),
            vec![
                (0.0, 4.0),
                (0.0, 0.0),
                (0.0, -4.0),
                (10.0, 4.0),
                (10.0, 0.0),
            ]
        );
    }

    #[test]
    fn moves_are_whole_grid_steps() {
        let boxes = [rect(0.3, 0.0, 10.0, 5.0), rect(0.0, 0.0, 10.0, 5.0)];
        for d in arrange(&boxes, Layout::Row, Fill::Across, gap(1.0), 2.54) {
            assert!(((d.x / 2.54) - (d.x / 2.54).round()).abs() < 1e-9);
            assert!(((d.y / 2.54) - (d.y / 2.54).round()).abs() < 1e-9);
        }
        assert!(arrange(&[], Layout::Row, Fill::Across, gap(1.0), 2.54).is_empty());
    }

    #[test]
    fn references_sort_by_prefix_then_number() {
        let mut refs = vec![("R", Some(10)), ("C", Some(2)), ("R", None), ("R", Some(2))];
        refs.sort_by(|a, b| reference_cmp(*a, *b));
        let sorted = vec![("C", Some(2)), ("R", Some(2)), ("R", Some(10)), ("R", None)];
        assert_eq!(refs, sorted);
    }

    #[test]
    fn places_sort_top_to_bottom_then_left_to_right() {
        let low = rect(0.0, 0.0, 5.0, 5.0);
        let high_right = rect(20.0, 10.0, 5.0, 5.0);
        let high_left = rect(0.0, 10.2, 5.0, 5.0);
        assert_eq!(place_cmp(&high_left, &high_right, 2.54), Ordering::Less);
        assert_eq!(place_cmp(&high_right, &low, 2.54), Ordering::Less);
    }
}
