//! How neat a board's tracks look ([`neatness`]): whether neighbours turn
//! together, their corners line up, the gaps between them are even, tracks run
//! side by side and not on top of one on another layer, and none jogs or leaves
//! a pad awkwardly for no reason. Lower is neater, like
//! every other score here.
//!
//! It reads any copper, whoever laid it. Pieces of track that meet end to end
//! are joined first, since KiCad keeps each apart, and an arc brought in as
//! many short lines is taken as the one bend it stands for. Tracks of the
//! same net aren't neighbours. Pours and the board's edge aren't looked at.
//!
//! Every term is a share or a rate, so a big board and a small one read alike:
//! of the corners with a neighbour, how many turn without it; of the ends on a
//! pad, how many leave it awkwardly; for each 10 mm of track, how many jogs; of
//! the track, how much runs alone, or along one on another layer.
//! Marks for each corner by length instead would count against a board for
//! running its tracks side by side at all. The terms are kept apart, so a board
//! that reads badly says why; [`Neatness::sum`] adds them up with `tuning`'s
//! `neat` weights.

use std::f64::consts::FRAC_PI_4;

use crate::board::CopperLayer;
use crate::board_copper::{layer_bit, BoardCopper, PadSite};
use crate::copper_index::{CopperIndex, Item, Shape};
use crate::fast_hash::FastMap;
use crate::geometry::{path_length, Pt, Rect};
use crate::tuning;

/// How neat a board is, term by term, each from 0 (as neat as can be) to about
/// 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Neatness {
    /// The share of corners beside another track that it doesn't turn with, the
    /// same way near them.
    pub together: f64,
    /// How far the others are from being in line with their neighbour's, as a
    /// share of the furthest that still counts as with it.
    pub in_line: f64,
    /// How uneven the gaps are either side of a track, over all the track.
    pub even: f64,
    /// Short pieces, staircases and bends right by a pad, for each 10 mm.
    pub calm: f64,
    /// How far tracks are from leaving their pads along an axis, by the middle
    /// of a side.
    pub exits: f64,
    /// The share of track with none beside it running the same way. Without this
    /// a track could be neater for being pulled away from its neighbour, as a
    /// corner with none beside it isn't marked for turning alone.
    pub alone: f64,
    /// The share of track lying along another net's on another layer, on top of
    /// it or nearly.
    pub stacked: f64,
    /// The track it was worked out from, millimetres.
    pub length: f64,
}

impl Neatness {
    /// The terms added up, each by its weight; 0 is as neat as can be.
    pub fn sum(&self) -> f64 {
        let w = &tuning::current().neat;
        w.together * self.together
            + w.in_line * self.in_line
            + w.even * self.even
            + w.calm * self.calm
            + w.exits * self.exits
            + w.alone * self.alone
            + w.stacked * self.stacked
    }
}

/// Jogs are counted for this much track, millimetres.
const PER_MM: f64 = 10.0;
/// A share is worked out as if there were this many more corners (or ends)
/// with no marks: a board with two says little.
const FEW: f64 = 4.0;
/// Nearer than this is the same place, millimetres.
const SAME: f64 = 1e-3;
/// Directions whose cross product is under this run the same way (about 3°).
const PARALLEL: f64 = 0.05;
/// Turns gentler than this aren't bends, radians.
const STRAIGHT: f64 = 0.02;
/// Bends the same way this near each other, millimetres, are one corner
/// rounded or cut off: an arc under 2.5 mm in radius comes in as a few pieces
/// no longer than this (`kicad`'s `ARC_TOLERANCE`)…
const CUT_OFF: f64 = 1.0;
/// …and a wider one as gentle bends, none over so many radians, this near.
const ARC: (f64, f64) = (0.4, 2.0);
/// The most one such corner turns, radians: a little over a right angle, as
/// more is a track doubling back.
const CORNER: f64 = 1.8;
/// How far apart gaps are looked at along a track, millimetres.
const STEP: f64 = 0.5;
/// How far back from a corner its neighbours are looked for, millimetres.
const BACK: f64 = 0.75;
/// A neighbour nearer than this share of the reach counts in full, however near
/// it is; from there it fades to nothing at the end of it.
const NEAR: f64 = 2.0 / 3.0;
/// Track this far to the side of one on another layer, edge to edge, is clear of
/// it, millimetres.
const CLEAR: f64 = 0.2;
/// A pad's side longer than this needn't be left at its middle, millimetres.
const WIDE: f64 = 3.0;

