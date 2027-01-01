//! How tracks leave pads with straight sides: the pad one starts on
//! ([`pad_under`]), whether a way goes square out of it ([`slant`]), and the bends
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
