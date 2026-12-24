//! Keep-out areas on the board: a pink outline, hatched across, bolder when
//! picked.

use super::*;
use ecad_core::Keepout;

/// Board millimetres between the hatch lines.
const HATCH: f64 = 1.0;

pub(crate) fn paint_keepouts(
    view: &View,
    bs: BoardToSheet<'_>,
    keepouts: &[Keepout],
    picked: Option<Uuid>,
    window: &mut Window,
) {
    for keepout in keepouts.iter().filter(|k| k.is_area()) {
        let is_picked = picked == Some(keepout.id);
        let mut ink = board_colors::KEEPOUT;
        ink.a = if is_picked { 1.0 } else { 0.8 };
        let mut faint = ink;
        faint.a *= 0.45;
        for (a, b) in hatch(&keepout.outline, HATCH) {
            stroke_poly(&[bs.pt(a), bs.pt(b)], false, 0.8, faint, view, window);
        }
        let points: Vec<Pt> = keepout.outline.iter().map(|p| bs.pt(*p)).collect();
        let width = if is_picked { 2.0 } else { 1.2 };
        stroke_poly(&points, true, width, ink, view, window);
    }
}

/// Lines at 45° across `poly`, `step` apart, each cut to the polygon.
fn hatch(poly: &[Pt], step: f64) -> Vec<(Pt, Pt)> {
    hatch_across(&[poly], step, 1.0)
}

/// Lines at 45° across the area `contours` bound (an outline and its
/// holes, inside by the even-odd rule), `step` apart, each cut to it:
/// rising to the right when `slope` is 1, falling when it is −1.
pub(crate) fn hatch_across(contours: &[&[Pt]], step: f64, slope: f64) -> Vec<(Pt, Pt)> {
    // Along y − slope·x = c, for c from the area's least to its most.
    let along = |p: Pt| p.y - slope * p.x;
    let all = contours.iter().flat_map(|c| c.iter().copied());
    let (lo, hi) = all.fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(along(p)), hi.max(along(p)))
    });
    let gap = step * std::f64::consts::SQRT_2;
    let mut out = Vec::new();
    let mut c = (lo / gap).floor() * gap + gap;
    while c < hi {
        let mut xs: Vec<f64> = Vec::new();
        for poly in contours {
            let n = poly.len();
            for i in 0..n {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                let (fa, fb) = (along(a) - c, along(b) - c);
                if (fa < 0.0) != (fb < 0.0) {
                    let t = fa / (fa - fb);
                    xs.push(a.x + (b.x - a.x) * t);
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for [x0, x1] in xs.as_chunks::<2>().0 {
            out.push((Pt::new(*x0, slope * x0 + c), Pt::new(*x1, slope * x1 + c)));
        }
        c += gap;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{hatch, hatch_across};
    use ecad_core::Pt;

    #[test]
    fn falling_hatching_misses_a_hole() {
        let outer = [
            Pt::new(0.0, 0.0),
            Pt::new(6.0, 0.0),
            Pt::new(6.0, 6.0),
            Pt::new(0.0, 6.0),
        ];
        let hole = [
            Pt::new(2.0, 2.0),
            Pt::new(4.0, 2.0),
            Pt::new(4.0, 4.0),
            Pt::new(2.0, 4.0),
        ];
        let lines = hatch_across(&[&outer, &hole], 0.5, -1.0);
        assert!(!lines.is_empty());
        for (a, b) in lines {
            // Falling: y + x is the same along each line.
            assert!(((a.y + a.x) - (b.y + b.x)).abs() < 1e-9);
            let mid = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            let in_hole = (2.0 + 1e-9..4.0 - 1e-9).contains(&mid.x)
                && (2.0 + 1e-9..4.0 - 1e-9).contains(&mid.y);
            assert!(!in_hole, "{a:?}–{b:?} crosses the hole");
        }
    }

    #[test]
    fn hatching_stays_inside_a_square() {
        let square = [
            Pt::new(0.0, 0.0),
            Pt::new(4.0, 0.0),
            Pt::new(4.0, 4.0),
            Pt::new(0.0, 4.0),
        ];
        let lines = hatch(&square, 1.0);
        assert!(!lines.is_empty());
        for (a, b) in lines {
            for p in [a, b] {
                assert!((-1e-9..=4.0 + 1e-9).contains(&p.x), "{p:?}");
                assert!((-1e-9..=4.0 + 1e-9).contains(&p.y), "{p:?}");
            }
        }
    }
}
