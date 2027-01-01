//! Taking needless turns out of a 45° or 90° path. The finish reaches as far ahead
//! as it can from each corner, which leaves jogs (level, up, level, up)
//! where one bend would do. Done to routes once routing is over
//! ([`crate::suggest`]), never while it goes on: which way one track goes
//! changes what's left for the next.

use super::Style;
use crate::geometry::{path_length, Pt};

/// How much longer counts as no longer, millimetres: rounding only.
const SAME_LENGTH: f64 = 1e-6;

/// `points` with as few turns as a two-piece bend between any two of its
/// corners, in `style`, can leave it, where that's `clear`, no longer, and turns no more
/// sharply. The same path when none does.
pub(crate) fn fewer_turns(
    mut points: Vec<Pt>,
    style: Style,
    clear: impl Fn(Pt, &[Pt]) -> bool,
) -> Vec<Pt> {
    loop {
        let (now, sharpest) = turns(&points);
        // One turn is the least between ends that aren't in line, and a
        // path with one that could go is longer than need be.
        if now < 2 {
            return points;
        }
        let mut best: Option<(usize, Vec<Pt>)> = None;
        for i in 0..points.len() {
            for j in (i + 2..points.len()).rev() {
                let was = path_length(&points[i..=j]);
                for way in style.ways(points[i], points[j]) {
                    let first = points[i].distance(way[0]);
                    if first + path_length(&way) > was + SAME_LENGTH {
                        continue;
                    }
                    let mut next = points[..=i].to_vec();
                    next.extend(&way);
                    next.extend(&points[j + 1..]);
                    let (left, sharp) = turns(&next);
                    let least = best.as_ref().map_or(now, |(least, _)| *least);
                    if left < least && sharp <= sharpest + 1e-6 && clear(points[i], &way) {
                        best = Some((left, in_line_joined(&next)));
                    }
                }
            }
        }
        match best {
            Some((_, next)) => points = next,
            None => return points,
        }
    }
}

/// How many turns `points` makes, and how sharp the sharpest is: from −1
/// for straight on to 1 for straight back.
pub(crate) fn turns(points: &[Pt]) -> (usize, f64) {
    let mut count = 0;
    let mut sharpest = -1.0_f64;
    for w in points.windows(3) {
        if let (Some(a), Some(b)) = ((w[1] - w[0]).unit(), (w[2] - w[1]).unit()) {
            let back = -a.dot(b);
            // The same turn `engine::cost::bends` counts.
            if back > -1.0 + 1e-4 {
                count += 1;
            }
            sharpest = sharpest.max(back);
        }
    }
    (count, sharpest)
}

/// `points` without the corners it goes straight on at.
fn in_line_joined(points: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for &p in points {
        while let [.., a, b] = out[..] {
            let straight_on = match ((b - a).unit(), (p - b).unit()) {
                (Some(u), Some(v)) => u.dot(v) > 0.0 && (u.x * v.y - u.y * v.x).abs() < 1e-9,
                _ => false,
            };
            if !straight_on {
                break;
            }
            out.pop();
        }
        out.push(p);
    }
    out
}
