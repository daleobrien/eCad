//! Curves in the board's edges: a corner rounded, a side bent into an arc and
//! its radius, a circle's width, and an edge made wider or higher with its
//! rounded corners kept round. What's changed is a list of
//! [`Corner`]s; [`Board::set_edge`](crate::board::Board::set_edge) has the
//! last word on it.

use std::f64::consts::PI;

use crate::board_edge::{flat, Bow, Corner};
use crate::edge_edit::EdgeRefused;
use crate::geometry::{Pt, Rect};

/// Shorter than this, millimetres, a side isn't there.
const NO_LENGTH: f64 = 1e-6;
/// How far an arc's end may turn from the line it goes on as, radians, and
/// still meet it smoothly.
const SMOOTH: f64 = 0.01;
/// Two sides that turn less than this, radians, are as good as one.
const LEAST_TURN: f64 = 0.02;
/// How a side bends when it's first made an arc: a quarter of a turn.
const QUARTER: f64 = PI / 8.0;

/// The bend of the arc from `a` through `m` to `b`.
pub fn bend_through(a: Pt, m: Pt, b: Pt) -> f64 {
    let (u, v) = (m - a, b - m);
    // An arc turns twice as far as from one of its chords to the next.
    (turn(u, v) / 2.0).tan()
}

/// How far from `u` to `v` it turns, anticlockwise more than 0.
fn turn(u: Pt, v: Pt) -> f64 {
    (u.x * v.y - u.y * v.x).atan2(u.dot(v))
}

/// The signed area `corners` go round, anticlockwise more than 0.
pub fn area(corners: &[Corner]) -> f64 {
    let ring = flat(corners);
    let twice: f64 = crate::board_shape::ring_sides(&ring)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    twice / 2.0
}

/// The box round `corners`, their curves too.
pub fn bounds(corners: &[Corner]) -> Rect {
    let ring = flat(corners);
    let Some(first) = ring.first() else {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    };
    let (mut low, mut high) = (*first, *first);
    for p in &ring {
        low = Pt::new(low.x.min(p.x), low.y.min(p.y));
        high = Pt::new(high.x.max(p.x), high.y.max(p.y));
    }
    Rect::from_corners(low, high)
}

/// Side `side` as an arc.
pub(crate) fn bow(corners: &[Corner], side: usize) -> Option<Bow> {
    let from = *corners.get(side)?;
    Bow::of(from, corners[(side + 1) % corners.len()].at)
}

/// The radius of side `side`, if it's an arc.
pub fn radius(corners: &[Corner], side: usize) -> Option<f64> {
    bow(corners, side).map(|arc| arc.radius)
}

/// The centre and radius of the circle `corners` go round, if that's all
/// they do.
pub fn as_circle(corners: &[Corner]) -> Option<(Pt, f64)> {
    let first = bow(corners, 0)?;
    let mut turned = 0.0;
    for side in 0..corners.len() {
        let arc = bow(corners, side)?;
        let off = arc.centre.distance(first.centre) + (arc.radius - first.radius).abs();
        if off > 1e-4 {
            return None;
        }
        turned += arc.sweep;
    }
    ((turned.abs() - 2.0 * PI).abs() < 1e-6).then_some((first.centre, first.radius))
}

/// `corners` with side `side` straight, or an arc that bulges outwards.
pub fn with_side_bent(
    corners: &[Corner],
    side: usize,
    arc: bool,
) -> Result<Vec<Corner>, EdgeRefused> {
    let outwards = area(corners).signum();
    let mut out = corners.to_vec();
    let from = out.get_mut(side).ok_or(EdgeRefused::Missing)?;
    if !arc {
        from.bend = 0.0;
    } else if from.bend == 0.0 {
        from.bend = QUARTER.tan() * outwards;
    }
    Ok(out)
}

