//! Neater ways for a board's routes that cost nothing ([`neatened`],
//! N2 in `docs/roadmap.md`): a piece slid along between two that run the same
//! way, or a bend turned the other way round. The last thing done to what a
//! run hands over, after its spare copper and needless turns are gone.
//!
//! Each piece is tried in a few places: in line with a neighbour's corner,
//! the middle of its play and either end. The best is taken when the board's
//! neatness ([`crate::neat`]) is better for it, worked out only round what
//! moves. Then the tracks near it are looked at again, until none can be
//! better or `neat.rounds` are up.
//!
//! No route gets longer, or bends more for these. No track ends up nearer to another
//! net's copper than the nearest it was, but for room past `neat.room`. What
//! joined a track part way along still does.
//!
//! Then tracks are made to leave their pads square ([`exits`]), for a bend more
//! each, and what's near them is gone over again.
//!
//! No move makes a track that leaves its pad square leave it on a slant, or
//! gives one a small dip.
//!
//! [`bundle`] goes further, and is only done when asked for: routes laid again
//! to run together, for a little more length.

mod bundle;
mod exits;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::play::{flipped, places, slid, SAME_LENGTH};
use super::turns::by_halves;
use super::whole::board_of;
use crate::band::Style;
use crate::board::Track;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::copper_index::{CopperIndex, Item, Shape};
use crate::footprint::Footprint;
use crate::geometry::{path_length, Pt, Rect};
use crate::laid::record_again;
use crate::model::Drawing;
use crate::neat::{bounds, in_line_with, marks, reach, Marks};
use crate::route::{Router, Start};
use crate::suggest::cost::bends;
use crate::tuning;
pub(super) use bundle::bundled;

/// The least the board's neatness has to gain for a move to be made.
const LEAST: f64 = 1e-6;
/// Copper this near touches, millimetres: rounding only.
const TOUCHES: f64 = 1e-6;
/// Room less than this narrower is as much, millimetres.
const SAME_ROOM: f64 = 1e-4;
/// The most times the tracks near what [`bundle`] changed are gone over.
const ROUNDS_NEAR: usize = 2;

/// The board in `drawing` with the routes made of `may` lying more neatly,
/// where `ok` says it's no worse. `None` when nothing changed.
pub(super) fn neatened(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    may: &HashSet<Uuid>,
    ok: &mut dyn FnMut(&Drawing) -> bool,
) -> Option<Drawing> {
    if tuning::current().neat.rounds == 0 {
        return None;
    }
    let routes = movable(drawing, may);
    let mut neaten = Neaten::new(drawing, footprints, routes)?;
    let room = neaten.rooms();
    neaten.run(None);
    let squared = neaten.square_exits(&mut 0.0);
    neaten.run(Some(&squared));
    let next = put_on(drawing, footprints, &neaten.moved, &room, ok)?;
    let neatness = |d: &Drawing| {
        marks(&BoardCopper::new(d, footprints), None)
            .neatness()
            .sum()
    };
    // Some of the moves without the others can be less neat.
    (neatness(&next) < neatness(drawing)).then_some(next)
}

/// The tracks of each route on `drawing` made of `may`, 45° ones only.
fn movable(drawing: &Drawing, may: &HashSet<Uuid>) -> Vec<Vec<Uuid>> {
    let routes = board_of(drawing).map_or(&[][..], |board| &board.routes);
    routes
        .iter()
        .filter(|r| r.style == Style::Diagonal && r.tracks.iter().all(|t| may.contains(t)))
        .map(|r| r.tracks.clone())
        .collect()
}

