//! Path geometry shared by the tidying of the schematic's wires
//! (`wiretidy`) and the board's tracks (`tracktidy`). A wire and a track are
//! both a path of corners, so the same rules keep both clean: repeated
//! corners and corners in the middle of a straight run go, a path that
//! doubles back or loops round to where it has been loses the part that
//! leads nowhere (unless something connects to that part), and two paths
//! that duplicate, overlap or meet end to end become one.

use crate::geometry::{Geometry, Pt};
use crate::netlist::TOLERANCE;

/// Something a path can connect to, which tidying mustn't cut it away from:
/// a pin, net label, pad or via (a point, or a disc), or another wire or
/// track (a path), reaching `radius` either side.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub path: Vec<Pt>,
    pub radius: f64,
}

impl Anchor {
    /// An anchor at a point.
    pub fn point(at: Pt) -> Anchor {
        Anchor::disc(at, 0.0)
    }

    /// A round anchor: a pad or via.
    pub fn disc(at: Pt, radius: f64) -> Anchor {
        Anchor {
            path: vec![at],
            radius,
        }
    }

    /// Another wire or track, `radius` either side of its path.
    pub fn path(path: &[Pt], radius: f64) -> Anchor {
        Anchor {
            path: path.to_vec(),
            radius,
        }
    }
}

fn near(p: Pt, q: Pt) -> bool {
    p.distance(q) < TOLERANCE
}

/// Whether `p` lies on the path through `path`.
pub fn on_path(p: Pt, path: &[Pt]) -> bool {
    path.windows(2)
        .any(|w| Geometry::distance_to_segment(p, w[0], w[1]) < TOLERANCE)
}