/// Tracks joined end to end, from one place that isn't just a bend to another.
struct Run {
    layer: CopperLayer,
    half: f64,
    group: usize,
    net: Option<usize>,
    points: Vec<Pt>,
}

impl Run {
    fn bounds(&self) -> Rect {
        bounds(&self.points)
    }
}

/// The box round `points`, which has some.
pub(crate) fn bounds(points: &[Pt]) -> Rect {
    let one = |p: &Pt| Rect::from_corners(*p, *p);
    points[1..]
        .iter()
        .fold(one(&points[0]), |all, p| all.union(one(p)))
}

/// A bend in a run.
struct Corner {
    at: Pt,
    /// The way into it and out of it.
    into: Pt,
    out: Pt,
    /// The lengths of the pieces either side.
    before: f64,
    after: f64,
    run: usize,
}

/// How neat the tracks in `copper` are.
pub fn neatness(copper: &BoardCopper) -> Neatness {
    marks(copper, None).neatness()
}

/// What a board's neatness is worked out from, counted up so that a change to
/// some of it can be taken off and put back ([`marks`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    /// Corners with a neighbour that doesn't turn with them, those with one
    /// that does, and how far out of line these are.
    apart: f64,
    with: f64,
    off_line: f64,
    /// Millimetres of track, by how uneven its gaps are.
    uneven: f64,
    /// … running alone, and along track on another layer.
    alone: f64,
    stacked: f64,
    jogs: f64,
    /// Ends on a pad, and how awkwardly they leave.
    ends: f64,
    awkward: f64,
    length: f64,
}

impl Marks {
    pub fn neatness(&self) -> Neatness {
        if self.length < SAME {
            return Neatness::default();
        }
        Neatness {
            together: share(self.apart, self.apart + self.with),
            in_line: share(self.off_line, self.with),
            even: self.uneven / self.length,
            calm: self.jogs * PER_MM / self.length,
            exits: share(self.awkward, self.ends),
            alone: self.alone / self.length,
            stacked: self.stacked / self.length,
            length: self.length,
        }
    }

    /// These with `was` of them now `is`.
    pub fn changed(&self, was: &Marks, is: &Marks) -> Marks {
        Marks {
            apart: self.apart - was.apart + is.apart,
            with: self.with - was.with + is.with,
            off_line: self.off_line - was.off_line + is.off_line,
            uneven: self.uneven - was.uneven + is.uneven,
            alone: self.alone - was.alone + is.alone,
            stacked: self.stacked - was.stacked + is.stacked,
            jogs: self.jogs - was.jogs + is.jogs,
            ends: self.ends - was.ends + is.ends,
            awkward: self.awkward - was.awkward + is.awkward,
            length: self.length - was.length + is.length,
        }
    }
}

/// How far from a piece of track a mark can be that it changes, millimetres.
pub(crate) fn reach() -> f64 {
    let neat = &tuning::current().neat;
    neat.turn_reach + neat.gap_reach + 1.0
}

/// The marks of `copper`'s tracks: all of them, or those of the tracks that
/// come into `area`, counting only corners and gaps in it. Where copper has
/// moved, the marks change by what they do in the area round it
/// ([`reach`] past it) and nowhere else; `copper` can then be only that
/// within as far again.
pub(crate) fn marks(copper: &BoardCopper, area: Option<Rect>) -> Marks {
    Looked::new(copper).marks(area)
}