/// `corners` with side `side` bent to go through `to`'s height over its
/// middle, or straight where it's on the line.
pub fn with_side_through(
    corners: &[Corner],
    side: usize,
    to: Pt,
) -> Result<Vec<Corner>, EdgeRefused> {
    let mut out = corners.to_vec();
    let a = corners.get(side).ok_or(EdgeRefused::Missing)?.at;
    let b = corners[(side + 1) % corners.len()].at;
    let along = (b - a).unit().ok_or(EdgeRefused::Missing)?;
    let right = Pt::new(along.y, -along.x);
    let height = (to - (a + b) * 0.5).dot(right);
    let bend = 2.0 * height / a.distance(b);
    out[side].bend = if bend.abs() < 1e-6 { 0.0 } else { bend };
    Ok(out)
}

/// `corners` with side `side`, an arc, of radius `radius`. One that rounds a
/// corner still does, its ends moved; any other keeps its ends.
pub fn with_radius(
    corners: &[Corner],
    side: usize,
    radius: f64,
) -> Result<Vec<Corner>, EdgeRefused> {
    let arc = bow(corners, side).ok_or(EdgeRefused::Missing)?;
    let n = corners.len();
    let next = (side + 1) % n;
    let straight = |side: usize| corners[side].bend == 0.0;
    if n >= 3 && straight((side + n - 1) % n) && straight(next) {
        if let Some(at) = rounds(corners, side) {
            let mut sharp: Vec<Sharp> = corners.iter().map(|c| Sharp::of(*c)).collect();
            sharp[side] = Sharp {
                corner: Corner::sharp(at),
                radius,
            };
            sharp.remove(next);
            return rounded(&sharp);
        }
    }
    let half = corners[side].at.distance(corners[next].at) / 2.0;
    if radius < half - 1e-9 {
        return Err(EdgeRefused::TooTight(half));
    }
    // The same way round, and less or more than half a turn as it was.
    let small = (half / radius).min(1.0).asin();
    let quarter = match arc.sweep.abs() <= PI + 1e-9 {
        true => small / 2.0,
        false => (PI - small) / 2.0,
    };
    let mut out = corners.to_vec();
    out[side].bend = quarter.tan().copysign(arc.sweep);
    Ok(out)
}

/// `corners` with corner `index` rounded by `radius`.
pub fn with_corner_rounded(
    corners: &[Corner],
    index: usize,
    radius: f64,
) -> Result<Vec<Corner>, EdgeRefused> {
    if index >= corners.len() {
        return Err(EdgeRefused::Missing);
    }
    if !can_round(corners, index) {
        return Err(EdgeRefused::NotBetweenLines);
    }
    let mut sharp: Vec<Sharp> = corners.iter().map(|c| Sharp::of(*c)).collect();
    sharp[index].radius = radius;
    rounded(&sharp)
}

/// Whether corner `index` is one between two straight sides.
pub fn can_round(corners: &[Corner], index: usize) -> bool {
    let n = corners.len();
    let (before, at, after) = (
        corners[(index + n - 1) % n],
        corners[index],
        corners[(index + 1) % n],
    );
    n >= 3
        && before.bend == 0.0
        && at.bend == 0.0
        && turn(at.at - before.at, after.at - at.at).abs() > LEAST_TURN
}

/// `corners` with every corner between straight sides rounded by `radius`,
/// those rounded already too; 0 makes them all sharp.
pub fn with_all_rounded(corners: &[Corner], radius: f64) -> Result<Vec<Corner>, EdgeRefused> {
    let mut sharp = sharpened(corners);
    let plain: Vec<Corner> = sharp.iter().map(|s| s.corner).collect();
    let mut any = false;
    for (i, s) in sharp.iter_mut().enumerate() {
        if can_round(&plain, i) {
            s.radius = radius;
            any = true;
        }
    }
    if !any {
        return Err(EdgeRefused::NotBetweenLines);
    }
    rounded(&sharp)
}

