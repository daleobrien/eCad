//! How tracks leave pads with straight sides: the pad one starts on
//! ([`pad_under`]), whether a way goes square out of it ([`slant`],
//! [`leave_square`]), the small dips one can have on its way ([`dips`]), and the bends
//! only there for a track to do so ([`square_bends`]), which a board's score
//! doesn't charge for. Any net's: whoever laid it, a track that goes
//! straight, on a slant, then straight again is as good as one that leaves its
//! pad on the slant.

use crate::board_copper::{layer_bit, BoardCopper, PadSite};
use crate::geometry::Pt;

/// How far off a pad's axis is a slant, as the sine of the angle: about 3°.
pub(crate) const SLANT: f64 = 0.05;
/// The sharpest turn off a pad's axis, or back to it, that's gentle, as a
/// cosine: 60°, so 45° and no more.
pub(crate) const GENTLE: f64 = 0.5;
/// A dip whose slant and floor are both shorter than this looks like a slip,
/// millimetres.
const DIP: f64 = 2.0;

/// The pad of track `t`'s own with straight sides `at` is on.
pub(crate) fn pad_under(copper: &BoardCopper, t: usize, at: Pt) -> Option<&PadSite> {
    let layer = layer_bit(copper.tracks[t].layer);
    let own = copper.group[copper.track_base() + t];
    let pads = copper.pads.iter().zip(&copper.group);
    pads.filter(|(pad, group)| **group == own && pad.layers & layer != 0)
        .map(|(pad, _)| pad)
        .filter(|pad| !pad.unplated && pad.corners.is_some() && pad.polygon.is_empty())
        .find(|pad| pad.contains(at))
}

/// How far `way`, a unit, is from going along either side of `pad`, as the sine
/// of the angle.
pub(crate) fn slant(pad: &PadSite, way: Pt) -> f64 {
    let along = Pt::polar(1.0, pad.rotation);
    let across = Pt::new(-along.y, along.x);
    way.dot(along).abs().min(way.dot(across).abs())
}

/// Whether track `t`, were it at `points`, would leave the pads it starts and
/// ends on square, going by the piece that crosses the pad's edge. `None` for
/// an end on no pad with straight sides.
pub(crate) fn leave_square(copper: &BoardCopper, t: usize, points: &[Pt]) -> [Option<bool>; 2] {
    let back: Vec<Pt> = points.iter().rev().copied().collect();
    [points, &back[..]].map(|points| {
        let pad = pad_under(copper, t, *points.first()?)?;
        let out = points.windows(2).find(|w| !pad.contains(w[1]))?;
        Some(slant(pad, (out[1] - out[0]).unit()?) < SLANT)
    })
}

/// How many small dips `points` has: a step aside that turns back the other way
/// at once, down, along and up again, with the slant and the floor both short.
/// A corner cut off isn't one, nor a step aside that goes on.
pub(crate) fn dips(points: &[Pt]) -> usize {
    let turn = |i: usize| {
        let (a, b) = (points[i] - points[i - 1], points[i + 1] - points[i]);
        a.x * b.y - a.y * b.x
    };
    let long = |i: usize| points[i].distance(points[i + 1]);
    (1..points.len().saturating_sub(3))
        .filter(|&i| {
            let (a, b, c) = (turn(i), turn(i + 1), turn(i + 2));
            let there_and_back = a * b < 0.0 && b * c > 0.0 || a * b > 0.0 && b * c < 0.0;
            there_and_back && long(i) < DIP && long(i + 1) < DIP
        })
        .count()
}

/// How many bends in `copper`'s tracks are only there for a track to leave a
/// pad square: one where it goes straight out, on a slant, and then on the way
/// it set out. With one of these at both its ends a track of two bends has one,
/// as it couldn't do with none.
pub(crate) fn square_bends(copper: &BoardCopper) -> usize {
    let of = |(t, points): (usize, &Vec<Pt>)| {
        let n = points.len();
        if n < 4 {
            return 0;
        }
        let first = [points[0], points[1], points[2], points[3]];
        let last = [points[n - 1], points[n - 2], points[n - 3], points[n - 4]];
        let ends = [first, last].into_iter();
        ends.filter(|end| is_square(copper, t, end))
            .count()
            .min(n - 3)
    };
    copper
        .tracks
        .iter()
        .map(|t| &t.points)
        .enumerate()
        .map(of)
        .sum()
}

/// Whether `end`, a track's corners from its end on, goes square out of a pad,
/// then on a slant, then on as it set out.
fn is_square(copper: &BoardCopper, t: usize, end: &[Pt; 4]) -> bool {
    let way = |i: usize| (end[i + 1] - end[i]).unit();
    let (Some(out), Some(aside), Some(on)) = (way(0), way(1), way(2)) else {
        return false;
    };
    let turn = out.dot(aside);
    (GENTLE..1.0 - 1e-4).contains(&turn)
        && out.dot(on) > 1.0 - 1e-6
        && pad_under(copper, t, end[0])
            .is_some_and(|pad| slant(pad, out) < SLANT && !pad.contains(end[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(points: &[(f64, f64)]) -> Vec<Pt> {
        points.iter().map(|&(x, y)| Pt::new(x, y)).collect()
    }

    #[test]
    fn a_dip_goes_down_along_and_up_again_in_little_room() {
        let dip = [
            (0.0, 0.0),
            (4.0, 0.0),
            (5.0, -1.0),
            (5.6, -1.0),
            (8.0, 1.4),
            (8.0, 5.0),
        ];
        assert_eq!(dips(&path(&dip)), 1);
        let back: Vec<Pt> = path(&dip).into_iter().rev().collect();
        assert_eq!(dips(&back), 1);
        // A long floor, a step aside, and a corner cut off aren't.
        let long = [(0.0, 0.0), (1.0, 0.0), (2.0, -1.0), (7.0, -1.0), (9.0, 1.0)];
        assert_eq!(dips(&path(&long)), 0);
        let aside = [(0.0, 0.0), (1.0, 0.0), (2.0, -1.0), (3.0, -1.0)];
        assert_eq!(dips(&path(&aside)), 0);
        let cut = [(0.0, 0.0), (3.0, 0.0), (4.0, 1.0), (4.0, 5.0)];
        assert_eq!(dips(&path(&cut)), 0);
        assert_eq!(dips(&path(&[(0.0, 0.0)])), 0);
    }
}