/// How far along the piece into it the corner at `at`, `into` it and then
/// `out`, would have to go to be in line with each corner like it on another
/// net of `copper`'s: back if under 0.
pub(crate) fn in_line_with(
    copper: &BoardCopper,
    track: usize,
    (at, into, out): (Pt, Pt, Pt),
) -> Vec<f64> {
    let turn_reach = tuning::current().neat.turn_reach;
    let looked = Looked::new(copper);
    let layer = copper.tracks[track].layer;
    let group = copper.group[copper.track_base() + track];
    let net = copper.net_of_group().get(&group).copied();
    // The line that halves the turn, which corners in line are all on.
    let halves = left_of(into) + left_of(out);
    let mut found = Vec::new();
    for corner in &looked.corners {
        let run = &looked.runs[corner.run];
        let own = run.group == group || (net.is_some() && run.net == net);
        if own || run.layer != layer || !corner.like(into, out) {
            continue;
        }
        let along = cross(corner.at - at, halves) / cross(into, halves);
        if along.is_finite() && (at + into * along).distance(corner.at) <= turn_reach {
            found.push(along);
        }
    }
    found
}

/// `strip`, but no more of it than comes within `by` of `area`.
fn within(strip: Rect, area: Option<Rect>, by: f64) -> Rect {
    let Some(area) = area.map(|area| area.inset(by)) else {
        return strip;
    };
    Rect::from_corners(
        Pt::new(
            strip.min_x().max(area.min_x()),
            strip.min_y().max(area.min_y()),
        ),
        Pt::new(
            strip.max_x().min(area.max_x()),
            strip.max_y().min(area.max_y()),
        ),
    )
}

/// `marks` as a share of `of`, drawn to nothing where there are few.
fn share(marks: f64, of: f64) -> f64 {
    marks / (of + FEW)
}

/// Which things are where, by layer and place.
type Filed = FastMap<(u32, i64, i64), Vec<usize>>;

/// A board's copper with its tracks joined up.
struct Looked<'a> {
    copper: &'a BoardCopper,
    index: CopperIndex,
    runs: Vec<Run>,
    corners: Vec<Corner>,
    /// The corners by layer and square, `turn_reach` a side.
    filed: Filed,
}

impl<'a> Looked<'a> {
    fn new(copper: &'a BoardCopper) -> Self {
        let index = CopperIndex::small(copper);
        let runs = runs_of(copper, &index);
        let corners: Vec<Corner> = runs
            .iter()
            .enumerate()
            .flat_map(|(r, run)| corners_of(r, run))
            .collect();
        let mut filed = Filed::default();
        for (c, corner) in corners.iter().enumerate() {
            let (x, y) = square(corner.at);
            let key = (runs[corner.run].layer.depth(), x, y);
            filed.entry(key).or_default().push(c);
        }
        Self {
            copper,
            index,
            runs,
            corners,
            filed,
        }
    }

    fn marks(&self, area: Option<Rect>) -> Marks {
        let counted: Vec<bool> = self
            .runs
            .iter()
            .map(|run| area.is_none_or(|area| area.intersects(&run.bounds())))
            .collect();
        let mut marks = Marks {
            jogs: self.restless(&counted),
            length: (self.runs.iter().zip(&counted))
                .filter(|(_, counted)| **counted)
                .map(|(run, _)| path_length(&run.points))
                .sum(),
            ..Marks::default()
        };
        self.lined_up(area, &mut marks);
        self.gaps(area, &counted, &mut marks);
        self.awkward_exits(&counted, &mut marks);
        marks
    }

    /// Whether `shape` is `run`'s own copper, or its net's.
    fn own(run: &Run, shape: &Shape) -> bool {
        shape.group == run.group || (run.net.is_some() && shape.net == run.net)
    }

    /// The first copper of another net met going `side` (a unit) from `at` on
    /// `run`, and the gap to it, no further than the neighbours' reach. By a
    /// neighbour's bend both its pieces can be as near: then it's the one that
    /// runs the way `run` does there.
    fn beside(&self, run: &Run, at: Pt, side: Pt) -> Option<(f64, &Shape)> {
        let far = at + side * (tuning::current().neat.gap_reach + run.half);
        let near = self.others(run, Rect::from_corners(at, far));
        self.beside_of(&near, run, at, side)
    }

