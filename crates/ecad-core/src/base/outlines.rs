//! The polygons copper, and the room round it, are made of: circles, grown
//! rectangles, capsules round track pieces and strips along edges, all
//! anticlockwise so that, filled by non-zero winding, overlapping ones add up
//! rather than cancel. Also what's asked of a closed line or a piece with
//! holes: its area, and whether a point is in it.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::solver::{Precision, Solver, Strategy};
use i_overlay::float::overlay::FloatOverlay;
use i_overlay::i_shape::source::float::resource::ShapeResource;

use crate::geometry::Pt;

/// A closed outline, its corners in order.
pub(crate) type Contour = Vec<[f64; 2]>;

/// `subject` and `clip` put together by `rule`, filled by non-zero winding.
/// For a whole layer's copper: cutting the edges into short pieces to find
/// where they cross (`Frag`) is up to a tenth faster there than the way
/// `i_overlay` picks for itself, and gives the same shapes.
pub(crate) fn overlay(
    subject: &impl ShapeResource<[f64; 2]>,
    clip: &impl ShapeResource<[f64; 2]>,
    rule: OverlayRule,
) -> Vec<Vec<Contour>> {
    let solver = Solver::with_strategy_and_precision(Strategy::Frag, Precision::HIGH);
    FloatOverlay::<[f64; 2]>::from_subj_and_clip_custom(subject, clip, Default::default(), solver)
        .overlay(rule, FillRule::NonZero)
}

/// Corners round a circle; enough that the polygon's flats are within a
/// few microns of the circle at pad sizes.
const STEPS: usize = 32;

/// The radius from which those of a circle to look at would show, millimetres,
/// and it has twice as many: over any via's.
const LARGE: f64 = 0.75;

fn at(p: Pt) -> [f64; 2] {
    [p.x, p.y]
}

