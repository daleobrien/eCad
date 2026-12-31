//! A pour's thin necks taken out and its sharp corners rounded: what a disc
//! can cover without leaving the pour, as KiCad's least width does.
//!
//! A pour is first cut a radius further back from everything
//! ([`super::fill`]), which leaves nothing where it's narrower than the disc,
//! and [`grown_back`] then grows what's left by that radius. So it only ever
//! takes copper away, and never comes nearer to anything.

use std::f64::consts::PI;
use std::sync::Arc;

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;

use super::cutout::{bounds, kept, Cutter, Grid, Mark, What};
use super::outlines::{shape_contains, Contour};
use super::unite::united;
use crate::geometry::Pt;

/// The narrowest a pour is left, millimetres, but for necks the fab can make
/// that join its pieces ([`super::necks`]): KiCad's least width for one.
const NARROWEST: f64 = 0.25;

/// The least width asked for, millimetres, whatever a board's own limits say:
/// a radius to work with.
const LEAST: f64 = 0.02;

/// The sine of the least turn that's a corner, not a round edge's.
const SHARP: f64 = 0.3;

/// How much of half the least width is taken off: a little less than all of
/// it, so a spoke just that wide stays.
const NEARLY: f64 = 0.98;

/// The most a rounded corner turns at each of its points, radians, and that
/// of one large enough to see.
const TURN: f64 = PI / 8.0;
const FINE_TURN: f64 = PI / 20.0;

/// The radius from which a corner is rounded finely, millimetres.
const FINE: f64 = 0.2;

/// How far copper keeps from the middle of a neck that's taken out,
/// millimetres: what's left either side of it is twice this apart, not a hair.
pub(super) const PULL: f64 = 0.1;

/// How far under its least width a neck may be and stay, millimetres: well
/// within what etching does to it, so no reason to cut a connection.
const UNDER: f64 = 0.01;

/// The radii a pour is filled with, half its least width: the one its corners
/// are rounded to, and that of the thinnest neck it may have, `neck` wide.
/// Spokes are `spoke` wide.
pub(super) fn radii(neck: f64, spoke: f64) -> (f64, f64) {
    let radius = |width: f64| width.min(spoke).max(LEAST) / 2.0 * NEARLY;
    (radius(NARROWEST.max(neck)), radius(neck))
}

/// The box `bounds` with `by` more on every side: a grid must have room for
/// what's grown.
pub(super) fn wider([x0, y0, x1, y1]: [f64; 4], by: f64) -> [f64; 4] {
    [x0 - by, y0 - by, x1 + by, y1 + by]
}

/// `shapes` (outlines anticlockwise, each followed by its holes, clockwise)
/// grown by `by`. Each contour's growing is kept, so a pour filled again
/// costs what changed.
pub(super) fn grown_back(grid: Grid, shapes: Vec<Vec<Contour>>, by: f64) -> Vec<Vec<Contour>> {
    let cutter = Cutter::new(grid.clone(), &[]);
    let grown: Vec<Vec<Contour>> = shapes
        .iter()
        .map(|shape| {
            let contours = shape.iter().enumerate();
            contours
                .flat_map(|(i, c)| grown_contour(&cutter, c, i > 0, by).as_ref().clone())
                .collect()
        })
        .collect();
    // Two pieces a neck a little too thin was between may meet again.
    united(grid, grown)
}