    /// The copper of other nets near `area` on `run`'s layer.
    fn others(&self, run: &Run, area: Rect) -> Vec<&Shape> {
        let mut near = Vec::new();
        for s in self.index.near(layer_bit(run.layer), area) {
            let shape = &self.index.shapes[s];
            if !matches!(shape.item, Item::Keepout(_)) && !Self::own(run, shape) {
                near.push(shape);
            }
        }
        near
    }

    /// [`Self::beside`], of the copper in `near`: all there is that could be.
    fn beside_of<'s>(
        &self,
        near: &[&'s Shape],
        run: &Run,
        at: Pt,
        side: Pt,
    ) -> Option<(f64, &'s Shape)> {
        let far = at + side * (tuning::current().neat.gap_reach + run.half);
        // A hair more, so that rounding leaves nothing out.
        let line = Rect::from_corners(at, far).inset(1e-6);
        near.iter()
            .copied()
            .filter(|s| s.bounds.intersects(&line))
            .filter(|s| s.distance_to_segment(at, far) <= 0.0)
            .map(|s| ((s.distance_to_segment(at, at) - run.half).max(0.0), s))
            .min_by(|a, b| {
                let other_way = |s: &Shape| self.running(s, left_of(side)).is_none();
                if (a.0 - b.0).abs() < SAME {
                    other_way(a.1).cmp(&other_way(b.1))
                } else {
                    a.0.total_cmp(&b.0)
                }
            })
    }

    /// The piece of track `shape` is, when it runs the way of `along`: its
    /// ends.
    fn running(&self, shape: &Shape, along: Pt) -> Option<(Pt, Pt)> {
        let Item::Track { track, piece } = shape.item else {
            return None;
        };
        let points = &self.copper.tracks[track].points;
        let (a, b) = (points[piece], points[piece + 1]);
        ((b - a).unit().is_some_and(|way| same_line(way, along))).then_some((a, b))
    }

    /// Corners whose neighbour doesn't turn with them, and how out of line those
    /// are whose does.
    fn lined_up(&self, area: Option<Rect>, marks: &mut Marks) {
        let reach = tuning::current().neat.turn_reach;
        for (c, corner) in self.corners.iter().enumerate() {
            if area.is_some_and(|area| !area.contains(corner.at)) {
                continue;
            }
            let run = &self.runs[corner.run];
            for side in [1.0, -1.0] {
                // The neighbours on this side, before the bend and after it,
                // and how far each is from having its corner in line.
                let mut found: Vec<((usize, Option<usize>), f64)> = Vec::new();
                for (way, length, sign) in [
                    (corner.into, corner.before, -1.0),
                    (corner.out, corner.after, 1.0),
                ] {
                    let at = corner.at + way * (sign * BACK.min(length / 2.0));
                    let across = left_of(way) * side;
                    let Some((_, shape)) = self.beside(run, at, across) else {
                        continue;
                    };
                    let Some((a, _)) = self.running(shape, way) else {
                        continue;
                    };
                    let apart = (a - at).dot(across);
                    let off = self.off_line(c, apart * side, (shape.group, shape.net));
                    let who = (shape.group, shape.net);
                    match found.iter_mut().find(|(w, _)| *w == who) {
                        Some((_, least)) => *least = least.min(off),
                        None => found.push((who, off)),
                    }
                }
                for (_, off) in found {
                    if off.is_finite() {
                        marks.with += 1.0;
                        marks.off_line += off / reach;
                    } else {
                        marks.apart += 1.0;
                    }
                }
            }
        }
    }

