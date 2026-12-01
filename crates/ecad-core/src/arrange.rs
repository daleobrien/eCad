//! Laying several parts (or footprints) out in a row, a column or a grid:
//! Arrange in the details of a multiple selection. Each keeps its own size
//! (its bounds, labels and all) and they go a [`Spacing`] apart — a gap edge
//! to edge, or a pitch from one start to the next, like key switches 19.05 mm
//! apart — in the order asked for, starting from the top-left corner of
//! where they are now. On the schematic each moves by a whole number of grid
//! steps, so its pins stay on the grid.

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

/// How far apart neighbours go.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Spacing {
    /// This much between them, edge to edge.
    Gap(f64),
    /// This much from one's start to the next's, whatever their sizes.
    Pitch(f64),
}

/// How far each box in `boxes` (millimetres, y up, already in the order
/// wanted) moves to lay them out as `layout`, `spacing` apart, from the
/// top-left of them all. Each move is a whole number of `grid` steps (any
/// distance when `grid` is 0).
pub fn arrange(boxes: &[Rect], layout: Layout, spacing: Spacing, grid: f64) -> Vec<Pt> {
    let Some(all) = boxes.iter().copied().reduce(|a, b| a.union(b)) else {
        return Vec::new();
    };
    let across = layout.across(boxes.len());
    let rows = boxes.len().div_ceil(across);
    let mut widths = vec![0.0_f64; across];
    let mut heights = vec![0.0_f64; rows];
    for (i, b) in boxes.iter().enumerate() {
        let (row, column) = (i / across, i % across);
        widths[column] = widths[column].max(b.w);
        heights[row] = heights[row].max(b.h);
    }
    // A pitch is a cell of that size each, with nothing between.
    let gap = match spacing {
        Spacing::Gap(gap) => gap,
        Spacing::Pitch(pitch) => {
            widths.fill(pitch);
            heights.fill(pitch);
            0.0
        }
    };
    let lefts: Vec<f64> = starts(all.x, &widths, gap);
    let tops: Vec<f64> = starts(0.0, &heights, gap)
        .into_iter()
        .map(|down| all.max_y() - down)
        .collect();
    boxes
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let (row, column) = (i / across, i % across);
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
        let moves = arrange(&boxes, Layout::Row, Spacing::Gap(5.0), 0.0);
        // From the top-left of them all: x 0, top 45.
        assert_eq!(
            placed(&boxes, &moves),
            vec![(0.0, 45.0), (15.0, 45.0), (30.0, 45.0)]
        );
    }

    #[test]
    fn a_column_stacks_downwards() {
        let boxes = [rect(0.0, 0.0, 10.0, 5.0), rect(5.0, 0.0, 10.0, 8.0)];
        let moves = arrange(&boxes, Layout::Column, Spacing::Gap(2.0), 0.0);
        assert_eq!(placed(&boxes, &moves), vec![(0.0, 8.0), (0.0, 1.0)]);
    }

    #[test]
    fn a_grid_lines_up_its_columns_and_rows() {
        let boxes = [
            rect(0.0, 0.0, 10.0, 4.0),
            rect(0.0, 0.0, 6.0, 4.0),
            rect(0.0, 0.0, 8.0, 6.0),
        ];
        let moves = arrange(&boxes, Layout::Grid(2), Spacing::Gap(1.0), 0.0);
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
        let moves = arrange(&boxes, Layout::Grid(2), Spacing::Pitch(19.05), 0.0);
        let at = placed(&boxes, &moves);
        assert!((at[1].0 - at[0].0 - 19.05).abs() < 1e-9);
        assert!((at[0].1 - at[2].1 - 19.05).abs() < 1e-9);
        assert_eq!(at[0].0, at[2].0);
    }

    #[test]
    fn moves_are_whole_grid_steps() {
        let boxes = [rect(0.3, 0.0, 10.0, 5.0), rect(0.0, 0.0, 10.0, 5.0)];
        for d in arrange(&boxes, Layout::Row, Spacing::Gap(1.0), 2.54) {
            assert!(((d.x / 2.54) - (d.x / 2.54).round()).abs() < 1e-9);
            assert!(((d.y / 2.54) - (d.y / 2.54).round()).abs() < 1e-9);
        }
        assert!(arrange(&[], Layout::Row, Spacing::Gap(1.0), 2.54).is_empty());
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