/// `drawing` with its tracks where `moved` has them, but for the routes `ok`
/// won't have. Moves are worked out one on top of another, so some without
/// the others can leave a track tighter than its `room`: those are refused
/// too.
fn put_on(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    moved: &HashMap<Uuid, Vec<Pt>>,
    room: &HashMap<Uuid, f64>,
    ok: &mut dyn FnMut(&Drawing) -> bool,
) -> Option<Drawing> {
    let routes = board_of(drawing)?.routes.iter();
    let ids: Vec<Uuid> = routes
        .filter(|r| r.tracks.iter().any(|t| moved.contains_key(t)))
        .map(|r| r.id)
        .collect();
    let all = ids.len();
    let some = Cell::new(false);
    by_halves(
        drawing,
        ids,
        &mut |now, ids| {
            some.set(ids.len() < all);
            with(now, footprints, ids, moved)
        },
        &mut |next| (!some.get() || has_room(next, footprints, room)) && ok(next),
    )
}

/// Whether no track on `drawing` is nearer another net's copper than `room`
/// says it was.
fn has_room(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    room: &HashMap<Uuid, f64>,
) -> bool {
    Neaten::new(drawing, footprints, Vec::new()).is_some_and(|n| {
        let is = n.rooms();
        is.iter()
            .all(|(id, is)| room.get(id).is_none_or(|was| *is >= was - SAME_ROOM))
    })
}

/// `drawing` with the tracks of routes `ids` where `moved` has them.
fn with(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    ids: &[Uuid],
    moved: &HashMap<Uuid, Vec<Pt>>,
) -> Option<Drawing> {
    let mut out = drawing.clone();
    let page = drawing.board_page_index()?;
    let board = out.pages[page].board.as_mut()?;
    let ids: HashSet<&Uuid> = ids.iter().collect();
    let theirs = board.routes.iter().filter(|r| ids.contains(&r.id));
    let theirs: HashSet<Uuid> = theirs.flat_map(|r| r.tracks.iter().copied()).collect();
    let mut changed = Vec::new();
    for track in board.tracks.iter_mut().filter(|t| theirs.contains(&t.id)) {
        if let Some(points) = moved.get(&track.id) {
            track.points.clone_from(points);
            changed.push(track.clone());
        }
    }
    let mut router = Router::new(drawing, footprints)?;
    router.shift(&changed, &[]);
    let changed: HashSet<Uuid> = changed.iter().map(|t| t.id).collect();
    for route in &mut board.routes {
        if route.tracks.iter().any(|t| changed.contains(t)) {
            *route = record_again(&router, route, &board.tracks, &board.vias);
        }
    }
    (!changed.is_empty()).then_some(out)
}

/// A pass over a board's routes.
struct Neaten {
    router: Router,
    /// The tracks of each route that may move, by index in the copper.
    routes: Vec<Vec<usize>>,
    /// Each track's smallest gap to another net as it was given, no more than
    /// `neat.room`: it may not get less.
    room: Vec<f64>,
    /// The whole board's marks as it is now.
    marks: Marks,
    moved: HashMap<Uuid, Vec<Pt>>,
}

/// The copper round a track, for trying it elsewhere.
struct Round {
    /// All of it, the track among it, at `at`.
    copper: BoardCopper,
    at: usize,
    /// For each of its tracks, which of the board's it is.
    which: Vec<usize>,
    /// All but the track.
    others: CopperIndex,
    start: Start,
}

