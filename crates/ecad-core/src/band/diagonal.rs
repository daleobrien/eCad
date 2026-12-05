//! The 45° finish: a tight any-angle path redrawn in level, upright and
//! diagonal pieces. From each corner it reaches as far along the path as a
//! two-piece bend stays clear, so the result has few corners; where no bend
//! is clear it keeps the any-angle piece.

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::route::{bends, Router, Start};

/// How far ahead along the path a bend may reach, in corners.
const REACH: usize = 48;

/// `tight` (from its start to its end) redrawn at 45° on `layer`, `half`
/// either side, and whether every piece could be.
pub(super) fn redraw(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    tight: &[Pt],
) -> (Vec<Pt>, bool) {
    let Some((&first, _)) = tight.split_first() else {
        return (Vec::new(), true);
    };
    let end = *tight.last().unwrap_or(&first);
    let clear = |from: Pt, way: &[Pt]| {
        router
            .in_the_way(start, layer, half, from, way, end)
            .is_none()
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
        match found {
            Some((j, way)) => {
                out.extend(way);
                i = j;
            }
            None => {
                out.push(tight[i + 1]);
                all = false;
                i += 1;
            }
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < 1e-9);
    (out, all)
}