    /// How far the nearest corner like corner `c`, of the net `whose`, is from
    /// where it would be in line with it, `left` to its left; infinite with
    /// none in reach.
    fn off_line(&self, c: usize, left: f64, whose: (usize, Option<usize>)) -> f64 {
        let reach = tuning::current().neat.turn_reach;
        let corner = &self.corners[c];
        let layer = self.runs[corner.run].layer.depth();
        // Where the two pieces, each moved `left` sideways, would meet.
        let sideways = left_of(corner.into) + left_of(corner.out);
        let open = (1.0 + corner.into.dot(corner.out)).max(0.1);
        let want = corner.at + sideways * (left / open);
        let (x, y) = square(want);
        let mut least = f64::INFINITY;
        for (i, j) in (x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j))) {
            for &o in self.filed.get(&(layer, i, j)).into_iter().flatten() {
                let other = &self.corners[o];
                let run = &self.runs[other.run];
                let theirs = run.group == whose.0 || (run.net.is_some() && run.net == whose.1);
                let alike = other.like(corner.into, corner.out);
                let off = other.at.distance(want);
                if theirs && alike && off <= reach {
                    least = least.min(off);
                }
            }
        }
        least
    }

    /// How much of `run`'s copper at `at`, going `along`, lies on that of a track
    /// on the same line on another layer: 1 where they overlap at all, then less,
    /// to none [`CLEAR`] apart.
    fn stacked(&self, run: &Run, at: Pt, along: Pt, over: &[usize]) -> f64 {
        over.iter()
            .map(|&s| &self.index.shapes[s])
            .filter(|s| self.running(s, along).is_some())
            .map(|s| (s.distance_to_segment(at, at) - run.half).max(0.0))
            .map(|gap| (1.0 - gap / CLEAR).max(0.0))
            .fold(0.0, f64::max)
    }

    /// Millimetres of track by what's beside it: with uneven gaps, along each
    /// piece with a track either side, or something else either side, by how
    /// unlike the two gaps are (those near the end of their reach count less);
    /// with no track beside it going the same way; and lying along one on
    /// another layer.
    fn gaps(&self, area: Option<Rect>, counted: &[bool], marks: &mut Marks) {
        let reach = tuning::current().neat.gap_reach;
        for (run, _) in self.runs.iter().zip(counted).filter(|(_, c)| **c) {
            for w in run.points.windows(2) {
                let (way, length) = (w[1] - w[0], w[0].distance(w[1]));
                let Some(along) = way.unit() else { continue };
                if area.is_some_and(|area| !area.intersects(&bounds(w).inset(SAME))) {
                    continue;
                }
                let across = left_of(along);
                let strip = bounds(w).inset(reach + run.half);
                let near = self.others(run, within(strip, area, reach + run.half));
                let steps = (length / STEP).ceil().max(1.0);
                let round = within(bounds(w).inset(run.half + CLEAR), area, run.half + CLEAR);
                let mut over = self.index.near(!layer_bit(run.layer), round);
                over.retain(|&s| {
                    let shape = &self.index.shapes[s];
                    matches!(shape.item, Item::Track { .. }) && !Self::own(run, shape)
                });
                for step in 0..steps as usize {
                    let at = w[0] + way * ((step as f64 + 0.5) / steps);
                    if area.is_some_and(|area| !area.contains(at)) {
                        continue;
                    }
                    let each = length / steps;
                    let sides = [across, -across].map(|side| self.beside_of(&near, run, at, side));
                    let company = (sides.iter().flatten())
                        .filter(|(_, s)| self.running(s, along).is_some())
                        .map(|(gap, _)| ((1.0 - gap / reach) / (1.0 - NEAR)).clamp(0.0, 1.0))
                        .fold(0.0, f64::max);
                    marks.alone += (1.0 - company) * each;
                    marks.stacked += self.stacked(run, at, along, &over) * each;
                    let [Some((l, left)), Some((r, right))] = sides else {
                        continue;
                    };
                    let track = |s: &Shape| matches!(s.item, Item::Track { .. });
                    let alike = match (track(left), track(right)) {
                        (true, true) => {
                            self.running(left, along).is_some()
                                && self.running(right, along).is_some()
                        }
                        (false, false) => true,
                        _ => false,
                    };
                    if alike && l + r > SAME {
                        let fades = 1.0 - (l.max(r) / reach).min(1.0);
                        marks.uneven += (l - r).abs() / (l + r) * fades * each;
                    }
                }
            }
        }
    }

    /// Marks for short pieces between bends, for turning back and forth more
    /// than once, and for a bend right by a pad.
    fn restless(&self, counted: &[bool]) -> f64 {
        let neat = &tuning::current().neat;
        let mut marks = 0.0;
        for pair in self
            .corners
            .windows(2)
            .filter(|p| p[0].run == p[1].run && counted[p[0].run])
        {
            marks += (1.0 - pair[0].after / neat.short).max(0.0);
        }
        let mut from = 0;
        while from < self.corners.len() {
            let run = self.corners[from].run;
            if !counted[run] {
                from += 1;
                continue;
            }
            let own = self.corners[from..].iter().take_while(|c| c.run == run);
            let turns: Vec<f64> = own.map(Corner::turn).collect();
            let back = turns.windows(2).filter(|t| t[0] * t[1] < 0.0).count();
            marks += 0.5 * back.saturating_sub(1) as f64;
            from += turns.len();
        }
        for corner in self.corners.iter().filter(|c| counted[c.run]) {
            let run = &self.runs[corner.run];
            let ends = [run.points[0], run.points[run.points.len() - 1]];
            let near = ends
                .iter()
                .filter_map(|&end| pad_at(self.copper, &self.index, run, end))
                .map(|pad| pad.distance_to_segment(corner.at, corner.at))
                .filter(|d| *d > SAME)
                .fold(f64::INFINITY, f64::min);
            marks += (1.0 - near / neat.pad_room).max(0.0);
        }
        marks
    }

    /// The ends on a pad, and how far each is from leaving along it (45° the
    /// most), or, for half a mark, out of the long side of a long one or by the
    /// very end of a side rather than its middle ([`off_middle`]). A round pad
    /// has no axis.
    fn awkward_exits(&self, counted: &[bool], marks: &mut Marks) {
        for (run, _) in self.runs.iter().zip(counted).filter(|(_, c)| **c) {
            let back = || run.points.iter().rev().copied().collect::<Vec<_>>();
            for points in [run.points.clone(), back()] {
                let Some(pad) = pad_at(self.copper, &self.index, run, points[0]) else {
                    continue;
                };
                let Some(corners) = pad.corners.filter(|_| pad.polygon.is_empty()) else {
                    continue;
                };
                let out = points.windows(2).find(|w| !pad.contains(w[1]));
                let Some((from, way)) = out.and_then(|w| Some((w[0], (w[1] - w[0]).unit()?)))
                else {
                    continue;
                };
                let (u, v) = (corners[1] - corners[0], corners[3] - corners[0]);
                let (long, short) = if u.length() >= v.length() {
                    (u, v)
                } else {
                    (v, u)
                };
                let Some(axis) = long.unit() else { continue };
                let (along, across) = (way.dot(axis).abs(), way.dot(left_of(axis)).abs());
                // 0 along either axis, 1 at 45° to both.
                let slant = along.min(across).atan2(along.max(across)) / FRAC_PI_4;
                let out_of_side = across > along && long.length() > 1.5 * short.length();
                marks.ends += 1.0;
                let off = off_middle(from - pad.center, way, (long, short));
                let half = (0.5 * off).max(if out_of_side { 0.5 } else { 0.0 });
                marks.awkward += slant.max(half);
            }
        }
    }
}