impl Neaten {
    fn new(
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        routes: Vec<Vec<Uuid>>,
    ) -> Option<Self> {
        let router = Router::new(drawing, footprints)?;
        let copper = router.copper();
        let at: HashMap<Uuid, usize> = copper
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, i))
            .collect();
        let routes = routes
            .iter()
            .map(|r| r.iter().filter_map(|id| at.get(id).copied()).collect())
            .collect();
        let index = CopperIndex::new(copper, 0.0);
        let room = (0..copper.tracks.len())
            .map(|t| {
                let start = router.start_of(copper.track_base() + t);
                let track = &copper.tracks[t];
                nearest(&index, start, track, &track.points)
            })
            .collect();
        Some(Self {
            routes,
            room,
            marks: marks(copper, None),
            moved: HashMap::new(),
            router,
        })
    }

    /// Each track's [`Self::room`], by id.
    fn rooms(&self) -> HashMap<Uuid, f64> {
        let tracks = self.router.copper().tracks.iter();
        tracks
            .map(|t| t.id)
            .zip(self.room.iter().copied())
            .collect()
    }

    /// Move what's neater moved: every track, or those that come into one of
    /// `only`.
    fn run(&mut self, only: Option<&[Rect]>) {
        // What to look at: at first everything, then what's near a move.
        let near = |track: &Track| only.is_none_or(|only| comes_near(&track.points, 0.0, only));
        let mut look: Vec<bool> = self.router.copper().tracks.iter().map(near).collect();
        let rounds = tuning::current().neat.rounds;
        for _ in 0..only.map_or(rounds, |_| ROUNDS_NEAR) {
            let mut again = vec![false; look.len()];
            let mut any = false;
            for r in 0..self.routes.len() {
                for n in 0..self.routes[r].len() {
                    let t = self.routes[r][n];
                    if !look[t] {
                        continue;
                    }
                    if let Some(area) = self.better(r, t) {
                        any = true;
                        let tracks = self.router.copper().tracks.iter();
                        for (i, track) in tracks.enumerate() {
                            again[i] |= area.intersects(&bounds(&track.points));
                        }
                    }
                }
            }
            if !any {
                break;
            }
            look = again;
        }
    }

    /// Track `t` of route `r` put where the board is neatest, a piece at a
    /// time: the area whose marks that can change; `None` when it stays.
    fn better(&mut self, r: usize, t: usize) -> Option<Rect> {
        let corners = self.router.copper().tracks[t].points.len();
        if corners < 3 {
            return None;
        }
        let mut round = self.round(t);
        let mut changed: Option<Rect> = None;
        for i in 1..corners - 1 {
            let track = &round.copper.tracks[round.at];
            let tries = self.tries(r, t, &round, i);
            if tries.is_empty() {
                continue;
            }
            // All that can move from corner `i`: it, the next, and the pieces
            // either side.
            let to = (i + 2).min(corners - 1);
            let area = bounds(&track.points[i - 1..=to]).inset(reach());
            // Only what a mark in the area is worked out from.
            let mut local = copper_near(&round.copper, area.inset(reach()), None).0;
            let Some(at) = local.tracks.iter().position(|x| x.id == track.id) else {
                continue;
            };
            let was = marks(&local, Some(area));
            let now = self.marks.neatness().sum();
            let mut best: Option<(f64, Vec<Pt>, Marks)> = None;
            for points in tries {
                local.tracks[at].points.clone_from(&points);
                let after = self.marks.changed(&was, &marks(&local, Some(area)));
                let sum = after.neatness().sum();
                if sum < best.as_ref().map_or(now - LEAST, |b| b.0) {
                    best = Some((sum, points, after));
                }
            }
            let track = &mut round.copper.tracks[round.at];
            let Some((_, points, after)) = best else {
                continue;
            };
            track.points.clone_from(&points);
            self.marks = after;
            self.router.shift(std::slice::from_ref(track), &[]);
            self.moved.insert(track.id, points);
            changed = Some(changed.map_or(area, |all| all.union(area)));
        }
        changed
    }

    /// Where else track `t` could lie by a move at corner `i`: all as good but
    /// for their looks.
    fn tries(&self, r: usize, t: usize, round: &Round, i: usize) -> Vec<Vec<Pt>> {
        let track = &round.copper.tracks[round.at];
        let given = &track.points;
        let fits = |points: &[Pt]| self.fits(t, round, points);
        let mut tries: Vec<Vec<Pt>> = flipped(given, i, &fits).into_iter().collect();
        if i + 2 < given.len() {
            // In line with a neighbour's corner, at either end of the piece.
            let in_line = || {
                let way = |j: usize| (given[j + 1] - given[j]).unit();
                let (Some(into), Some(on), Some(out)) = (way(i - 1), way(i), way(i + 1)) else {
                    return Vec::new();
                };
                let mut found = in_line_with(&round.copper, round.at, (given[i], into, on));
                // Along the piece out of the second, which runs as the first.
                let back = in_line_with(&round.copper, round.at, (given[i + 1], -out, -on));
                found.extend(back.into_iter().map(|by| -by));
                found
            };
            let slides = places(given, i, &fits, in_line);
            tries.extend(slides.into_iter().map(|by| slid(given, i, by)));
        }
        tries.retain(|points| self.as_good(r, t, points) && !round.spoils(points));
        tries
    }

    /// Whether route `r` with track `t` at `points` is no longer, bends no more
    /// and no more sharply, as its score has it.
    fn as_good(&self, r: usize, t: usize, points: &[Pt]) -> bool {
        let tracks = &self.router.copper().tracks;
        let mut own: Vec<Track> = self.routes[r].iter().map(|&i| tracks[i].clone()).collect();
        let was = bends(&own);
        if let Some(n) = self.routes[r].iter().position(|&i| i == t) {
            own[n].points = points.to_vec();
        }
        let now = bends(&own);
        now.0 <= was.0
            && now.1 <= was.1
            && path_length(points) <= path_length(&tracks[t].points) + SAME_LENGTH
    }

    /// Whether track `t` may lie at `points`: clear of what's there and the
    /// board's edge, no track the tighter for it, and still joined to all of
    /// its net it was.
    fn fits(&self, t: usize, round: &Round, points: &[Pt]) -> bool {
        let to = points[points.len() - 1];
        self.clear(t, round, points, to) && round.still_joined(points)
    }

    /// Whether track `t`, which ends at `to`, may lie at `points`, some or all
    /// of its way: clear of what's there and the board's edge, and no track the
    /// tighter for it.
    fn clear(&self, t: usize, round: &Round, points: &[Pt], to: Pt) -> bool {
        let track = &round.copper.tracks[round.at];
        let (half, from, way) = (track.width / 2.0, points[0], &points[1..]);
        let blocked = self
            .router
            .in_the_way(round.start, track.layer, half, from, way, to)
            .is_some()
            || !self.router.clear_of_edge(half, from, way);
        if blocked {
            return false;
        }
        let tighter = round.near(points).into_iter().any(|s| {
            let shape = &round.others.shapes[s];
            let theirs = match shape.item {
                _ if round.start.owns(shape) => return false,
                Item::Keepout(_) => return false,
                Item::Track { track, .. } => self.room[round.others_which(track)],
                _ => 0.0,
            };
            gap(shape, points, half) < self.room[t].max(theirs) - TOUCHES
        });
        !tighter
    }

    /// The copper round track `t`: all that the marks it can change are worked
    /// out from, and its own net's.
    fn round(&self, t: usize) -> Round {
        self.round_in(t, 0.0)
    }

    /// [`Self::round`], and `more` millimetres further out.
    fn round_in(&self, t: usize, more: f64) -> Round {
        let all = self.router.copper();
        let area = bounds(&all.tracks[t].points).inset(2.0 * reach() + more);
        let own = all.group[all.track_base() + t];
        let (copper, which) = copper_near(all, area, Some(own));
        let at = which.iter().position(|&i| i == t).unwrap_or(0);
        let mut others = copper.clone();
        others.tracks.remove(at);
        others.group.remove(others.track_base() + at);
        Round {
            others: CopperIndex::new(&others, 0.0),
            copper,
            at,
            which,
            start: self.router.start_of(all.track_base() + t),
        }
    }
}

