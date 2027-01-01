//! Tracks made to leave their pads square ([`Neaten::square_exits`]). A 45°
//! route of one bend leaves one of its two pads on a slant, whichever way round
//! the bend goes. Going straight out first and taking the slant a little later is no longer,
//! for one gentle bend more, so it's the one thing the neatening spends a bend
//! on: each counts as `neat.exit_bend_mm` of track, which the board has to read
//! neater by more than. A board's score doesn't charge for them
//! ([`crate::exits::square_bends`]), so squaring exits never makes one worse,
//! nor does a run find them worth taking out again.
//!
//! None of the neatening's moves may undo it: an end that leaves its pad square
//! stays so, and no track gets a small dip it hadn't ([`Round::spoils`]).
//!
//! In a row of pads the way a track goes on is often along the row, into the
//! next pad. It can go straight out across the row instead, but is longer for it
//! by about 0.6 of how far it goes: only [`super::bundle`], which has length to
//! spend, does that.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use super::super::play::SAME_LENGTH;
use super::{bounds, comes_near, copper_near, marks, reach, Neaten, Round, LEAST};
use crate::board_copper::PadSite;
use crate::exits::{dips, leave_square, pad_under, slant, GENTLE, SLANT};
use crate::geometry::{path_length, Pt, Rect};
use crate::tuning;

/// The least left of the piece the straight way out is taken from, millimetres.
const LEFT: f64 = 0.1;
/// How near a change a track may have room it hadn't, millimetres.
const NEAR: f64 = 1.0;

impl Neaten {
    /// Every track's ends made to leave their pads square where the board is
    /// neater for it: the boxes round what changed. In a row of them one often
    /// only has room once the next has moved, so those near a change are tried
    /// again, up to `neat.rounds` times. They may be `spare` millimetres longer in
    /// all, and what they are is taken off it.
    pub(super) fn square_exits(&mut self, spare: &mut f64) -> Vec<Rect> {
        let mut changed: Vec<Rect> = Vec::new();
        let tracks: Vec<usize> = self.routes.iter().flatten().copied().collect();
        let mut from = None;
        for _ in 0..tuning::current().neat.rounds {
            let was = changed.len();
            for &t in &tracks {
                let near = from.is_none_or(|from: usize| {
                    let points = &self.router.copper().tracks[t].points;
                    comes_near(points, NEAR, &changed[from..])
                });
                if near {
                    for at_end in [false, true] {
                        changed.extend(self.square_exit(t, at_end, spare));
                    }
                }
            }
            if changed.len() == was {
                break;
            }
            from = Some(was);
        }
        changed
    }

    /// Track `t` made to leave the pad it starts on (or ends on, `at_end`)
    /// square, no more than `spare` longer: the box round what changed, `None`
    /// when it stays.
    fn square_exit(&mut self, t: usize, at_end: bool, spare: &mut f64) -> Option<Rect> {
        let given = &self.router.copper().tracks[t].points;
        if given.len() < 3 {
            return None;
        }
        let was_long = path_length(given);
        let round = self.round(t);
        let mut ways = straight_out(&round, at_end);
        ways.retain(|way| {
            path_length(way) - was_long <= spare.max(0.0) + SAME_LENGTH && !round.spoils(way)
        });
        let moved = ways.iter().map(|w| bounds(w)).reduce(|a, b| a.union(b))?;
        let look = moved.inset(reach());
        let (mut local, which) = copper_near(&round.copper, look.inset(reach()), None);
        let at = which.iter().position(|&i| i == round.at)?;
        let was = marks(&local, Some(look));
        let now = self.marks.neatness();
        let bend = tuning::current().neat.exit_bend_mm;
        let mut best: Option<(f64, Vec<Pt>, _)> = None;
        for points in ways {
            local.tracks[at].points.clone_from(&points);
            let after = self.marks.changed(&was, &marks(&local, Some(look)));
            let spent = bend + (path_length(&points) - was_long).max(0.0);
            let gain = now.sum() - after.neatness().sum() - spent / now.length.max(1.0);
            if gain > best.as_ref().map_or(LEAST, |b| b.0) && self.fits(t, &round, &points) {
                best = Some((gain, points, after));
            }
        }
        let (_, points, after) = best?;
        *spare -= (path_length(&points) - was_long).max(0.0);
        let mut track = round.copper.tracks[round.at].clone();
        track.points.clone_from(&points);
        self.marks = after;
        self.router.shift(std::slice::from_ref(&track), &[]);
        self.moved.insert(track.id, points);
        Some(moved)
    }
}