/// How far from the middle of a pad's side a track going `way` from `at` inside
/// it, as seen from its centre, crosses that side: 0 at the middle to 1 at
/// either end. 0 too on a side over [`WIDE`], which has room for a track
/// anywhere along it. `sides` are the pad's two, as long as they are.
fn off_middle(at: Pt, way: Pt, sides: (Pt, Pt)) -> f64 {
    // How far to the sides across `side`, and how far along those that is from
    // their middle, as a share of half their length.
    let crossed = |side: Pt, along: Pt| {
        let (out, along_it) = (side.unit()?, along.unit()?);
        let (going, half) = (way.dot(out), along.length() / 2.0);
        if going.abs() < 1e-9 || half < SAME {
            return None;
        }
        let far = (side.length() / 2.0 - at.dot(out) * going.signum()) / going.abs();
        let off = (at + way * far).dot(along_it).abs() / half;
        Some((far, if 2.0 * half > WIDE { 0.0 } else { off.min(1.0) }))
    };
    let (a, b) = (crossed(sides.0, sides.1), crossed(sides.1, sides.0));
    let first = a.into_iter().chain(b).min_by(|a, b| a.0.total_cmp(&b.0));
    first.map_or(0.0, |(_, off)| off)
}

impl Corner {
    /// Whether it turns as one `into` it and then `out` does, either way along.
    fn like(&self, into: Pt, out: Pt) -> bool {
        same_way(into, self.into) && same_way(out, self.out)
            || same_way(into, -self.out) && same_way(out, -self.into)
    }