/// The radius every corner that can be rounded has, 0 if they're sharp:
/// `Ok(None)` if they aren't the same, and `Err` if there are none.
pub fn common_radius(corners: &[Corner]) -> Result<Option<f64>, EdgeRefused> {
    let sharp = sharpened(corners);
    let plain: Vec<Corner> = sharp.iter().map(|s| s.corner).collect();
    let mut all = (0..sharp.len())
        .filter(|&i| can_round(&plain, i))
        .map(|i| sharp[i].radius);
    let first = all.next().ok_or(EdgeRefused::NotBetweenLines)?;
    Ok(all.all(|r| (r - first).abs() < 1e-3).then_some(first))
}

/// `corners` made `w` wide and `h` high, its lower left where it was. Rounded
/// corners keep their radius, and a circle stays one, of the size changed;
/// an edge with other curves is stretched, and they become straight sides.
pub fn resized(corners: &[Corner], w: f64, h: f64) -> Result<Vec<Corner>, EdgeRefused> {
    let was = bounds(corners);
    if was.w <= 0.0 || was.h <= 0.0 || w <= 0.0 || h <= 0.0 {
        return Err(EdgeRefused::Flat);
    }
    let low = Pt::new(was.x, was.y);
    if as_circle(corners).is_some() {
        let size = if (w - was.w).abs() > 1e-9 { w } else { h };
        let by = size / was.w;
        let scale = |c: &Corner| Corner {
            at: low + (c.at - low) * by,
            ..*c
        };
        return Ok(corners.iter().map(scale).collect());
    }
    let stretched = |p: Pt, from: Pt, by: Pt| {
        let off = p - from;
        from + Pt::new(off.x * by.x, off.y * by.y)
    };
    let sharp = sharpened(corners);
    if sharp.iter().any(|s| s.corner.bend != 0.0) {
        let by = Pt::new(w / was.w, h / was.h);
        let ring = flat(corners).into_iter();
        return Ok(ring.map(|p| Corner::sharp(stretched(p, low, by))).collect());
    }
    let mut next = sharp;
    // Once is enough when the corners are square; the round of another sort
    // reaches less far than the corner would, by an amount that changes.
    for _ in 0..40 {
        let now = bounds(&rounded(&next)?);
        let by = Pt::new(w / now.w, h / now.h);
        if (now.w - w).abs() < 1e-7 && (now.h - h).abs() < 1e-7 {
            break;
        }
        for s in &mut next {
            s.corner.at = stretched(s.corner.at, Pt::new(now.x, now.y), by);
        }
    }
    let made = rounded(&next)?;
    let now = bounds(&made);
    let back = low - Pt::new(now.x, now.y);
    Ok(crate::edge_edit::moved(&made, back))
}

/// A corner as it was before it was rounded.
#[derive(Copy, Clone, Debug)]
struct Sharp {
    corner: Corner,
    /// 0 when it isn't rounded.
    radius: f64,
}

impl Sharp {
    fn of(corner: Corner) -> Self {
        Self {
            corner,
            radius: 0.0,
        }
    }
}

/// Which way side `side` goes at its start and its end.
fn headings(corners: &[Corner], side: usize) -> Option<(Pt, Pt)> {
    let (a, b) = (corners[side], corners[(side + 1) % corners.len()]);
    let along = (b.at - a.at).unit()?;
    let half = 2.0 * a.bend.atan();
    Some((
        along.rotated(-half, Pt::ORIGIN),
        along.rotated(half, Pt::ORIGIN),
    ))
}

/// The corner that side `side` rounds: an arc of less than half a turn that
/// goes on smoothly from the side before it and into the one after.
fn rounds(corners: &[Corner], side: usize) -> Option<Pt> {
    let n = corners.len();
    let arc = bow(corners, side)?;
    let (start, end) = headings(corners, side)?;
    let (_, before) = headings(corners, (side + n - 1) % n)?;
    let (after, _) = headings(corners, (side + 1) % n)?;
    let smooth = turn(before, start).abs() < SMOOTH && turn(end, after).abs() < SMOOTH;
    (n >= 3 && smooth && arc.sweep.abs() < PI - 0.01)
        .then(|| corners[side].at + start * (arc.radius * (arc.sweep.abs() / 2.0).tan()))
}

