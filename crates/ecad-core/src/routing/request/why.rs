//! Saying why a route couldn't be found. The search reports where it got
//! nearest the end; the two pieces of other nets' copper nearest that
//! point are the likely bottleneck. If the gap between them is less than a
//! track needs, that's the reason, and if they're on two footprints, moving
//! one apart by the difference is the fix.

use super::{MoveFix, Why};
use crate::board_copper::layer_bit;
use crate::copper_index::{Item, Shape};
use crate::geometry::{Pt, Rect};
use crate::route::{Router, Start};
use crate::topo::NoWay;

/// How far round where the search got stuck to look for copper, mm.
const LOOK: f64 = 3.0;

/// Why the search `no` found no way for a route started on `start`, `half`
/// its width either side.
pub fn diagnose(router: &Router, start: Start, half: f64, no: NoWay) -> Why {
    let Some((at, layer)) = no.near else {
        return Why {
            reason: no.reason,
            at: None,
            fix: None,
        };
    };
    let index = router.index();
    let mut near: Vec<(f64, &Shape)> = index
        .near(layer_bit(layer), Rect::from_corners(at, at).inset(LOOK))
        .into_iter()
        .map(|s| &index.shapes[s])
        .filter(|shape| !start.owns(shape))
        .map(|shape| (shape.distance_to_segment(at, at), shape))
        .collect();
    near.sort_by(|x, y| x.0.total_cmp(&y.0));
    // Copper of one net that touches (a via on its pad, a track into it) is
    // one piece: the bottleneck is between it and the next piece, not
    // inside it.
    let near: Vec<&Shape> = match near.split_first() {
        Some((&(_, first), rest)) => std::iter::once(first)
            .chain(
                rest.iter()
                    .map(|&(_, shape)| shape)
                    .filter(|shape| !one_piece(first, shape)),
            )
            .collect(),
        None => Vec::new(),
    };
    let (a, b) = match near.as_slice() {
        [a, b, ..] => (*a, *b),
        [a] => {
            return Why {
                reason: format!("{} (near {})", no.reason, router.describe(a)),
                at: Some(at),
                fix: None,
            }
        }
        [] => {
            return Why {
                reason: no.reason,
                at: Some(at),
                fix: None,
            }
        }
    };
    let has = gap_between(a, b);
    let need = 2.0 * half + router.needs(start, a) + router.needs(start, b);
    if has >= need - crate::copper_index::SLACK {
        return Why {
            reason: format!("No way through near {}", router.describe(a)),
            at: Some(at),
            fix: None,
        };
    }
    let fix = move_fix(router, a, b, need - has);
    let mut reason = format!(
        "A track needs {need:.2} mm between {} and {}; there's {has:.2} mm",
        router.describe(a),
        router.describe(b),
    );
    if let Some(fix) = &fix {
        reason = format!("{reason}. {}?", fix.label);
    }
    Why {
        reason,
        at: Some(at),
        fix,
    }
}

/// Whether `a` and `b` are one piece of copper: on the same net, and
/// touching.
fn one_piece(a: &Shape, b: &Shape) -> bool {
    a.net.is_some() && a.net == b.net && gap_between(a, b) <= 1e-6
}

/// The gap between `a` and `b` along the line between their middles.
fn gap_between(a: &Shape, b: &Shape) -> f64 {
    let (ca, cb) = (a.bounds.center(), b.bounds.center());
    let inside_b = |p: Pt| b.distance_to_segment(p, p) <= 0.0;
    if inside_b(ca) {
        return 0.0;
    }
    // b's edge on the way to a: the last point of b along the line.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if inside_b(cb + (ca - cb) * mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let edge = cb + (ca - cb) * lo;
    a.distance_to_segment(edge, edge)
}

/// Moving one of two footprints apart by `short`, when `a` and `b` are pads
/// of different ones: the second's away from the first, along its main
/// direction, else the first's.
fn move_fix(router: &Router, a: &Shape, b: &Shape, short: f64) -> Option<MoveFix> {
    let copper = router.copper();
    let pad = |shape: &Shape| match shape.item {
        Item::Pad(p) => Some(&copper.pads[p]),
        _ => None,
    };
    let (pa, pb) = (pad(a), pad(b));
    if let (Some(pa), Some(pb)) = (pa, pb) {
        if pa.placement == pb.placement {
            return None;
        }
    }
    let (moving, away_from) = match (pb, pa) {
        (Some(p), _) => (p, a.bounds.center()),
        (None, Some(p)) => (p, b.bounds.center()),
        (None, None) => return None,
    };
    let away = (moving.center - away_from).unit()?;
    let (along, word) = if away.x.abs() >= away.y.abs() {
        (
            Pt::new(away.x.signum(), 0.0),
            if away.x > 0.0 { "right" } else { "left" },
        )
    } else {
        (
            Pt::new(0.0, away.y.signum()),
            if away.y > 0.0 { "up" } else { "down" },
        )
    };
    let lean = away.x.abs().max(away.y.abs());
    // Up to the next tenth of a millimetre (rounding aside), at least one.
    let amount = (((short / lean) * 10.0 - 1e-6).ceil() / 10.0).max(0.1);
    Some(MoveFix {
        placement: moving.placement,
        by: along * amount,
        label: format!("Move {} {amount:.1} mm {word}", moving.reference),
    })
}