/// Where `shapes`, cut back to be grown by `by`, would nearly meet across a
/// neck that was too thin: the middle of each. Grown, the two ends would
/// overlap and leave a thinner neck than was taken out. What's cut from a pour
/// is round and wider than this, so it's only ever two corners that come so
/// near across nothing.
pub(super) fn pinches(shapes: &[Vec<Contour>], by: f64) -> Vec<Pt> {
    let least = 2.0 * (by + 0.8 * PULL);
    // As near as this, the neck is only [`UNDER`] thinner than it should be.
    let neck = (by - UNDER / 2.0).max(0.0);
    let close = 2.0 * (by * by - neck * neck).sqrt();
    let mut points: Vec<Pt> = Vec::new();
    for contour in shapes.iter().flatten() {
        for (p, u, v) in corners(contour) {
            if cross(u, v) > SHARP || dot(u, v) < 0.0 {
                points.push(Pt::new(p[0], p[1]));
            }
        }
    }
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let boxes: Vec<Vec<[f64; 4]>> = shapes
        .iter()
        .map(|shape| shape.iter().map(bounds).collect())
        .collect();
    let in_copper = |p: Pt| {
        let within = |(c, b): (&Contour, &[f64; 4])| {
            let near = p.x >= b[0] && p.x <= b[2] && p.y >= b[1] && p.y <= b[3];
            near && shape_contains(std::slice::from_ref(c), p)
        };
        let round = |(shape, boxes): (&Vec<Contour>, &Vec<[f64; 4]>)| {
            shape.iter().zip(boxes).filter(|c| within(*c)).count() == 1
        };
        shapes.iter().zip(&boxes).any(round)
    };
    let mut out: Vec<Pt> = Vec::new();
    for (i, &a) in points.iter().enumerate() {
        for &b in points[i + 1..].iter().take_while(|b| b.x - a.x < least) {
            let apart = a.distance(b);
            // All the way across is nothing, not only the middle.
            // Nor is it when that's along the end of an arm: copper to one side.
            let (way, middle) = (b - a, (a + b) * 0.5);
            let side = Pt::new(-way.y, way.x) * 0.1;
            let across = [
                a + way * 0.1,
                middle,
                a + way * 0.9,
                middle + side,
                middle - side,
            ];
            if apart < least && apart > close && !across.into_iter().any(in_copper) {
                out.push((a + b) * 0.5);
            }
        }
    }
    out
}

/// A contour with copper on its left moved `by` to its right: an outline
/// grown (with a hole for each bay that closes), or a hole made smaller, in
/// as many as it comes apart into.
pub(super) fn grown_contour(
    cutter: &Cutter,
    contour: &Contour,
    hole: bool,
    by: f64,
) -> Arc<Vec<Contour>> {
    let key = cutter
        .mark(What::Grown)
        .and(u64::from(hole))
        .and(by.to_bits())
        .with(Mark::of(std::iter::once(contour)));
    kept(key, || {
        if hole {
            if let Some(smaller) = convex_hole(contour, by) {
                return vec![smaller];
            }
        }
        let mut moved = moved(contour, by);
        if hole {
            moved.reverse();
        }
        // Where it doubles back over itself it goes round the other way.
        let mut out = cutter.overlay_by(
            [&moved].into_iter(),
            std::iter::empty(),
            OverlayRule::Subject,
            FillRule::Positive,
        );
        if hole {
            out.iter_mut().for_each(|c| c.reverse());
        }
        out
    })
}

/// The corners of `contour`, each with the way in and the way out as unit
/// vectors.
fn corners(contour: &Contour) -> Vec<([f64; 2], [f64; 2], [f64; 2])> {
    let mut points = contour.clone();
    points.dedup();
    while points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    let n = points.len();
    let way = |i: usize| {
        let (a, b) = (points[i % n], points[(i + 1) % n]);
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let long = x.hypot(y);
        [x / long, y / long]
    };
    (0..n)
        .map(|i| (points[i], way(i + n - 1), way(i)))
        .collect()
}

fn cross(u: [f64; 2], v: [f64; 2]) -> f64 {
    u[0] * v[1] - u[1] * v[0]
}

fn dot(u: [f64; 2], v: [f64; 2]) -> f64 {
    u[0] * v[0] + u[1] * v[1]
}

/// A hole that turns one way all round, as one round a pad or a via, made
/// smaller by moving its corners; `None` for any other, and where a side
/// would be lost.
fn convex_hole(hole: &Contour, by: f64) -> Option<Contour> {
    let corners = corners(hole);
    let mut turned = 0.0;
    let mut out: Contour = Vec::with_capacity(corners.len());
    for (p, u, v) in &corners {
        let (turn, along) = (cross(*u, *v), dot(*u, *v));
        if turn > 1e-9 || along < 0.0 && turn > -1e-9 {
            return None;
        }
        turned += turn.atan2(along);
        // To the right of both sides.
        let k = by / (1.0 + along);
        out.push([p[0] + (u[1] + v[1]) * k, p[1] - (u[0] + v[0]) * k]);
    }
    let n = out.len();
    let kept = (0..n).all(|i| {
        let (a, b) = (out[i], out[(i + 1) % n]);
        dot([b[0] - a[0], b[1] - a[1]], corners[i].2) > 0.0
    });
    (n > 2 && kept && (turned + 2.0 * PI).abs() < 1e-3).then_some(out)
}

