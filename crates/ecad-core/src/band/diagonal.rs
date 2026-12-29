//! The 45° finish: a tight any-angle path redrawn in level, upright and
//! diagonal pieces. From each corner it reaches as far along the path as a
//! two-piece bend stays clear of copper and the board's edge, so the result
//! has few corners; where no bend is clear it keeps the any-angle piece.

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::route::{bends, Router, Start};

/// How far ahead along the path a bend may reach, in corners.
pub(super) const REACH: usize = 48;

/// The shortest step [`step_towards`] tries, millimetres.
const LEAST_STEP: f64 = 0.02;

/// `tight` (from its start to its end) redrawn at 45° on `layer`, `half`
/// either side, and whether every piece could be.
pub(super) fn redraw(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    tight: &[Pt],
) -> (Vec<Pt>, bool) {
    let mut tight = tight.to_vec();
    let Some((&first, _)) = tight.split_first() else {
        return (Vec::new(), true);
    };
    let end = *tight.last().unwrap_or(&first);
    let clear = |from: Pt, way: &[Pt]| {
        router
            .in_the_way(start, layer, half, from, way, end)
            .is_none()
            && router.clear_of_edge(half, from, way)
    };
    let mut out = vec![first];
    let mut all = true;
    let mut i = 0;
    while i + 1 < tight.len() {
        let from = tight[i];
        let last = (i + REACH).min(tight.len() - 1);
        let found = (i + 1..=last).rev().find_map(|j| {
            bends(from, tight[j])
                .into_iter()
                .find(|way| clear(from, way))
                .map(|way| (j, way))
        });
        if let Some((j, way)) = found {
            out.extend(way);
            i = j;
            continue;
        }
        // No bend reaches the next corner: take the longest step towards it
        // that one does, and go on from there.
        if let Some((part, way)) = step_towards(from, tight[i + 1], |way| clear(from, way)) {
            out.extend(way);
            tight[i] = part;
            continue;
        }
        out.push(tight[i + 1]);
        all = false;
        i += 1;
    }
    out.dedup_by(|a, b| a.distance(*b) < 1e-9);
    (out, all)
}

/// The point furthest from `from` along the way to `to` (halving the step
/// each time, down to [`LEAST_STEP`]) that a 45° bend reaches with `clear`,
/// and that bend.
fn step_towards(from: Pt, to: Pt, clear: impl Fn(&[Pt]) -> bool) -> Option<(Pt, Vec<Pt>)> {
    let mut part = 0.5;
    while from.distance(to) * part >= LEAST_STEP {
        let at = Pt::new(
            from.x + (to.x - from.x) * part,
            from.y + (to.y - from.y) * part,
        );
        if let Some(way) = bends(from, at).into_iter().find(|way| clear(way)) {
            return Some((at, way));
        }
        part /= 2.0;
    }
    None
}