    /// How far it turns, radians, to the left if over 0.
    fn turn(&self) -> f64 {
        turn(self.into, self.out)
    }
}

/// How far `a` turns to go the way of `b`, radians, to the left if over 0.
fn turn(a: Pt, b: Pt) -> f64 {
    cross(a, b).atan2(a.dot(b))
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

fn left_of(way: Pt) -> Pt {
    Pt::new(-way.y, way.x)
}

/// Whether two units are on one line, either way along it.
fn same_line(a: Pt, b: Pt) -> bool {
    cross(a, b).abs() < PARALLEL
}

fn same_way(a: Pt, b: Pt) -> bool {
    same_line(a, b) && a.dot(b) > 0.0
}

/// The square `at` is filed under.
fn square(at: Pt) -> (i64, i64) {
    let side = tuning::current().neat.turn_reach;
    ((at.x / side).floor() as i64, (at.y / side).floor() as i64)
}

/// The pad of `run`'s own that `at` is on.
fn pad_at<'a>(
    copper: &'a BoardCopper,
    index: &CopperIndex,
    run: &Run,
    at: Pt,
) -> Option<&'a PadSite> {
    index
        .near(layer_bit(run.layer), Rect::from_corners(at, at))
        .into_iter()
        .filter(|&s| Looked::own(run, &index.shapes[s]))
        .find_map(|s| match index.shapes[s].item {
            Item::Pad(p) => Some(&copper.pads[p]).filter(|p| !p.unplated && p.contains(at)),
            _ => None,
        })
}

/// `copper`'s tracks joined end to end where two meet and nothing else does:
/// not where three do, at a via or on a pad.
fn runs_of(copper: &BoardCopper, index: &CopperIndex) -> Vec<Run> {
    let um = |v: f64| (v / SAME).round() as i64;
    let nets = copper.net_of_group();
    // Every piece as its own track; what meets where, by layer and place.
    let mut pieces: Vec<(usize, Pt, Pt)> = Vec::new();
    let mut meet = Filed::default();
    let key = |t: usize, p: Pt| (copper.tracks[t].layer.depth(), um(p.x), um(p.y));
    for (t, track) in copper.tracks.iter().enumerate() {
        for (a, b) in track.segments() {
            if key(t, a) == key(t, b) {
                continue;
            }
            for p in [a, b] {
                meet.entry(key(t, p)).or_default().push(pieces.len());
            }
            pieces.push((t, a, b));
        }
    }
    let run_of = |t: usize| {
        let group = copper.group[copper.track_base() + t];
        Run {
            layer: copper.tracks[t].layer,
            half: copper.tracks[t].width / 2.0,
            group,
            net: nets.get(&group).copied(),
            points: Vec::new(),
        }
    };
    let on_via = |t: usize, p: Pt| {
        let bit = layer_bit(copper.tracks[t].layer);
        index
            .near(bit, Rect::from_corners(p, p))
            .into_iter()
            .map(|s| &index.shapes[s])
            .any(|s| matches!(s.item, Item::Via(_)) && s.distance_to_segment(p, p) <= 0.0)
    };
    // The piece `from` runs on into at `p`, if it's just a bend there.
    let next = |from: usize, p: Pt, used: &[bool]| {
        let t = pieces[from].0;
        let [a, b] = meet[&key(t, p)][..] else {
            return None;
        };
        let other = if a == from { b } else { a };
        let run = run_of(t);
        let goes_on = !used[other] && !on_via(t, p) && pad_at(copper, index, &run, p).is_none();
        goes_on.then_some(other)
    };
    let mut used = vec![false; pieces.len()];
    let mut runs = Vec::new();
    for first in 0..pieces.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let (t, a, b) = pieces[first];
        // On from its far end, then back from its near one.
        let mut ends = [vec![b], vec![a]];
        for end in &mut ends {
            let mut at = first;
            while let Some(on) = next(at, end[end.len() - 1], &used) {
                used[on] = true;
                let (t, a, b) = pieces[on];
                let here = key(t, end[end.len() - 1]);
                end.push(if key(t, a) == here { b } else { a });
                at = on;
            }
        }
        let [on, mut points] = ends;
        points.reverse();
        points.extend(on);
        let run = run_of(t);
        runs.push(Run {
            points: without_arcs(&straight_joined(&points)),
            ..run
        });
    }
    runs
}