/// `contour` moved `by` to its right, round its corners where it turns left.
/// Where it turns right it doubles back through the corner, which leaves the
/// part that's too near wound the other way.
fn moved(contour: &Contour, by: f64) -> Contour {
    let mut out = Contour::new();
    for (p, u, v) in corners(contour) {
        let turn = cross(u, v).atan2(dot(u, v));
        let at = |angle: f64| {
            let (sin, cos) = angle.sin_cos();
            // The way in, turned, and then its right.
            let way = [u[0] * cos - u[1] * sin, u[0] * sin + u[1] * cos];
            [p[0] + way[1] * by, p[1] - way[0] * by]
        };
        out.push(at(0.0));
        if turn > 0.0 {
            let most = if by < FINE { TURN } else { FINE_TURN };
            let steps = (turn / most).ceil() as usize;
            out.extend((1..steps).map(|i| at(turn * i as f64 / steps as f64)));
        } else if turn < 0.0 {
            out.push(p);
        }
        out.push(at(turn));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::cutout::steady_grid;
    use super::super::outlines::shape_area;
    use super::*;

    fn grown(shapes: Vec<Vec<Contour>>, by: f64) -> Vec<Vec<Contour>> {
        let boxes = shapes.iter().flatten().map(bounds);
        let grid = steady_grid(boxes.map(|b| wider(b, by)));
        grown_back(grid, shapes, by)
    }

    fn square(x: f64, y: f64, side: f64) -> Contour {
        vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
    }

    fn hole(mut c: Contour) -> Contour {
        c.reverse();
        c
    }

    #[test]
    fn an_outline_grows_round_its_corners() {
        let out = grown(vec![vec![square(0.0, 0.0, 4.0)]], 1.0);
        assert_eq!((out.len(), out[0].len()), (1, 1));
        // Four sides, and a circle less what its few points cut off it.
        let area = shape_area(&out[0]);
        assert!(area > 16.0 + 16.0 + 3.0 && area < 32.0 + PI, "{area}");
        assert!(!shape_contains(&out[0], Pt::new(-0.8, -0.8)));
    }

    #[test]
    fn holes_get_smaller_or_go() {
        let holes = vec![
            square(0.0, 0.0, 20.0),
            hole(square(2.0, 2.0, 4.0)),
            hole(square(10.0, 10.0, 1.5)),
        ];
        let out = grown(vec![holes], 1.0);
        assert_eq!(out[0].len(), 2);
        let area = shape_area(&out[0][1..]);
        assert!((area - 4.0).abs() < 1e-9, "{area}");
    }

    #[test]
    fn a_hole_with_a_waist_comes_apart() {
        // Two squares joined by a channel 1 mm wide.
        let dumbbell = vec![
            [2.0, 2.0],
            [6.0, 2.0],
            [6.0, 3.5],
            [10.0, 3.5],
            [10.0, 2.0],
            [14.0, 2.0],
            [14.0, 6.0],
            [10.0, 6.0],
            [10.0, 4.5],
            [6.0, 4.5],
            [6.0, 6.0],
            [2.0, 6.0],
        ];
        let out = grown(vec![vec![square(0.0, 0.0, 20.0), hole(dumbbell)]], 1.0);
        assert_eq!((out.len(), out[0].len()), (1, 3));
        assert!(shape_contains(&out[0], Pt::new(8.0, 4.0)));
        assert!(!shape_contains(&out[0], Pt::new(4.0, 4.0)));
    }

    #[test]
    fn pieces_that_meet_again_are_one() {
        let apart = |gap: f64| {
            let second = square(4.0 + gap, 0.0, 4.0);
            grown(vec![vec![square(0.0, 0.0, 4.0)], vec![second]], 1.0).len()
        };
        assert_eq!((apart(1.5), apart(2.5)), (1, 2));
    }

    #[test]
    fn a_neck_is_cut_where_its_far_too_thin_only() {
        // Two points of copper facing each other, `apart`.
        let facing = |apart: f64| {
            let left = vec![[-1.0, 0.5], [-1.0, -0.5], [0.0, 0.0]];
            let right = vec![[apart, 0.0], [apart + 1.0, -0.5], [apart + 1.0, 0.5]];
            pinches(&[vec![left], vec![right]], 0.05).len()
        };
        // 0.098 wide once grown, for 0.1; then 0.08; then not joined at all.
        assert_eq!((facing(0.02), facing(0.06), facing(0.5)), (0, 1, 0));
        // The end of an arm is copper all along one side.
        let arm = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 0.1], [0.0, 0.1]];
        assert_eq!(pinches(&[vec![arm]], 0.05), Vec::new());
    }
}