/// `corners` with each rounding as the corner it rounds. A half turn, as at
/// the end of a slot, is two.
fn sharpened(corners: &[Corner]) -> Vec<Sharp> {
    let mut halved = Vec::new();
    for (i, c) in corners.iter().enumerate() {
        match bow(corners, i).filter(|arc| (arc.sweep.abs() - PI).abs() < 0.01) {
            Some(arc) => {
                let bend = (c.bend.atan() / 2.0).tan();
                halved.push(Corner { bend, ..*c });
                halved.push(Corner {
                    at: arc.at(0.5),
                    bend,
                });
            }
            None => halved.push(*c),
        }
    }
    let n = halved.len();
    let mut found: Vec<Option<Pt>> = (0..n).map(|side| rounds(&halved, side)).collect();
    // One next to an arc that isn't rounding anything must keep its ends.
    while let Some(held) = (0..n).find(|&i| {
        let stays = |side: usize| found[side % n].is_none() && halved[side % n].bend != 0.0;
        found[i].is_some() && (stays(i + n - 1) || stays(i + 1))
    }) {
        found[held] = None;
    }
    let mut out = Vec::new();
    for (i, c) in halved.iter().enumerate() {
        if let Some(at) = found[i] {
            out.push(Sharp {
                corner: Corner::sharp(at),
                radius: bow(&halved, i).map_or(0.0, |arc| arc.radius),
            });
        } else if found[(i + n - 1) % n].is_none() || c.bend != 0.0 {
            // Otherwise it's only where a rounding ends and a line goes on.
            out.push(Sharp::of(*c));
        }
    }
    out
}