impl Round {
    /// Which of the board's tracks is track `n` of the others.
    fn others_which(&self, n: usize) -> usize {
        self.which[if n < self.at { n } else { n + 1 }]
    }

    /// The others' shapes that could be too near the track at `points`.
    fn near(&self, points: &[Pt]) -> Vec<usize> {
        let track = &self.copper.tracks[self.at];
        let room = tuning::current().neat.room + track.width / 2.0;
        let area = bounds(points).inset(room);
        self.others.near(layer_bit(track.layer), area)
    }

    /// Whether the track at `points` still touches all of its net it does now.
    fn still_joined(&self, points: &[Pt]) -> bool {
        let track = &self.copper.tracks[self.at];
        let half = track.width / 2.0;
        self.near(&track.points).into_iter().all(|s| {
            let shape = &self.others.shapes[s];
            !self.start.owns(shape)
                || gap(shape, &track.points, half) > TOUCHES
                || gap(shape, points, half) <= TOUCHES
        })
    }
}

/// The copper of `all` in `area`, and all that's joined to group `own`; and
/// which of its tracks those are.
fn copper_near(all: &BoardCopper, area: Rect, own: Option<usize>) -> (BoardCopper, Vec<usize>) {
    let (track_base, via_base) = (all.track_base(), all.track_base() + all.tracks.len());
    let mut copper = BoardCopper {
        pads: Vec::new(),
        tracks: Vec::new(),
        vias: Vec::new(),
        via_nets: Vec::new(),
        zone_nets: Vec::new(),
        group: Vec::new(),
        keepouts: Vec::new(),
        vias_in_pads: all.vias_in_pads,
    };
    let mut which = Vec::new();
    let keeps = |i: usize, at: Rect| own == Some(all.group[i]) || area.intersects(&at);
    for (p, pad) in all.pads.iter().enumerate() {
        let half = pad.size.0.hypot(pad.size.1) / 2.0 + pad.radius;
        if keeps(p, Rect::from_corners(pad.center, pad.center).inset(half)) {
            copper.pads.push(pad.clone());
            copper.group.push(all.group[p]);
        }
    }
    for (t, track) in all.tracks.iter().enumerate() {
        let at = || bounds(&track.points).inset(track.width / 2.0);
        if !track.points.is_empty() && keeps(track_base + t, at()) {
            which.push(t);
            copper.tracks.push(track.clone());
            copper.group.push(all.group[track_base + t]);
        }
    }
    for (v, via) in all.vias.iter().enumerate() {
        let at = Rect::from_corners(via.at, via.at).inset(via.diameter / 2.0);
        if keeps(via_base + v, at) {
            copper.vias.push(via.clone());
            copper.via_nets.push(all.via_nets[v]);
            copper.group.push(all.group[via_base + v]);
        }
    }
    (copper, which)
}

