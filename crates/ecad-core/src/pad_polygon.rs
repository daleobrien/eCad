//! Polygons for pads' copper: shapes added up into plain outlines (a hole
//! cut open to the outside, so one closed line says it all) or taken away, an outline
//! grown or shrunk (kept, for [`room_round`]), and a good middle for one.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;

use crate::geometry::{polygon_contains, Geometry, Pt, Rect};
use crate::pour::cutout::Cut;
use crate::pour::outlines::{edge_strips, polygon, Contour};
use crate::threads;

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

/// What's left of `outlines` (added up) with `cuts` taken out, a closed
/// line for each piece (see [`cut_open`]).
pub(crate) fn less(outlines: &[Vec<Pt>], cuts: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let contours = |of: &[Vec<Pt>]| of.iter().map(|o| polygon(o)).collect::<Vec<Contour>>();
    let shapes: Shapes =
        contours(outlines).overlay(&contours(cuts), OverlayRule::Difference, FillRule::NonZero);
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

/// `contours`, a few neighbours at a time added into one, until few are
/// left. Along a curve each strip lies over dozens more, and adding them all
/// up at once works out every crossing of every two.
fn added_up(mut contours: Vec<Contour>) -> Vec<Contour> {
    const AT_ONCE: usize = 8;
    let none: Vec<Contour> = Vec::new();
    while contours.len() > AT_ONCE {
        let before = contours.len();
        contours = contours
            .chunks(AT_ONCE)
            .flat_map(|few| -> Shapes {
                few.to_vec()
                    .overlay(&none, OverlayRule::Union, FillRule::NonZero)
            })
            .flatten()
            .collect();
        // Strips that don't touch stay as many.
        if contours.len() * 2 > before {
            break;
        }
    }
    contours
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
    let strips = added_up(edge_strips(outline, by.abs()));
    let shapes: Shapes = subject.overlay(&strips, rule, FillRule::NonZero);
    shapes
        .into_iter()
        .map(|shape| shape.into_iter().map(points).collect())
        .collect()
}

/// The room [`room_round`] has worked out, by the outline's points and how
/// far it's grown, to the bit.
type Rooms = HashMap<Vec<u64>, Arc<Vec<Arc<Cut>>>>;
static ROOMS: LazyLock<Mutex<Rooms>> = LazyLock::new(Mutex::default);
/// How many of those are kept: past it they're all let go, so dragging a
/// part about doesn't fill the memory.
const ROOMS_KEPT: usize = 8192;

/// `outline` grown by `by`, to be cut out of something with others by
/// non-zero winding: outlines anticlockwise, holes clockwise. A curved pad
/// has hundreds of edges, and a strip along each is slow to cut with, so
/// they're added up once and kept: a board being routed asks for the same
/// pads' over and over.
pub(crate) fn room_round(outline: &[Pt], by: f64) -> Arc<Vec<Arc<Cut>>> {
    let key: Vec<u64> = outline
        .iter()
        .flat_map(|p| [p.x, p.y])
        .chain([by])
        .map(f64::to_bits)
        .collect();
    if let Some(room) = threads::lock(&ROOMS).get(&key) {
        return room.clone();
    }
    // Worked out with the lock let go: at worst two threads do it.
    let mut room = Vec::new();
    for shape in grown(outline, by) {
        for (i, contour) in shape.iter().enumerate() {
            let mut contour = polygon(contour);
            if i > 0 {
                contour.reverse();
            }
            room.push(Cut::new(contour));
        }
    }
    let room = Arc::new(room);
    let mut rooms = threads::lock(&ROOMS);
    if rooms.len() >= ROOMS_KEPT {
        rooms.clear();
    }
    rooms.insert(key, room.clone());
    room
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
    fn the_room_round_a_curved_pad_is_its_strips_added_up() {
        use crate::pour::outlines::{shape_area, signed_area};
        // A ring cut open: growing it leaves its hole, smaller.
        let circle = |r: f64| -> Vec<Pt> {
            let turn = |i: i32| f64::from(i) * std::f64::consts::TAU / 120.0;
            let at = |i: i32| Pt::new(r * turn(i).cos(), r * turn(i).sin());
            (0..120).map(at).collect()
        };
        let ring = band(&circle(1.0), 0.4).remove(0);
        let room = room_round(&ring, 0.2);
        assert_eq!(room.len(), 2);
        let outlines: Vec<Contour> = room.iter().map(|c| c.contour().clone()).collect();
        assert!(signed_area(&outlines[0]) > 0.0 && signed_area(&outlines[1]) < 0.0);

        let mut strips = edge_strips(&ring, 0.2);
        strips.push(polygon(&ring));
        let around = vec![polygon(&square(0.0, 3.0))];
        let cut = |by: &Vec<Contour>| -> f64 {
            let left: Shapes = around.overlay(by, OverlayRule::Difference, FillRule::NonZero);
            left.iter().map(|s| shape_area(s)).sum()
        };
        assert!((cut(&outlines) - cut(&strips)).abs() < 1e-6);
        // Asked for again, it's the one kept.
        assert!(Arc::ptr_eq(&room, &room_round(&ring, 0.2)));
        assert!(!Arc::ptr_eq(&room, &room_round(&ring, 0.3)));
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
