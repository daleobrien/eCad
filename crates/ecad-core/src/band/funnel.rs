//! Pulling a corridor tight: the "simple stupid funnel" over the sides a
//! leg crosses. The shortest path through a corridor of triangles bends
//! only at corners of the sides, which are the corners of grown obstacles,
//! so it hugs them at exactly the room they need.

use crate::geometry::Pt;
use crate::topo::Leg;

/// Positive when `c` is left of the line from `a` through `b`.
fn cross(a: Pt, b: Pt, c: Pt) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn same(a: Pt, b: Pt) -> bool {
    a.distance(b) < 1e-9
}

/// The shortest path along `leg`, from its start to its end, keeping to
/// the corridor.
pub fn pull(leg: &Leg) -> Vec<Pt> {
    let mut portals = Vec::with_capacity(leg.portals.len() + 2);
    portals.push((leg.from, leg.from));
    portals.extend(leg.portals.iter().copied());
    portals.push((leg.to, leg.to));

    let mut path = vec![leg.from];
    let (mut apex, mut left, mut right) = (leg.from, leg.from, leg.from);
    // Where the left and right sides were last set, in `portals`.
    let (mut left_at, mut right_at) = (0, 0);
    let mut i = 1;
    while i < portals.len() {
        let (l, r) = portals[i];
        // The right side swings in (or stays): take it, unless it crosses
        // the left, when the left corner is on the path.
        if cross(apex, right, r) >= 0.0 {
            if same(apex, right) || cross(apex, left, r) < 0.0 {
                right = r;
                right_at = i;
            } else {
                path.push(left);
                apex = left;
                right = apex;
                right_at = left_at;
                i = left_at + 1;
                continue;
            }
        }
        // The same for the left side.
        if cross(apex, left, l) <= 0.0 {
            if same(apex, left) || cross(apex, right, l) > 0.0 {
                left = l;
                left_at = i;
            } else {
                path.push(right);
                apex = right;
                left = apex;
                left_at = right_at;
                i = right_at + 1;
                continue;
            }
        }
        i += 1;
    }
    if !same(*path.last().unwrap_or(&leg.from), leg.to) {
        path.push(leg.to);
    }
    path.dedup_by(|a, b| same(*a, *b));
    path
}