/// The edge with its corners `sharp`, each rounded by its radius.
fn rounded(sharp: &[Sharp]) -> Result<Vec<Corner>, EdgeRefused> {
    let n = sharp.len();
    if n < 3 {
        return Err(EdgeRefused::TooFew);
    }
    let at = |i: usize| sharp[i % n].corner.at;
    // How much of each side next to a corner a radius of 1 takes up.
    let takes: Vec<f64> = (0..n)
        .map(|i| {
            if sharp[i].radius <= 0.0 {
                return 0.0;
            }
            let turned = turn(at(i) - at(i + n - 1), at(i + 1) - at(i));
            (turned.abs() / 2.0).tan()
        })
        .collect();
    let mut room = f64::INFINITY;
    let mut fits = true;
    for i in 0..n {
        let j = (i + 1) % n;
        let length = at(i).distance(at(j));
        let taken = takes[i] * sharp[i].radius + takes[j] * sharp[j].radius;
        if taken > length + 1e-9 {
            fits = false;
            // All as round as each other, or as much of what's asked.
            let most = sharp[i].radius.max(sharp[j].radius);
            room = room.min(most * length / taken);
        }
    }
    if !fits {
        return Err(EdgeRefused::NoRoom(room));
    }
    let mut out: Vec<Corner> = Vec::new();
    let mut push = |corner: Corner| match out.last_mut() {
        Some(last) if last.at.distance(corner.at) < NO_LENGTH => *last = corner,
        _ => out.push(corner),
    };
    for (i, s) in sharp.iter().enumerate() {
        let (before, after) = (at(i + n - 1), at(i + 1));
        let back = takes[i] * s.radius;
        let sides = (before - s.corner.at)
            .unit()
            .zip((after - s.corner.at).unit());
        let Some((to_before, to_after)) = sides.filter(|_| back > NO_LENGTH) else {
            push(s.corner);
            continue;
        };
        let turned = turn(s.corner.at - before, after - s.corner.at);
        push(Corner {
            at: s.corner.at + to_before * back,
            bend: (turned / 4.0).tan(),
        });
        push(Corner::sharp(s.corner.at + to_after * back));
    }
    if out.len() > 2 && out[0].at.distance(out[out.len() - 1].at) < NO_LENGTH {
        out.pop();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge_edit::{check, circle};

    fn ring(points: &[(f64, f64)]) -> Vec<Corner> {
        let corner = |&(x, y): &(f64, f64)| Corner::sharp(Pt::new(x, y));
        points.iter().map(corner).collect()
    }

    fn square(w: f64, h: f64) -> Vec<Corner> {
        ring(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)])
    }

    /// 4 corners' squares less their quarter circles.
    fn rounded_area(w: f64, h: f64, r: f64) -> f64 {
        w * h - (4.0 - PI) * r * r
    }

    #[test]
    fn a_corner_rounded_meets_both_sides_and_takes_another_radius() {
        let one = with_corner_rounded(&square(20.0, 10.0), 1, 3.0).unwrap();
        assert_eq!(one.len(), 5);
        assert!(one[1].at.distance(Pt::new(17.0, 0.0)) < 1e-9);
        assert!(one[2].at.distance(Pt::new(20.0, 3.0)) < 1e-9);
        let arc = bow(&one, 1).unwrap();
        assert!(arc.centre.distance(Pt::new(17.0, 3.0)) < 1e-9);
        assert_eq!(check(&one), Ok(()));
        // Its radius changed, the lines stay; at 0 it's the corner again.
        let less = with_radius(&one, 1, 2.0).unwrap();
        assert!(less[1].at.distance(Pt::new(18.0, 0.0)) < 1e-9);
        let none = with_radius(&one, 1, 0.0).unwrap();
        assert_eq!(none.len(), 4);
        assert!(none[1].at.distance(Pt::new(20.0, 0.0)) < 1e-9);
        // The ends of an arc aren't corners between lines.
        let refused = Err(EdgeRefused::NotBetweenLines);
        assert_eq!(with_corner_rounded(&one, 1, 1.0), refused);
    }

    #[test]
    fn every_corner_is_rounded_as_far_as_there_is_room() {
        for turned in [false, true] {
            let mut plain = square(20.0, 10.0);
            if turned {
                plain.reverse();
            }
            let round = with_all_rounded(&plain, 2.0).unwrap();
            assert_eq!(round.len(), 8);
            assert!((area(&round).abs() - rounded_area(20.0, 10.0, 2.0)).abs() < 0.3);
            assert!((common_radius(&round).unwrap().unwrap() - 2.0).abs() < 1e-9);
            let more = with_all_rounded(&round, 3.0).unwrap();
            assert!((common_radius(&more).unwrap().unwrap() - 3.0).abs() < 1e-9);
            let sharp = with_all_rounded(&more, 0.0).unwrap();
            let same = sharp.iter().all(|c| {
                let near = |p: &Corner| p.at.distance(c.at) < 1e-9;
                plain.iter().any(near)
            });
            assert!(sharp.len() == 4 && same);
        }
        let Err(EdgeRefused::NoRoom(most)) = with_all_rounded(&square(20.0, 10.0), 6.0) else {
            panic!("there's no room");
        };
        assert!((most - 5.0).abs() < 1e-9);
        // All the room there is makes a slot, whose ends are still corners.
        let slot = with_all_rounded(&square(20.0, 10.0), 5.0).unwrap();
        assert_eq!(slot.len(), 6);
        assert_eq!(check(&slot), Ok(()));
        assert!((common_radius(&slot).unwrap().unwrap() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn rounded_corners_stay_round_when_its_size_changes() {
        let round = with_all_rounded(&square(20.0, 10.0), 2.0).unwrap();
        let wide = resized(&round, 50.0, 12.0).unwrap();
        let b = bounds(&wide);
        assert!((b.w - 50.0).abs() < 1e-6 && (b.h - 12.0).abs() < 1e-6);
        assert!((common_radius(&wide).unwrap().unwrap() - 2.0).abs() < 1e-6);
        assert!(matches!(
            resized(&round, 3.0, 10.0),
            Err(EdgeRefused::NoRoom(_))
        ));
        // A slot with half-round ends, a shape with slanting sides, and a
        // plain one.
        let mut slot = square(20.0, 4.0);
        slot[1].bend = 1.0;
        slot[3].bend = 1.0;
        let long = resized(&slot, 40.0, 4.0).unwrap();
        assert!((bounds(&long).w - 40.0).abs() < 1e-6);
        assert!((common_radius(&long).unwrap().unwrap() - 2.0).abs() < 1e-6);
        let slant = ring(&[(0.0, 0.0), (20.0, 0.0), (26.0, 9.0), (3.0, 12.0)]);
        let slant = with_all_rounded(&slant, 2.0).unwrap();
        let taller = resized(&slant, 30.0, 20.0).unwrap();
        let b = bounds(&taller);
        assert!((b.w - 30.0).abs() < 1e-3 && (b.h - 20.0).abs() < 1e-3);
        assert!((common_radius(&taller).unwrap().unwrap() - 2.0).abs() < 1e-3);
        let plain = resized(&square(20.0, 10.0), 30.0, 10.0).unwrap();
        assert_eq!(plain, square(30.0, 10.0));
        // A circle stays one.
        let round = resized(&circle(Pt::new(5.0, 5.0), 5.0), 12.0, 10.0).unwrap();
        let (centre, r) = as_circle(&round).unwrap();
        assert!((r - 6.0).abs() < 1e-3 && centre.distance(Pt::new(6.0, 6.0)) < 1e-2);
    }

    #[test]
    fn a_side_is_bent_by_its_kind_its_middle_or_its_radius() {
        let plain = square(20.0, 10.0);
        let bent = with_side_bent(&plain, 0, true).unwrap();
        assert!(area(&bent) > 200.0, "it bulges outwards");
        assert_eq!(with_side_bent(&bent, 0, false).unwrap(), plain);
        // Five down over a side of twenty: a radius of 12.5.
        let dip = with_side_through(&plain, 0, Pt::new(9.0, -5.0)).unwrap();
        assert!((radius(&dip, 0).unwrap() - 12.5).abs() < 1e-9);
        assert!(bow(&dip, 0).unwrap().at(0.5).distance(Pt::new(10.0, -5.0)) < 1e-9);
        let flat = with_side_through(&dip, 0, Pt::new(9.0, 0.0)).unwrap();
        assert_eq!(flat, plain);
        let wider = with_radius(&dip, 0, 30.0).unwrap();
        assert!((radius(&wider, 0).unwrap() - 30.0).abs() < 1e-9);
        assert!(wider[0].bend > 0.0 && wider[0].bend < dip[0].bend);
        let tight = with_radius(&dip, 0, 9.0);
        assert_eq!(tight, Err(EdgeRefused::TooTight(10.0)));
        // Most of a circle stays most of one.
        let most = with_side_through(&plain, 0, Pt::new(10.0, -30.0)).unwrap();
        let other = with_radius(&most, 0, 15.0).unwrap();
        assert!(other[0].bend > 1.0);
    }

    #[test]
    fn an_arc_through_three_points_bends_their_way() {
        let (a, b) = (Pt::new(-1.0, 0.0), Pt::new(1.0, 0.0));
        assert!((bend_through(a, Pt::new(0.0, -1.0), b) - 1.0).abs() < 1e-9);
        assert!((bend_through(a, Pt::new(0.0, 1.0), b) + 1.0).abs() < 1e-9);
        assert_eq!(bend_through(a, Pt::ORIGIN, b), 0.0);
        let bend = bend_through(a, Pt::new(0.0, -0.2), b);
        assert!((bend - 0.2).abs() < 1e-9);
    }
}