/// How far `p` is from the path through `path` (a lone point too).
fn distance_to(p: Pt, path: &[Pt]) -> f64 {
    match path {
        [] => f64::INFINITY,
        [q] => p.distance(*q),
        _ => path
            .windows(2)
            .map(|w| Geometry::distance_to_segment(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// Whether `anchor` touches the path through `path`: a corner of either
/// lies on the other. (Paths that only cross don't connect.)
fn touches(anchor: &Anchor, path: &[Pt]) -> bool {
    let reach = anchor.radius + TOLERANCE;
    anchor.path.iter().any(|&p| distance_to(p, path) < reach)
        || path.iter().any(|&p| distance_to(p, &anchor.path) < reach)
}

/// Whether taking away the path along `removed`, leaving that along `kept`,
/// would cut something off: an anchor that touches what goes but not what
/// stays.
fn cuts_off(anchors: &[Anchor], removed: &[Pt], kept: &[Pt]) -> bool {
    anchors
        .iter()
        .any(|anchor| touches(anchor, removed) && !touches(anchor, kept))
}

/// `points` without repeated corners, or corners in the middle of a
/// straight run.
pub fn straighten(points: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_none_or(|&last| !near(last, p)) {
            out.push(p);
        }
    }
    let mut i = 1;
    while i + 1 < out.len() {
        let a = out[i] - out[i - 1];
        let b = out[i + 1] - out[i];
        let cross = a.x * b.y - a.y * b.x;
        if cross.abs() < 1e-6 && a.dot(b) > 0.0 {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// A loop cut out of `p`: from a corner round to where it passed before,
/// unless the loop reaches one of `anchors` the rest doesn't.
fn cut_loop(p: &[Pt], anchors: &[Anchor]) -> Option<Vec<Pt>> {
    for i in 0..p.len() {
        for j in (i + 2)..p.len() {
            if !near(p[i], p[j]) {
                continue;
            }
            let kept: Vec<Pt> = p[..=i].iter().chain(&p[j + 1..]).copied().collect();
            if !cuts_off(anchors, &p[i..=j], &kept) {
                return Some(kept);
            }
        }
    }
    None
}

/// A piece of `p` that goes straight back the way it came (short of where
/// it started) cut off at the turn, unless it reaches one of `anchors`.
fn cut_doubling_back(p: &[Pt], anchors: &[Anchor]) -> Option<Vec<Pt>> {
    for i in 1..p.len().saturating_sub(1) {
        let (a, b, c) = (p[i - 1], p[i], p[i + 1]);
        let d = b - a;
        let len2 = d.dot(d);
        if len2 < TOLERANCE * TOLERANCE {
            continue;
        }
        let normal = Pt::new(-d.y, d.x) * (1.0 / len2.sqrt());
        let along = (c - a).dot(d) / len2;
        if (c - a).dot(normal).abs() >= TOLERANCE || along <= 0.0 || along >= 1.0 {
            continue;
        }
        // From c out to b and back leads nowhere.
        let kept: Vec<Pt> = p[..i].iter().chain(&p[i + 1..]).copied().collect();
        if !cuts_off(anchors, &[c, b], &kept) {
            return Some(kept);
        }
    }
    None
}

/// `points` straightened, and without loops or pieces that double back,
/// except where those reach one of `anchors`.
pub fn cut_strays(points: &[Pt], anchors: &[Anchor]) -> Vec<Pt> {
    let mut p = straighten(points);
    while let Some(cut) = cut_loop(&p, anchors).or_else(|| cut_doubling_back(&p, anchors)) {
        p = straighten(&cut);
    }
    p
}

/// Whether every corner and every piece's middle of `b` lies on `a`: `b`
/// duplicates `a`, or a part of it.
pub fn covers(a: &[Pt], b: &[Pt]) -> bool {
    b.iter().all(|&q| on_path(q, a))
        && b.windows(2).all(|w| {
            let mid = Pt::new((w[0].x + w[1].x) / 2.0, (w[0].y + w[1].y) / 2.0);
            on_path(mid, a)
        })
}

/// Two straight paths on the same line that overlap, as one.
pub fn collinear_union(a: &[Pt], b: &[Pt]) -> Option<Vec<Pt>> {
    let ([a0, a1], [b0, b1]) = (a, b) else {
        return None;
    };
    let dir = (*a1 - *a0).unit()?;
    let normal = Pt::new(-dir.y, dir.x);
    // Both ends of `b` must lie on `a`'s line.
    if (*b0 - *a0).dot(normal).abs() >= TOLERANCE || (*b1 - *a0).dot(normal).abs() >= TOLERANCE {
        return None;
    }
    let t = |q: Pt| (q - *a0).dot(dir);
    let (lo_a, hi_a) = (t(*a0).min(t(*a1)), t(*a0).max(t(*a1)));
    let (lo_b, hi_b) = (t(*b0).min(t(*b1)), t(*b0).max(t(*b1)));
    // A real overlap, not just touching at an end.
    if hi_a.min(hi_b) - lo_a.max(lo_b) <= TOLERANCE {
        return None;
    }
    Some(vec![*a0 + dir * lo_a.min(lo_b), *a0 + dir * hi_a.max(hi_b)])
}

/// Two paths where an end of one meets an end of the other, as one running
/// through both, with the point where they met. Not when they would close a
/// loop, or the meeting point is somewhere else on either path too.
pub fn join_ends(a: &[Pt], b: &[Pt]) -> Option<(Pt, Vec<Pt>)> {
    if a.len() < 2 || b.len() < 2 {
        return None;
    }
    for a_at_end in [true, false] {
        for b_at_start in [true, false] {
            let pa = if a_at_end { a[a.len() - 1] } else { a[0] };
            let pb = if b_at_start { b[0] } else { b[b.len() - 1] };
            if !near(pa, pb) {
                continue;
            }
            let a_other = if a_at_end { a[0] } else { a[a.len() - 1] };
            let b_other = if b_at_start { b[b.len() - 1] } else { b[0] };
            if near(a_other, b_other) {
                continue;
            }
            let a_rest = if a_at_end { &a[..a.len() - 1] } else { &a[1..] };
            let b_rest = if b_at_start {
                &b[1..]
            } else {
                &b[..b.len() - 1]
            };
            if on_path(pa, a_rest) || on_path(pb, b_rest) {
                continue;
            }
            let mut joined: Vec<Pt> = if a_at_end {
                a.to_vec()
            } else {
                a.iter().rev().copied().collect()
            };
            if b_at_start {
                joined.extend(b.iter().skip(1));
            } else {
                joined.extend(b.iter().rev().skip(1));
            }
            return Some((pa, joined));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(points: &[(f64, f64)]) -> Vec<Pt> {
        points.iter().map(|&(x, y)| Pt::new(x, y)).collect()
    }

    #[test]
    fn straight_runs_lose_their_middle_corners() {
        let p = straighten(&pts(&[(0.0, 0.0), (5.0, 0.0), (5.0, 0.0), (10.0, 0.0)]));
        assert_eq!(p, pts(&[(0.0, 0.0), (10.0, 0.0)]));
    }

    #[test]
    fn doubling_back_loses_the_stray_piece() {
        // Out to 10, back to 6, then up: 6..10 leads nowhere.
        let path = pts(&[(0.0, 0.0), (10.0, 0.0), (6.0, 0.0), (6.0, 5.0)]);
        assert_eq!(
            cut_strays(&path, &[]),
            pts(&[(0.0, 0.0), (6.0, 0.0), (6.0, 5.0)])
        );
        // Unless something connects out there: a pad, or another path
        // that the turn ends on.
        let pad = Anchor::disc(Pt::new(10.0, 0.0), 0.5);
        assert_eq!(cut_strays(&path, &[pad]), path);
        let crossing = Anchor::path(&pts(&[(10.0, -5.0), (10.0, 5.0)]), 0.0);
        assert_eq!(cut_strays(&path, &[crossing]), path);
    }

    #[test]
    fn loops_back_to_a_point_are_cut_out() {
        let path = pts(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0, 5.0),
            (8.0, 5.0),
            (5.0, 0.0),
            (10.0, 0.0),
        ]);
        assert_eq!(cut_strays(&path, &[]), pts(&[(0.0, 0.0), (10.0, 0.0)]));
        let via = Anchor::point(Pt::new(8.0, 5.0));
        assert_eq!(cut_strays(&path, &[via]).len(), 6);
    }

    #[test]
    fn paths_join_overlap_and_cover() {
        let a = pts(&[(0.0, 0.0), (10.0, 0.0)]);
        assert!(covers(&a, &pts(&[(10.0, 0.0), (2.0, 0.0)])));
        assert_eq!(
            collinear_union(&a, &pts(&[(5.0, 0.0), (15.0, 0.0)])),
            Some(pts(&[(0.0, 0.0), (15.0, 0.0)]))
        );
        assert_eq!(
            join_ends(&a, &pts(&[(10.0, 5.0), (10.0, 0.0)])),
            Some((
                Pt::new(10.0, 0.0),
                pts(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0)])
            ))
        );
        // Ends that would close a loop stay apart.
        assert_eq!(join_ends(&a, &pts(&[(10.0, 0.0), (0.0, 0.0)])), None);
    }
}
