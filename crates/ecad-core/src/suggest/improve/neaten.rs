//! Neater ways for a board's routes that cost nothing ([`neatened`], N2 of
//! `docs/neat_plan.md`): a piece slid along between two that run the same
//! way, or a bend turned the other way round. The last thing done to what a
//! run hands over, after its spare copper and needless turns are gone.
//!
//! Each piece is tried in a few places: in line with a neighbour's corner,
//! the middle of its play and either end. The best is taken when the board's
//! neatness ([`crate::neat`]) is better for it, worked out only round what
//! moves. Then the tracks near it are looked at again, until none can be
//! better or `neat.rounds` are up.
//!
//! No route gets longer or bends more. No track ends up nearer to another
//! net's copper than the nearest it was, but for room past `neat.room`. What
//! joined a track part way along still does.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::play::{flipped, places, slid, SAME_LENGTH};
use super::turns::by_halves;
use super::whole::board_of;
use crate::band::Style;
use crate::board::Track;
use crate::board_copper::BoardCopper;
use crate::copper_index::{CopperIndex, Item, Shape};
use crate::footprint::Footprint;
use crate::geometry::{path_length, Pt, Rect};
use crate::laid::record_again;
use crate::model::Drawing;
use crate::neat::{bounds, in_line_with, marks, reach, Marks};
use crate::route::{Router, Start};
use crate::suggest::cost::bends;
use crate::tuning;

/// The least the board's neatness has to gain for a move to be made.
const LEAST: f64 = 1e-6;
/// Copper this near touches, millimetres: rounding only.
const TOUCHES: f64 = 1e-6;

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
    let board = board_of(drawing)?;
    let routes: Vec<Vec<Uuid>> = board
        .routes
        .iter()
        .filter(|r| r.style == Style::Diagonal && r.tracks.iter().all(|t| may.contains(t)))
        .map(|r| r.tracks.clone())
        .collect();
    let mut neaten = Neaten::new(drawing, footprints, routes)?;
    neaten.run();
    let moved = neaten.moved;
    if moved.is_empty() {
        return None;
    }
    let ids = board.routes.iter();
    let ids: Vec<Uuid> = ids
        .filter(|r| r.tracks.iter().any(|t| moved.contains_key(t)))
        .map(|r| r.id)
        .collect();
    let neatness = |d: &Drawing| {
        marks(&BoardCopper::new(d, footprints), None)
            .neatness()
            .sum()
    };
    let was = neatness(drawing);
    // Some of the moves without the others can be less neat.
    by_halves(
        drawing,
        ids,
        &mut |now, ids| with(now, footprints, ids, &moved),
        ok,
    )
    .filter(|next| neatness(next) < was)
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

    fn run(&mut self) {
        // What to look at: at first everything, then what's near a move.
        let mut look: Vec<bool> = vec![true; self.router.copper().tracks.len()];
        for _ in 0..tuning::current().neat.rounds {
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
            let was = marks(&round.copper, Some(area));
            let now = self.marks.neatness().sum();
            let given = track.points.clone();
            let mut best: Option<(f64, Vec<Pt>, Marks)> = None;
            for points in tries {
                round.copper.tracks[round.at].points.clone_from(&points);
                let after = self.marks.changed(&was, &marks(&round.copper, Some(area)));
                let sum = after.neatness().sum();
                if sum < best.as_ref().map_or(now - LEAST, |b| b.0) {
                    best = Some((sum, points, after));
                }
            }
            let track = &mut round.copper.tracks[round.at];
            let Some((_, points, after)) = best else {
                track.points = given;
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
        tries.retain(|points| self.as_good(r, t, points));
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
        let track = &round.copper.tracks[round.at];
        let (half, from, way) = (track.width / 2.0, points[0], &points[1..]);
        let to = points[points.len() - 1];
        let clear = self
            .router
            .in_the_way(round.start, track.layer, half, from, way, to)
            .is_none()
            && self.router.clear_of_edge(half, from, way);
        if !clear {
            return false;
        }
        let gap = |shape: &Shape, points: &[Pt]| gap(shape, points, half);
        let near = |points: &[Pt]| {
            let room = tuning::current().neat.room + half;
            round.others.near(
                crate::board_copper::layer_bit(track.layer),
                bounds(points).inset(room),
            )
        };
        let tighter = near(points).into_iter().any(|s| {
            let shape = &round.others.shapes[s];
            let theirs = match shape.item {
                _ if round.start.owns(shape) => return false,
                Item::Keepout(_) => return false,
                Item::Track { track, .. } => self.room[round.others_which(track)],
                _ => 0.0,
            };
            gap(shape, points) < self.room[t].max(theirs) - TOUCHES
        });
        !tighter
            && near(&track.points).into_iter().all(|s| {
                let shape = &round.others.shapes[s];
                !round.start.owns(shape)
                    || gap(shape, &track.points) > TOUCHES
                    || gap(shape, points) <= TOUCHES
            })
    }

    /// The copper round track `t`: all that the marks it can change are worked
    /// out from, and its own net's.
    fn round(&self, t: usize) -> Round {
        let all = self.router.copper();
        let (track_base, via_base) = (all.track_base(), all.track_base() + all.tracks.len());
        let area = bounds(&all.tracks[t].points).inset(2.0 * reach());
        let start = self.router.start_of(track_base + t);
        let own = all.group[track_base + t];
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
        for (p, pad) in all.pads.iter().enumerate() {
            let half = pad.size.0.hypot(pad.size.1) / 2.0 + pad.radius;
            let near = Rect::from_corners(pad.center, pad.center).inset(half);
            if all.group[p] == own || area.intersects(&near) {
                copper.pads.push(pad.clone());
                copper.group.push(all.group[p]);
            }
        }
        let (mut at, mut which) = (0, Vec::new());
        for (i, track) in all.tracks.iter().enumerate() {
            let group = all.group[track_base + i];
            let half = track.width / 2.0;
            let near =
                !track.points.is_empty() && area.intersects(&bounds(&track.points).inset(half));
            if group == own || near {
                if i == t {
                    at = which.len();
                }
                which.push(i);
                copper.tracks.push(track.clone());
                copper.group.push(group);
            }
        }
        for (v, via) in all.vias.iter().enumerate() {
            let group = all.group[via_base + v];
            let near = Rect::from_corners(via.at, via.at).inset(via.diameter / 2.0);
            if group == own || area.intersects(&near) {
                copper.vias.push(via.clone());
                copper.via_nets.push(all.via_nets[v]);
                copper.group.push(group);
            }
        }
        let mut others = copper.clone();
        others.tracks.remove(at);
        others.group.remove(others.track_base() + at);
        Round {
            others: CopperIndex::new(&others, 0.0),
            copper,
            at,
            which,
            start,
        }
    }
}

impl Round {
    /// Which of the board's tracks is track `n` of the others.
    fn others_which(&self, n: usize) -> usize {
        self.which[if n < self.at { n } else { n + 1 }]
    }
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
        .near(
            crate::board_copper::layer_bit(track.layer),
            bounds(points).inset(room + half),
        )
        .into_iter()
        .map(|s| &index.shapes[s])
        .filter(|s| !start.owns(s) && !matches!(s.item, Item::Keepout(_)))
        .map(|s| gap(s, points, half))
        .fold(room, f64::min)
}

#[cfg(test)]
mod tests;