/// A box round each piece of `points`, `by` bigger.
fn boxes(points: &[Pt], by: f64) -> impl Iterator<Item = Rect> + '_ {
    points.windows(2).map(move |w| bounds(w).inset(by))
}

/// Whether a piece of `points` comes within `by` of any of `areas`.
fn comes_near(points: &[Pt], by: f64, areas: &[Rect]) -> bool {
    boxes(points, by).any(|b| areas.iter().any(|a| a.intersects(&b)))
}

/// The gap from `shape` to a track `half` either side of `points`; 0 when they
/// touch.
fn gap(shape: &Shape, points: &[Pt], half: f64) -> f64 {
    points
        .windows(2)
        .map(|w| (shape.distance_to_segment(w[0], w[1]) - half).max(0.0))
        .fold(f64::INFINITY, f64::min)
}

/// The smallest gap from `track`, started on `start`, at `points` to another
/// net's copper, no more than `neat.room`.
fn nearest(index: &CopperIndex, start: Start, track: &Track, points: &[Pt]) -> f64 {
    let room = tuning::current().neat.room;
    if points.is_empty() {
        return room;
    }
    let half = track.width / 2.0;
    index
        .near(layer_bit(track.layer), bounds(points).inset(room + half))
        .into_iter()
        .map(|s| &index.shapes[s])
        .filter(|s| !start.owns(s) && !matches!(s.item, Item::Keepout(_)))
        .map(|s| gap(s, points, half))
        .fold(room, f64::min)
}
