//! Where connections cross: pairs on different nets whose straight lines
//! cut through each other. Lines meeting at a pad, or just touching, don't
//! count.

use super::Connection;
use crate::geometry::Pt;

/// The crossing point of each pair of connections on different nets.
pub(super) fn find(list: &[Connection]) -> Vec<Pt> {
    let mut points = Vec::new();
    for (i, a) in list.iter().enumerate() {
        for b in &list[i + 1..] {
            if a.net == b.net {
                continue;
            }
            if let Some(p) = crossing(a.from.at, a.to.at, b.from.at, b.to.at) {
                points.push(p);
            }
        }
    }
    points
}

/// Where segments `a1`–`a2` and `b1`–`b2` cross, strictly inside both.
pub(crate) fn crossing(a1: Pt, a2: Pt, b1: Pt, b2: Pt) -> Option<Pt> {
    const EPS: f64 = 1e-9;
    let r = a2 - a1;
    let s = b2 - b1;
    let denom = cross(r, s);
    if denom.abs() < EPS {
        // Parallel (or a point): no single crossing.
        return None;
    }
    let q = b1 - a1;
    let t = cross(q, s) / denom;
    let u = cross(q, r) / denom;
    let inside = |v: f64| v > 1e-6 && v < 1.0 - 1e-6;
    (inside(t) && inside(u)).then(|| a1 + r * t)
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}
