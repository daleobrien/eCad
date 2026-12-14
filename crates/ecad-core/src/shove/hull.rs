//! The room round a piece of copper that pushes, and walking a track round
//! it: the room is the piece swept by an octagon, so a track walked round
//! a level, upright or 45° piece keeps to level, upright and 45° pieces.

use crate::board_copper::{polygon_contains, segment_distance};
use crate::geometry::Pt;

/// The room `r` round the piece `a`–`b` (a point when `a == b`), as a
/// convex polygon, counter-clockwise: the piece swept by an octagon whose
/// sides are level, upright and at 45° and lie `r` from its middle (its
/// corners `r / cos 22.5°`, 8% further). Every point of it is at least
/// `r` from the piece.
pub(super) fn room(a: Pt, b: Pt, r: f64) -> Vec<Pt> {
    let eighth = std::f64::consts::FRAC_PI_8;
    let far = r / eighth.cos();
    let corners: Vec<Pt> = [a, b]
        .into_iter()
        .flat_map(|centre| {
            (0..8).map(move |k| centre + Pt::polar(far, eighth + k as f64 * 2.0 * eighth))
        })
        .collect();
    hull(corners)
}

/// The convex hull of `points`, counter-clockwise (Andrew's monotone
/// chain).
fn hull(mut points: Vec<Pt>) -> Vec<Pt> {
    points.sort_by(|p, q| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y)));
    points.dedup_by(|p, q| p.distance(*q) < 1e-12);
    if points.len() < 3 {
        return points;
    }
    let cross = |o: Pt, a: Pt, b: Pt| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut lower: Vec<Pt> = Vec::new();
    for &p in &points {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 1e-12
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Pt> = Vec::new();
    for &p in points.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 1e-12
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// How `line` (a track's corners, end to end) gets clear of `room`, the
/// room round the pusher piece `piece`.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Walk {
    /// It's clear already.
    Clear,
    /// Its corners, round the room.
    Round(Vec<Pt>),
    /// Its first (0) or last (1) corner is inside the room.
    EndInside(usize),
    /// It crosses the pusher's centre line.
    Crosses,
}

/// Where `line` crosses the room's outline: piece `i` of the line at `t`
/// along it, on side `side` of the room at `u` along that.
#[derive(Copy, Clone, Debug)]
struct Crossing {
    i: usize,
    t: f64,
    side: usize,
    u: f64,
    at: Pt,
}

/// Where `a`–`b` crosses `c`–`d`: how far along each (0 to 1), or none
/// when they don't meet or run side by side.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<(f64, f64)> {
    let r = b - a;
    let s = d - c;
    let den = r.x * s.y - r.y * s.x;
    if den.abs() < 1e-12 {
        return None;
    }
    let w = c - a;
    let t = (w.x * s.y - w.y * s.x) / den;
    let u = (w.x * r.y - w.y * r.x) / den;
    let ok = |v: f64| (-1e-9..=1.0 + 1e-9).contains(&v);
    (ok(t) && ok(u)).then_some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
}

/// The length of the path through `points`.
fn length(points: &[Pt]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// How `line` gets clear of `room` round the piece `piece`: where it
/// first goes into the room and last comes out, joined the way round
/// the room on the side the track was on.
pub(super) fn walk_round(line: &[Pt], room: &[Pt], piece: (Pt, Pt)) -> Walk {
    if line.len() < 2 || room.len() < 3 {
        return Walk::Clear;
    }
    if line
        .windows(2)
        .any(|w| segment_distance(w[0], w[1], piece.0, piece.1) < 1e-9)
    {
        return Walk::Crosses;
    }
    if polygon_contains(room, line[0]) {
        return Walk::EndInside(0);
    }
    if polygon_contains(room, line[line.len() - 1]) {
        return Walk::EndInside(1);
    }
    let n = room.len();
    let mut found: Vec<Crossing> = Vec::new();
    for (i, w) in line.windows(2).enumerate() {
        for side in 0..n {
            if let Some((t, u)) = crossing(w[0], w[1], room[side], room[(side + 1) % n]) {
                found.push(Crossing {
                    i,
                    t,
                    side,
                    u,
                    at: w[0] + (w[1] - w[0]) * t,
                });
            }
        }
    }
    found.sort_by(|p, q| p.i.cmp(&q.i).then(p.t.total_cmp(&q.t)));
    let (Some(&e), Some(&x)) = (found.first(), found.last()) else {
        return Walk::Clear;
    };
    if e.at.distance(x.at) < 1e-9 {
        // It only touches a corner of the room.
        return Walk::Clear;
    }
    // Counter-clockwise from `e` to `x`: the corners after `e`'s side up
    // to `x`'s.
    let ccw: Vec<Pt> = if e.side == x.side && x.u >= e.u {
        Vec::new()
    } else {
        let mut out = Vec::new();
        let mut k = (e.side + 1) % n;
        loop {
            out.push(room[k]);
            if k == x.side {
                break;
            }
            k = (k + 1) % n;
        }
        out
    };
    // Clockwise: `e`'s side's first corner back to the one after `x`'s.
    let cw: Vec<Pt> = if e.side == x.side && x.u <= e.u {
        Vec::new()
    } else {
        let mut out = Vec::new();
        let mut k = e.side;
        loop {
            out.push(room[k]);
            if k == (x.side + 1) % n {
                break;
            }
            k = (k + n - 1) % n;
        }
        out
    };
    // The line's corners inside, from `x` back to `e`.
    let inside: Vec<Pt> = line[e.i + 1..=x.i].iter().rev().copied().collect();
    let middle = piece.0 + (piece.1 - piece.0) * 0.5;
    let holds = |way: &[Pt]| {
        let mut ring = vec![e.at];
        ring.extend_from_slice(way);
        ring.push(x.at);
        ring.extend_from_slice(&inside);
        polygon_contains(&ring, middle)
    };
    let span = |way: &[Pt]| {
        let mut path = vec![e.at];
        path.extend_from_slice(way);
        path.push(x.at);
        length(&path)
    };
    let way = match (holds(&ccw), holds(&cw)) {
        (false, true) => ccw,
        (true, false) => cw,
        _ if span(&cw) < span(&ccw) => cw,
        _ => ccw,
    };
    let mut out: Vec<Pt> = line[..=e.i].to_vec();
    out.push(e.at);
    out.extend(way);
    out.push(x.at);
    out.extend_from_slice(&line[x.i + 1..]);
    out.dedup_by(|p, q| p.distance(*q) < 1e-9);
    Walk::Round(out)
}