/// `points` without those it goes straight on at.
fn straight_joined(points: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for &p in points {
        while let [.., a, b] = out[..] {
            let on = (b - a).unit().zip((p - b).unit());
            if on.is_some_and(|(u, v)| turn(u, v).abs() >= STRAIGHT / 2.0) {
                break;
            }
            out.pop();
        }
        out.push(p);
    }
    out
}

/// `points` with each corner that's rounded, or cut off, as the one bend it
/// stands for.
fn without_arcs(points: &[Pt]) -> Vec<Pt> {
    let n = points.len();
    if n < 4 {
        return points.to_vec();
    }
    let way = |i: usize| (points[i + 1] - points[i]).unit().unwrap_or(Pt::ORIGIN);
    let bend = |i: usize| turn(way(i - 1), way(i));
    // Whether the bends at `i` and the next are of one corner.
    let one = |i: usize| {
        let (a, b, apart) = (bend(i), bend(i + 1), points[i].distance(points[i + 1]));
        let gentle = a.abs().max(b.abs()) < ARC.0;
        a * b > 0.0 && apart < if gentle { ARC.1 } else { CUT_OFF }
    };
    let mut out = vec![points[0]];
    let mut i = 1;
    while i + 1 < n {
        let mut j = i;
        let mut turned = bend(i).abs();
        while j + 2 < n && one(j) && turned + bend(j + 1).abs() <= CORNER {
            j += 1;
            turned += bend(j).abs();
        }
        let corner = (j > i)
            .then(|| meeting(points[i], way(i - 1), points[j], way(j)))
            .flatten();
        match corner {
            Some(corner) => out.push(corner),
            None => out.extend(&points[i..=j]),
        }
        i = j + 1;
    }
    out.push(points[n - 1]);
    out
}

/// Where a line on from `a` going `u` meets one back from `b` going `v`.
fn meeting(a: Pt, u: Pt, b: Pt, v: Pt) -> Option<Pt> {
    let across = cross(u, v);
    if across.abs() < 1e-6 {
        return None;
    }
    let (on, back) = (cross(b - a, v) / across, cross(b - a, u) / across);
    // An arc past a half turn has no corner.
    (on >= 0.0 && back <= 0.0).then(|| a + u * on)
}

/// The bends in `run`.
fn corners_of(r: usize, run: &Run) -> Vec<Corner> {
    let corner = |w: &[Pt]| {
        let (into, out) = ((w[1] - w[0]).unit()?, (w[2] - w[1]).unit()?);
        (turn(into, out).abs() >= STRAIGHT).then(|| Corner {
            at: w[1],
            into,
            out,
            before: w[0].distance(w[1]),
            after: w[1].distance(w[2]),
            run: r,
        })
    };
    run.points.windows(3).filter_map(corner).collect()
}

#[cfg(test)]
mod tests;
