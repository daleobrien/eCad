//! A pour's edges made smooth: corners rounded to a larger radius than its
//! least width gives ([`super::rounding`]), and the bumps between the rooms
//! round two pads taken down. Only the tips go: what it joins stays joined,
//! so it's left out while a board is routed ([`super::fill_board`] has it).

use i_overlay::core::overlay_rule::OverlayRule;

use super::cutout::{bounds, Cutter, Grid};
use super::dead::Anchor;
use super::outlines::{circle, shape_area, Contour};
use super::rounding::{grown_back, grown_contour, pinches, PULL};
use crate::fast_hash::FastMap;
use crate::geometry::{Geometry, Pt};

/// The radius corners are rounded to, millimetres, and that of those where
/// the copper is too narrow for it.
pub(super) const SMOOTH: f64 = 0.3;
const NARROWER: f64 = 0.2;

/// The least a tip is, square millimetres: less isn't seen.
const LEAST_TIP: f64 = 1e-4;

/// The most, in squares of the radius: more is an arm, not a corner.
const MOST_TIP: f64 = 0.6;

/// Copper nearer than this is copper that touches, millimetres.
const TOUCH: f64 = 1e-5;

/// How much more than a tip is cut, millimetres, so that no hair is left.
const CLEAN: f64 = 1e-4;

/// `shapes` with their corners smooth, but for one that any of `anchors`
/// reaches.
pub(super) fn smoothed(
    grid: Grid,
    shapes: Vec<Vec<Contour>>,
    anchors: &[Anchor],
) -> Vec<Vec<Contour>> {
    [SMOOTH, NARROWER].into_iter().fold(shapes, |shapes, by| {
        smoothed_by(grid.clone(), shapes, anchors, by)
    })
}

/// [`smoothed`], to the radius `by`.
fn smoothed_by(
    grid: Grid,
    shapes: Vec<Vec<Contour>>,
    anchors: &[Anchor],
    by: f64,
) -> Vec<Vec<Contour>> {
    let cutter = Cutter::new(grid.clone(), &[]);
    // Cut back by the radius: outlines made smaller and holes larger.
    let turned = |c: &Contour| -> Contour { c.iter().rev().copied().collect() };
    let mut inside: Vec<Contour> = Vec::new();
    let mut outside: Vec<Contour> = Vec::new();
    for shape in &shapes {
        for (i, contour) in shape.iter().enumerate() {
            let made = grown_contour(&cutter, &turned(contour), i == 0, by);
            if i == 0 {
                inside.extend(made.iter().map(turned));
            } else {
                outside.extend(made.iter().cloned());
            }
        }
    }
    let mut left = cutter.shapes(inside.iter(), outside.iter(), OverlayRule::Difference);
    for _ in 0..2 {
        let apart: Vec<Contour> = pinches(&left, by)
            .into_iter()
            .map(|p| circle(p, by + PULL))
            .collect();
        if apart.is_empty() {
            break;
        }
        left = cutter.shapes(left.iter().flatten(), apart.iter(), OverlayRule::Difference);
    }
    let round = grown_back(grid.clone(), left, by);
    let edge = Edge::of(&round);
    let tips: Vec<Vec<Contour>> = cutter
        .shapes(
            shapes.iter().flatten(),
            round.iter().flatten(),
            OverlayRule::Difference,
        )
        .into_iter()
        .filter(|tip| {
            tip.len() == 1
                && (LEAST_TIP..MOST_TIP * by * by).contains(&shape_area(tip))
                && edge.meets_once(&tip[0])
                && {
                    let boxes = [bounds(&tip[0])];
                    !anchors.iter().any(|a| a.joins(tip, &boxes))
                }
        })
        .collect();
    if tips.is_empty() {
        return shapes;
    }
    let tips = grown_back(grid, tips, CLEAN);
    let mut out = cutter.shapes(
        shapes.iter().flatten(),
        tips.iter().flatten(),
        OverlayRule::Difference,
    );
    out.iter_mut().flatten().for_each(without_steps);
    out
}

/// Takes out of `contour` the steps left where a tip was cut a little wide:
/// points on top of each other, and corners that stick out by hardly anything.
/// Copper is gained by [`CLEAN`] at most, far less than what's cut back
/// further than the gaps leaves spare.
fn without_steps(contour: &mut Contour) {
    let mut i = 0;
    while i < contour.len() && contour.len() > 3 {
        let n = contour.len();
        let at = |i: usize| Pt::new(contour[i % n][0], contour[i % n][1]);
        let (a, b, c) = (at(i + n - 1), at(i), at(i + 1));
        let (u, v) = (b - a, c - b);
        let out = u.x * v.y - u.y * v.x > 0.0;
        let on = a.distance(b) < 2.0 * CLEAN;
        if on || out && Geometry::distance_to_segment(b, a, c) < 2.0 * CLEAN {
            contour.remove(i);
        } else {
            i += 1;
        }
    }
}

/// The sides of some shapes, by the squares they're in.
struct Edge {
    sides: Vec<(Pt, Pt)>,
    squares: FastMap<(i64, i64), Vec<usize>>,
}

/// The side of a square, millimetres.
const SQUARE: f64 = 0.5;

impl Edge {
    fn of(shapes: &[Vec<Contour>]) -> Self {
        let sides: Vec<(Pt, Pt)> = shapes.iter().flatten().flat_map(sides).collect();
        let mut squares: FastMap<(i64, i64), Vec<usize>> = FastMap::default();
        let at = |v: f64| (v / SQUARE).floor() as i64;
        for (i, (a, b)) in sides.iter().enumerate() {
            for x in at(a.x.min(b.x) - TOUCH)..=at(a.x.max(b.x) + TOUCH) {
                for y in at(a.y.min(b.y) - TOUCH)..=at(a.y.max(b.y) + TOUCH) {
                    squares.entry((x, y)).or_default().push(i);
                }
            }
        }
        Self { sides, squares }
    }

    fn holds(&self, p: Pt) -> bool {
        let square = ((p.x / SQUARE).floor() as i64, (p.y / SQUARE).floor() as i64);
        self.squares.get(&square).is_some_and(|here| {
            here.iter().any(|&i| {
                let (a, b) = self.sides[i];
                Geometry::distance_to_segment(p, a, b) < TOUCH
            })
        })
    }

    /// Whether `tip` meets these along one stretch of its edge: along two
    /// it's between them, and joins them.
    fn meets_once(&self, tip: &Contour) -> bool {
        let on: Vec<bool> = sides(tip).map(|(a, b)| self.holds((a + b) * 0.5)).collect();
        let starts = (0..on.len()).filter(|&i| on[i] && !on[(i + on.len() - 1) % on.len()]);
        starts.count() == 1
    }
}

fn sides(contour: &Contour) -> impl Iterator<Item = (Pt, Pt)> + '_ {
    let at = |[x, y]: [f64; 2]| Pt::new(x, y);
    (0..contour.len()).map(move |i| (at(contour[i]), at(contour[(i + 1) % contour.len()])))
}