/// Twice the signed area: positive when anticlockwise.
pub(crate) fn signed_area(c: &[[f64; 2]]) -> f64 {
    (0..c.len())
        .map(|i| {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// `c` turned anticlockwise if it isn't.
pub(crate) fn anticlockwise(mut c: Contour) -> Contour {
    if signed_area(&c) < 0.0 {
        c.reverse();
    }
    c
}

/// A polygon through `points`, anticlockwise.
pub(crate) fn polygon(points: &[Pt]) -> Contour {
    anticlockwise(points.iter().map(|p| at(*p)).collect())
}

/// A circle of `radius` round `centre`, drawn outside the circle so it
/// never covers less.
pub(crate) fn circle(centre: Pt, radius: f64) -> Contour {
    circle_of(centre, radius, STEPS)
}

/// [`circle`], with sides too short to see. It's inside that one.
pub(crate) fn fine_circle(centre: Pt, radius: f64) -> Contour {
    let steps = if radius < LARGE { STEPS } else { 2 * STEPS };
    circle_of(centre, radius, steps)
}

fn circle_of(centre: Pt, radius: f64, steps: usize) -> Contour {
    let outside = radius / (std::f64::consts::PI / steps as f64).cos();
    (0..steps)
        .map(|i| {
            let angle = std::f64::consts::TAU * i as f64 / steps as f64;
            [
                centre.x + outside * angle.cos(),
                centre.y + outside * angle.sin(),
            ]
        })
        .collect()
}

/// The rectangle with corners `corners` (in order round it), grown by
/// `by` on every side, keeping square corners.
pub(crate) fn grown_rectangle(corners: [Pt; 4], by: f64) -> Contour {
    let unit = |p: Pt| p.unit().unwrap_or(Pt::ORIGIN);
    let u = unit(corners[1] - corners[0]) * by;
    let v = unit(corners[3] - corners[0]) * by;
    polygon(&[
        corners[0] + (-u) + (-v),
        corners[1] + u + (-v),
        corners[2] + u + v,
        corners[3] + (-u) + v,
    ])
}

/// The area within `by` of the rectangle with corners `corners` (in order
/// round it): [`grown_rectangle`] with round corners.
pub(crate) fn rounded_rectangle(corners: [Pt; 4], by: f64) -> Contour {
    let mut c = corners;
    let (u, v) = (c[1] - c[0], c[2] - c[1]);
    if u.x * v.y - u.y * v.x < 0.0 {
        c.reverse();
    }
    let outside = by / (std::f64::consts::PI / STEPS as f64).cos();
    let quarter = STEPS / 4;
    // Points half a step off the sides, so the flats between two corners
    // are along the sides, `by` away.
    let step = std::f64::consts::TAU / STEPS as f64;
    (0..4)
        .flat_map(|i| {
            let from = (c[(i + 1) % 4] - c[i])
                .unit()
                .or_else(|| (c[i] - c[(i + 3) % 4]).unit())
                .map_or(0.0, Pt::angle);
            let start = from - std::f64::consts::PI;
            (0..quarter).map(move |k| {
                let angle = start + step * (k as f64 + 0.5);
                [
                    c[i].x + outside * angle.cos(),
                    c[i].y + outside * angle.sin(),
                ]
            })
        })
        .collect()
}

/// The area within `radius` of the segment `a`–`b`: a rectangle along it
/// with a half circle at each end.
pub(crate) fn capsule(a: Pt, b: Pt, radius: f64) -> Contour {
    let Some(along) = (b - a).unit() else {
        return circle(a, radius);
    };
    let outside = radius / (std::f64::consts::PI / STEPS as f64).cos();
    let start = along.angle() + std::f64::consts::FRAC_PI_2;
    let half = STEPS / 2;
    let arc = |centre: Pt, from: f64| {
        (0..=half).map(move |i| {
            let angle = from + std::f64::consts::PI * i as f64 / half as f64;
            [
                centre.x + outside * angle.cos(),
                centre.y + outside * angle.sin(),
            ]
        })
    };
    // Round the start end from the left side to the right, then the far end.
    let points: Contour = arc(a, start)
        .chain(arc(b, start + std::f64::consts::PI))
        .collect();
    anticlockwise(points)
}

/// Capsules along every edge of the closed outline `points`.
pub(crate) fn edge_strips(points: &[Pt], radius: f64) -> Vec<Contour> {
    (0..points.len())
        .map(|i| capsule(points[i], points[(i + 1) % points.len()], radius))
        .collect()
}

/// A bar of `width` from `centre` out to `length` along `direction` (a
/// unit vector): a thermal spoke.
pub(crate) fn spoke(centre: Pt, direction: Pt, length: f64, width: f64) -> Contour {
    let across = Pt::new(-direction.y, direction.x) * (width / 2.0);
    let end = centre + direction * length;
    polygon(&[
        centre + (-across),
        end + (-across),
        end + across,
        centre + across,
    ])
}

/// Whether `p` is inside the shape whose first contour is its outline and
/// the rest its holes.
pub(crate) fn shape_contains(shape: &[Contour], p: Pt) -> bool {
    let inside = |c: &Contour| {
        let mut inside = false;
        let mut j = c.len().wrapping_sub(1);
        for i in 0..c.len() {
            let (a, b) = (c[i], c[j]);
            if (a[1] > p.y) != (b[1] > p.y)
                && p.x < (b[0] - a[0]) * (p.y - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    match shape.split_first() {
        Some((outline, holes)) => inside(outline) && !holes.iter().any(inside),
        None => false,
    }
}

/// A shape's area: its outline's less its holes'.
pub(crate) fn shape_area(shape: &[Contour]) -> f64 {
    shape
        .iter()
        .map(|c| signed_area(c) / 2.0)
        .sum::<f64>()
        .abs()
}

/// Whether `p` is in a piece of fill: inside its outline (the first
/// contour) and none of its holes.
pub fn piece_contains(piece: &[Vec<Pt>], p: Pt) -> bool {
    match piece.split_first() {
        Some((outline, holes)) => ring_holds(outline, p) && !holes.iter().any(|h| ring_holds(h, p)),
        None => false,
    }
}

/// The area of a piece of fill: its outline's less its holes'.
pub(crate) fn piece_area(piece: &[Vec<Pt>]) -> f64 {
    piece.iter().map(|c| ring_area(c)).sum::<f64>().abs()
}

/// The area inside `ring`, less than 0 when it goes clockwise.
pub(crate) fn ring_area(ring: &[Pt]) -> f64 {
    let side = |i: usize| (ring[i], ring[(i + 1) % ring.len()]);
    let twice = (0..ring.len())
        .map(side)
        .map(|(a, b)| a.x * b.y - b.x * a.y);
    twice.sum::<f64>() / 2.0
}

/// Whether `p` is inside `ring` (even-odd), worked out just as
/// [`shape_contains`] does.
pub(crate) fn ring_holds(ring: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}
