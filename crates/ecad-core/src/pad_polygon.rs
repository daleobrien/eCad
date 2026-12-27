//! Polygons for pads' copper: shapes added up into plain outlines (a hole
//! cut open to the outside, so one closed line says it all), an outline
//! grown or shrunk, and a good middle for one.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;

use crate::geometry::{polygon_contains, Geometry, Pt, Rect};
use crate::pour::outlines::{edge_strips, polygon, Contour};

/// Pieces of copper, each an outline then its holes.
type Shapes = Vec<Vec<Contour>>;

fn points(contour: Contour) -> Vec<Pt> {
    contour.into_iter().map(|[x, y]| Pt::new(x, y)).collect()
}

/// The closed `outlines` added up: an outline for each piece they make,
/// any hole in it joined to its outside by a cut of no width.
pub(crate) fn union(outlines: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let subject: Vec<Contour> = outlines.iter().map(|o| polygon(o)).collect();
    let none: Vec<Contour> = Vec::new();
    let shapes: Shapes = subject.overlay(&none, OverlayRule::Union, FillRule::NonZero);
    shapes.into_iter().filter_map(cut_open).collect()
}

/// The band `width` wide along the closed `line`, as one outline.
pub(crate) fn band(line: &[Pt], width: f64) -> Vec<Vec<Pt>> {
    let strips = edge_strips(line, width / 2.0);
    let none: Vec<Contour> = Vec::new();
    let shapes: Shapes = strips.overlay(&none, OverlayRule::Union, FillRule::NonZero);
    shapes.into_iter().filter_map(cut_open).collect()
}

/// A shape (an outline then its holes) as one closed line, going in to
/// each hole and back out along the same cut. `None` for no shape.
fn cut_open(shape: Vec<Contour>) -> Option<Vec<Pt>> {
    let mut contours = shape.into_iter().map(points);
    let mut outline = contours.next()?;
    let mut holes: Vec<Vec<Pt>> = contours.collect();
    while !holes.is_empty() {
        // The hole nearest what's joined so far, so no cut crosses another.
        let (_, h, i, j) = holes
            .iter()
            .enumerate()
            .flat_map(|(h, hole)| hole.iter().enumerate().map(move |(j, q)| (h, j, *q)))
            .flat_map(|(h, j, q)| {
                let from = outline.iter().enumerate();
                from.map(move |(i, p)| (p.distance(q), h, i, j))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let hole = holes.swap_remove(h);
        let round = hole[j..].iter().chain(&hole[..=j]).copied();
        let back = outline[i];
        let rest = outline.split_off(i + 1);
        outline.extend(round);
        outline.push(back);
        outline.extend(rest);
    }
    Some(outline)
}

/// `outline` grown by `by` on every side, its corners rounded, or shrunk
/// when that's negative: the shapes that makes, each an outline then its
/// holes.
pub(crate) fn grown(outline: &[Pt], by: f64) -> Vec<Vec<Vec<Pt>>> {
    if by == 0.0 {
        return vec![vec![outline.to_vec()]];
    }
    let subject: Vec<Contour> = vec![polygon(outline)];
    let rule = if by > 0.0 {
        OverlayRule::Union
    } else {
        OverlayRule::Difference
    };
    let shapes: Shapes = subject.overlay(&edge_strips(outline, by.abs()), rule, FillRule::NonZero);
    shapes
        .into_iter()
        .map(|shape| shape.into_iter().map(points).collect())
        .collect()
}

/// How far the closed `outline` is from `p`.
pub(crate) fn edge_distance(outline: &[Pt], p: Pt) -> f64 {
    let n = outline.len();
    (0..n)
        .map(|i| Geometry::distance_to_segment(p, outline[i], outline[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// The box round `outline`.
pub(crate) fn bounds(outline: &[Pt]) -> Rect {
    let at = |p: &Pt| Rect::new(p.x, p.y, 0.0, 0.0);
    outline
        .iter()
        .map(at)
        .reduce(|a, b| a.union(b))
        .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0))
}

/// A point well inside `outline`: of a grid over it, the one farthest from
/// its edges.
pub(crate) fn middle(outline: &[Pt]) -> Pt {
    const ACROSS: usize = 25;
    let b = bounds(outline);
    let step = |k: usize| (k as f64 + 0.5) / ACROSS as f64;
    let mut best = (f64::NEG_INFINITY, b.center());
    for i in 0..ACROSS {
        for j in 0..ACROSS {
            let p = Pt::new(b.x + b.w * step(i), b.y + b.h * step(j));
            let deep = edge_distance(outline, p);
            if deep > best.0 + 1e-9 && polygon_contains(outline, p) {
                best = (deep, p);
            }
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: f64, half: f64) -> Vec<Pt> {
        let p = |x: f64, y: f64| Pt::new(at + x * half, y * half);
        vec![p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)]
    }

    #[test]
    fn overlapping_outlines_make_one_and_others_stay_apart() {
        let made = union(&[square(0.0, 1.0), square(1.0, 1.0), square(9.0, 1.0)]);
        assert_eq!(made.len(), 2);
        let first = made.iter().find(|m| polygon_contains(m, Pt::ORIGIN));
        assert_eq!(bounds(first.unwrap()).w, 3.0);
    }

    #[test]
    fn a_band_is_one_outline_with_its_hole_left_out() {
        let made = band(&square(0.0, 2.0), 0.4);
        assert_eq!(made.len(), 1);
        assert!(polygon_contains(&made[0], Pt::new(2.1, 0.3)));
        assert!(polygon_contains(&made[0], Pt::new(-1.9, 0.3)));
        assert!(!polygon_contains(&made[0], Pt::new(0.01, 0.02)));
        assert!(!polygon_contains(&made[0], Pt::new(2.3, 0.3)));
    }

    #[test]
    fn an_outline_grows_and_shrinks() {
        let wide = |by: f64| bounds(&grown(&square(0.0, 1.0), by)[0][0]).w;
        assert!((wide(0.1) - 2.2).abs() < 0.002);
        assert!((wide(-0.1) - 1.8).abs() < 0.002);
        assert!(grown(&square(0.0, 1.0), -1.5).is_empty());
    }

    #[test]
    fn the_middle_is_inside_a_bent_shape() {
        // An L, whose box's middle is outside it.
        let l = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 0.5),
            (0.5, 0.5),
            (0.5, 4.0),
            (0.0, 4.0),
        ];
        let l: Vec<Pt> = l.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        assert!(!polygon_contains(&l, bounds(&l).center()));
        assert!(polygon_contains(&l, middle(&l)));
    }
}