impl Round {
    /// Whether the track laid at `points` would leave a pad on a slant that it
    /// leaves square now, or have a small dip it hasn't.
    pub(super) fn spoils(&self, points: &[Pt]) -> bool {
        let now = &self.copper.tracks[self.at].points;
        let square = |points: &[Pt]| leave_square(&self.copper, self.at, points);
        let ends = square(now).into_iter().zip(square(points));
        dips(points) > dips(now)
            || ends
                .into_iter()
                .any(|(was, is)| was == Some(true) && is == Some(false))
    }
}

/// The ways the track `round` is round can go straight out of the pad it starts
/// on (or ends on, `at_end`), then take its first piece's slant: out the way
/// its second piece goes, or across that, which is longer. None when it doesn't
/// leave on a slant.
fn straight_out(round: &Round, at_end: bool) -> Vec<Vec<Pt>> {
    let track = &round.copper.tracks[round.at];
    let mut points = track.points.clone();
    if at_end {
        points.reverse();
    }
    let from = points[0];
    let (aside, after) = (points[1] - from, points[2] - points[1]);
    let (Some(way), Some(on)) = (aside.unit(), after.unit()) else {
        return Vec::new();
    };
    let Some(pad) = pad_under(&round.copper, round.at, from) else {
        return Vec::new();
    };
    if slant(pad, way) < SLANT || slant(pad, on) > SLANT || way.dot(on) < GENTLE {
        return Vec::new();
    }
    let along = after.length() - LEFT;
    let mut outs = vec![(on, on, along)];
    // At 45° the slant is as much across as along: what's gone across first is
    // less of it, and more of the piece after.
    if (way.dot(on) - FRAC_1_SQRT_2).abs() < 1e-3 {
        let across = (way - on * way.dot(on)) * SQRT_2;
        outs.push((across, -on, (aside.length() - LEFT) * FRAC_1_SQRT_2));
    }
    let mut ways = Vec::new();
    for (out, moves, room) in outs {
        if taken(round, from, out) {
            continue;
        }
        ways.extend(places(track.width, pad, from, out, room).map(|far| {
            let mut way = vec![from, from + out * far, points[1] + moves * far];
            way.extend(&points[2..]);
            if at_end {
                way.reverse();
            }
            way
        }));
    }
    ways
}

/// How far a track `width` wide could go straight `out` from `from` on `pad`
/// before it turns: a few places past the pad's edge, none further than `room`.
fn places(width: f64, pad: &PadSite, from: Pt, out: Pt, room: f64) -> impl Iterator<Item = f64> {
    let half = if out.dot(Pt::polar(1.0, pad.rotation)).abs() > 0.5 {
        pad.size.0
    } else {
        pad.size.1
    } / 2.0;
    let edge = half - (from - pad.center).dot(out);
    let clear = tuning::current().neat.pad_room;
    [clear, clear / 2.0, width, 2.0 * clear, 4.0 * clear]
        .into_iter()
        .map(move |more| edge + more + 1e-3)
        .chain([room])
        .filter(move |far| *far <= room && *far > edge)
}

/// Whether another track of its net goes `out` from `at` already: two would lie
/// on top of each other.
fn taken(round: &Round, at: Pt, out: Pt) -> bool {
    let copper = &round.copper;
    let (layer, base) = (copper.tracks[round.at].layer, copper.track_base());
    let others = copper.tracks.iter().enumerate();
    let mut others = others.filter(|(i, track)| {
        *i != round.at
            && track.layer == layer
            && copper.group[base + i] == copper.group[base + round.at]
    });
    others.any(|(_, track)| {
        track.segments().into_iter().any(|(a, b)| {
            let goes = |from: Pt, to: Pt| {
                from.distance(at) < 1e-6 && (to - from).unit().is_some_and(|w| w.dot(out) > 0.99)
            };
            goes(a, b) || goes(b, a)
        })
    })
}
