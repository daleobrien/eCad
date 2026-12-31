//! Push and shove (R16): other nets' copper pushed aside to make room for
//! new copper, by the router's rules. Any track or via may move, however
//! it was placed (laid by the router, drawn by hand, a via placed with V),
//! except a via in a pad and copper that other copper meets away from its
//! ends; pads, holes and keep-outs never move. A track is walked round the
//! room the copper pushing it needs and tidied; a via moves straight away
//! and the tracks ending on it follow. What a pushed piece runs into is
//! pushed in turn, at most [`SHOVE_DEPTH`] deep, and nothing moves more
//! than [`SHOVE_MOST`]. Moved copper of a laid route has its record made
//! again, so it still re-flows and can be pushed again; copper with no
//! record just moves. [`check_shove`] runs Design Check before and after,
//! for what the router can't see, and checks no pads come apart.

mod hull;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet, VecDeque};

use uuid::Uuid;

use crate::band::{finish, tighten, Style};
use crate::board::{Board, CopperLayer, Track, Via};
use crate::board_copper::{layer_bit, BoardCopper};
use crate::copper_index::{Clash, Item, Shape};
use crate::footprint::Footprint;
use crate::geometry::{polygon_contains, segment_distance};
use crate::geometry::{Geometry, Pt};
use crate::laid::{record_again, LaidRoute, Laying, Reflowed};
use crate::model::Drawing;
use crate::request::Why;
use crate::route::{bends, Router, Start};
use hull::{room, walk_round, Walk};

/// The deepest push: what the new track moves is 1 deep, what that moves
/// 2, then 3.
pub const SHOVE_DEPTH: usize = 3;
/// The furthest a track's corner or a via may end up from where it was,
/// millimetres.
pub const SHOVE_MOST: f64 = 2.0;
/// The most pushes in one shove, all copper together.
const SHOVE_MOVES: usize = 32;
/// Room left beyond the rule, millimetres, so a pushed piece isn't a
/// rounding error from a clash.
const ROOM: f64 = 0.01;
/// How near a track's end must be to a via's centre to be on it,
/// millimetres.
const ON: f64 = 0.001;

/// Other nets' copper pushed aside to make room for a new track: what
/// moved, as it is once pushed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shoved {
    /// Tracks pushed, each with its id, layer and width as before and new
    /// corners.
    pub tracks: Vec<Track>,
    /// Vias pushed, each with its id, size and span as before.
    pub vias: Vec<Via>,
    /// The records of the laid routes they belong to, made again for the
    /// new copper (same id), so they still re-flow and can be pushed again.
    pub routes: Vec<LaidRoute>,
    /// How deep the pushing went (0 when nothing moved).
    pub depth: usize,
    /// The furthest anything moved, millimetres.
    pub most: f64,
}

impl Shoved {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.vias.is_empty()
    }

    /// In a few words: "Pushes a track aside", "Pushes 2 tracks and a via
    /// aside".
    pub fn note(&self) -> String {
        let count = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("a {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let what: Vec<String> = [
            count(self.tracks.len(), "track"),
            count(self.vias.len(), "via"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if what.is_empty() {
            return String::new();
        }
        format!("Pushes {} aside", what.join(" and "))
    }

    /// Each moved route as a route laid again, to draw as a ghost over
    /// `board` (its old copper fades): the old record, and a laying of all
    /// its tracks and vias as they'd be (moved ones replaced) with the new
    /// record. Moved copper in no route comes last, as one more: a record
    /// made up for it alone (never put on the board), and its copper.
    pub fn ghosts(&self, board: &Board) -> Vec<Reflowed> {
        let in_route = |id: &Uuid| {
            self.routes
                .iter()
                .any(|r| r.tracks.contains(id) || r.vias.contains(id))
        };
        let tracks: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| !in_route(&t.id))
            .cloned()
            .collect();
        let vias: Vec<Via> = self
            .vias
            .iter()
            .filter(|v| !in_route(&v.id))
            .cloned()
            .collect();
        let loose = (!tracks.is_empty() || !vias.is_empty()).then(|| {
            let old = LaidRoute {
                id: Uuid::nil(),
                style: Style::Diagonal,
                width: tracks.first().map_or(0.0, |t| t.width),
                from: Pt::ORIGIN,
                from_pad: None,
                to: Pt::ORIGIN,
                to_pad: None,
                legs: Vec::new(),
                tracks: tracks.iter().map(|t| t.id).collect(),
                vias: vias.iter().map(|v| v.id).collect(),
                fingerprint: 0,
                extra: Default::default(),
            };
            Reflowed {
                laying: Laying {
                    tracks,
                    vias,
                    route: old.clone(),
                    more: Vec::new(),
                    shoved: Shoved::default(),
                },
                old,
                kept: true,
            }
        });
        self.routes
            .iter()
            .filter_map(|route| {
                let old = board.routes.iter().find(|r| r.id == route.id)?;
                let tracks = route
                    .tracks
                    .iter()
                    .filter_map(|id| {
                        self.tracks
                            .iter()
                            .chain(&board.tracks)
                            .find(|t| t.id == *id)
                            .cloned()
                    })
                    .collect();
                let vias = route
                    .vias
                    .iter()
                    .filter_map(|id| {
                        self.vias
                            .iter()
                            .chain(&board.vias)
                            .find(|v| v.id == *id)
                            .cloned()
                    })
                    .collect();
                Some(Reflowed {
                    old: old.clone(),
                    laying: Laying {
                        tracks,
                        vias,
                        route: route.clone(),
                        more: Vec::new(),
                        shoved: Shoved::default(),
                    },
                    kept: true,
                })
            })
            .chain(loose)
            .collect()
    }
}

impl Board {
    /// Put `shoved` in place: each track, via and route record replaces the
    /// one with its id (one gone meanwhile is skipped).
    pub fn apply_shove(&mut self, shoved: &Shoved) {
        for track in &shoved.tracks {
            if let Some(old) = self.tracks.iter_mut().find(|t| t.id == track.id) {
                *old = track.clone();
            }
        }
        for via in &shoved.vias {
            if let Some(old) = self.vias.iter_mut().find(|v| v.id == via.id) {
                *old = via.clone();
            }
        }
        for route in &shoved.routes {
            if let Some(old) = self.routes.iter_mut().find(|r| r.id == route.id) {
                *old = route.clone();
            }
        }
    }
}

impl Router {
    /// This router with `shoved`'s copper moved where it was pushed, as if
    /// made again from the board with the shove put in.
    pub fn shoved(&self, shoved: &Shoved) -> Router {
        let mut router = self.clone();
        router.shift(&shoved.tracks, &shoved.vias);
        router
    }
}

/// The copper a shove may move: the board's tracks and vias that
/// [`movable`] allows, as the route or run began. Copper laid since (by
/// the same run) isn't in it, so it stays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pushable {
    pub tracks: HashSet<Uuid>,
    pub vias: HashSet<Uuid>,
}

impl Pushable {
    /// What may move on the board in `drawing` now.
    pub fn of(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Self {
        let Some(board) = drawing
            .board_page_index()
            .and_then(|page| drawing.pages[page].board.as_ref())
        else {
            return Self::default();
        };
        Self::on(board, &BoardCopper::new(drawing, footprints))
    }

    /// What may move on `board`, whose copper is `copper`.
    pub fn on(board: &Board, copper: &BoardCopper) -> Self {
        let fixed = movable(board, copper);
        Self {
            tracks: fixed.tracks,
            vias: fixed.vias,
        }
    }

    /// Whether nothing may move.
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.vias.is_empty()
    }
}

/// What may move on a board, and why the rest of its copper stays.
struct Movable {
    tracks: HashSet<Uuid>,
    vias: HashSet<Uuid>,
    /// Copper that stays, and why, in words that follow a clash's reason.
    why: HashMap<Uuid, &'static str>,
}

/// The tracks (indices into `copper.tracks`) of group `group` with an end
/// on the via at `at` spanning `layers` (a bitmask): they follow it.
fn followers(copper: &BoardCopper, group: usize, at: Pt, layers: u32) -> Vec<usize> {
    let base = copper.track_base();
    copper
        .tracks
        .iter()
        .enumerate()
        .filter(|(t, track)| {
            copper.group[base + t] == group
                && layers & layer_bit(track.layer) != 0
                && [track.points.first(), track.points.last()]
                    .into_iter()
                    .flatten()
                    .any(|p| p.distance(at) <= ON)
        })
        .map(|(t, _)| t)
        .collect()
}

/// What may move on `board` (whose copper is `copper`): every track and
/// via, however it was placed, except a via in a pad of its net, and
/// copper that other copper of its net meets away from its ends (moving
/// it would leave that copper behind). A via's own tracks end on its
/// centre and follow it.
fn movable(board: &Board, copper: &BoardCopper) -> Movable {
    let mut out = Movable {
        tracks: HashSet::new(),
        vias: HashSet::new(),
        why: HashMap::new(),
    };
    let base = copper.track_base();
    let via_base = base + copper.tracks.len();
    for via in &board.vias {
        let Some(v) = copper.vias.iter().position(|w| w.id == via.id) else {
            continue;
        };
        let group = copper.group[via_base + v];
        let layers = via.layers();
        let reach = via.diameter / 2.0;
        let in_pad = copper.pads.iter().enumerate().any(|(p, pad)| {
            copper.group[p] == group && pad.layers & layers != 0 && pad.contains(via.at)
        });
        let follow = followers(copper, group, via.at, layers);
        let met = copper.tracks.iter().enumerate().any(|(t, track)| {
            copper.group[base + t] == group
                && layers & layer_bit(track.layer) != 0
                && !follow.contains(&t)
                && to_path(via.at, &track.points) <= reach
        }) || copper.vias.iter().enumerate().any(|(w, other)| {
            w != v && copper.group[via_base + w] == group && other.at.distance(via.at) <= reach
        });
        if in_pad {
            out.why.insert(via.id, "a via in a pad stays");
        } else if met {
            out.why.insert(via.id, "other copper meets it there");
        } else {
            out.vias.insert(via.id);
        }
    }
    for track in &board.tracks {
        let Some(t) = copper.tracks.iter().position(|w| w.id == track.id) else {
            continue;
        };
        let group = copper.group[base + t];
        let (first, last) = match (track.points.first(), track.points.last()) {
            (Some(a), Some(b)) => (*a, *b),
            _ => continue,
        };
        // Meeting it at an end is fine: its ends stay where they are.
        let on_it = |p: Pt, reach: f64| {
            p.distance(first) > reach
                && p.distance(last) > reach
                && to_path(p, &track.points) <= reach
        };
        let met = copper.tracks.iter().enumerate().any(|(u, other)| {
            u != t
                && other.layer == track.layer
                && copper.group[base + u] == group
                && [other.points.first(), other.points.last()]
                    .into_iter()
                    .flatten()
                    .any(|p| on_it(*p, ON))
        }) || copper.vias.iter().enumerate().any(|(v, via)| {
            copper.group[via_base + v] == group
                && via.on(track.layer)
                && on_it(via.at, via.diameter / 2.0)
        });
        if met {
            out.why.insert(track.id, "other copper meets it there");
        } else {
            out.tracks.insert(track.id);
        }
    }
    out
}

/// A piece of copper being pushed or pushing: a track or via by id.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Track(Uuid),
    Via(Uuid),
}

/// How a piece of copper came to move: how deep, and what pushed it.
#[derive(Copy, Clone, Debug)]
struct Mark {
    depth: usize,
    parent: Option<Key>,
}

/// The piece of a pusher in the way: its ends (the same for a via), and
/// its half-width or radius.
type Piece = (Pt, Pt, f64);

/// A shove under way: the working router, with the copper as pushed so
/// far, and what's moved.
struct Shove<'a> {
    board: &'a Board,
    work: Router,
    /// The new copper's own start (with its group).
    own: Start,
    /// A route started in the open may land on copper at its ends.
    open_ends: Vec<Pt>,
    new: HashSet<Uuid>,
    movable: Movable,
    may: &'a Pushable,
    /// The board's laid routes still as laid that each track and via
    /// belongs to; copper in none (drawn by hand, pinned) has no record.
    route_of: HashMap<Uuid, usize>,
    marks: HashMap<Key, Mark>,
    /// The copper moved, in the order it first moved.
    order: Vec<Key>,
    queue: VecDeque<Key>,
    pushes: usize,
}

/// A refusal at `at`.
fn why(reason: String, at: Pt) -> Why {
    Why {
        reason,
        at: Some(at),
        fix: None,
    }
}

/// `text` with its first letter a capital.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Whether every piece of `points` is level, upright or at 45°.
fn octagonal(points: &[Pt]) -> bool {
    points.windows(2).all(|w| {
        let (dx, dy) = ((w[1].x - w[0].x).abs(), (w[1].y - w[0].y).abs());
        dx < 1e-6 || dy < 1e-6 || (dx - dy).abs() < 1e-6
    })
}

/// `points` without repeated corners or corners in the middle of a
/// straight run.
fn straighten(points: Vec<Pt>) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_some_and(|q| q.distance(p) < 1e-9) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let (u, v) = (b - a, p - b);
            let cross = u.x * v.y - u.y * v.x;
            if cross.abs() < 1e-9 * u.length().max(1.0) * v.length().max(1.0) && u.dot(v) > 0.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// The distance from `p` to the path through `points`.
fn to_path(p: Pt, points: &[Pt]) -> f64 {
    match points {
        [] => f64::MAX,
        [only] => p.distance(*only),
        _ => points
            .windows(2)
            .map(|w| Geometry::distance_to_segment(p, w[0], w[1]))
            .fold(f64::MAX, f64::min),
    }
}

impl Shove<'_> {
    fn track_at(&self, id: Uuid) -> Option<usize> {
        self.work.copper().tracks.iter().position(|t| t.id == id)
    }

    fn via_at(&self, id: Uuid) -> Option<usize> {
        self.work.copper().vias.iter().position(|v| v.id == id)
    }

    /// What a route from `key`'s copper is: its group and net.
    fn start_of(&self, key: Key) -> Start {
        let copper = self.work.copper();
        let item = match key {
            Key::Track(id) => self.track_at(id).map(|t| copper.track_base() + t),
            Key::Via(id) => self
                .via_at(id)
                .map(|v| copper.track_base() + copper.tracks.len() + v),
        };
        match item {
            Some(_) if self.is_new(key) => self.own,
            Some(item) => self.work.start_of(item),
            None => self.own,
        }
    }

    fn is_new(&self, key: Key) -> bool {
        match key {
            Key::Track(id) | Key::Via(id) => self.new.contains(&id),
        }
    }

    /// The copper `shape` is, when it's a track or via.
    fn key_of(&self, shape: &Shape) -> Option<Key> {
        let copper = self.work.copper();
        match shape.item {
            Item::Track { track, .. } => Some(Key::Track(copper.tracks[track].id)),
            Item::Via(v) => Some(Key::Via(copper.vias[v].id)),
            Item::Pad(_) | Item::Keepout(_) => None,
        }
    }

    /// The worst clash of `key`'s copper as it is now, and its piece in
    /// the way.
    fn clash_of(&self, key: Key) -> Option<(Clash, Piece)> {
        let start = self.start_of(key);
        let open = self.is_new(key) && !self.open_ends.is_empty();
        let other = |shape: &Shape| {
            !start.owns(shape)
                && !(open
                    && self
                        .open_ends
                        .iter()
                        .any(|&end| shape.distance_to_segment(end, end) <= 0.0))
        };
        let needs = |shape: &Shape| self.work.needs(start, shape);
        let copper = self.work.copper();
        match key {
            Key::Track(id) => {
                let track = &copper.tracks[self.track_at(id)?];
                let half = track.width / 2.0;
                track
                    .segments()
                    .into_iter()
                    .filter_map(|(a, b)| {
                        self.work
                            .index()
                            .clash(track.layer, (a, b, half), other, needs)
                            .map(|clash| (clash, (a, b, half)))
                    })
                    .min_by(|x, y| (x.0.has - x.0.needs).total_cmp(&(y.0.has - y.0.needs)))
            }
            Key::Via(id) => {
                let via = &copper.vias[self.via_at(id)?];
                let r = via.diameter / 2.0;
                let clash = self.work.via_in_the_way(start, via.at, r)?;
                let shape = &self.work.index().shapes[clash.shape];
                other(shape).then_some((clash, (via.at, via.at, r)))
            }
        }
    }

    /// The copper above `key`: what pushed it, what pushed that, and so on.
    fn above(&self, key: Key) -> Vec<Key> {
        let mut out = Vec::new();
        let mut at = self.marks.get(&key).and_then(|m| m.parent);
        while let Some(k) = at {
            if out.contains(&k) || out.len() > SHOVE_MOVES {
                break;
            }
            out.push(k);
            at = self.marks.get(&k).and_then(|m| m.parent);
        }
        out
    }

    /// Whether `key` may move: movable now, and in what the shove may
    /// move; for a via, the tracks that follow it too.
    fn may_move(&self, key: Key) -> bool {
        match key {
            Key::Track(id) => self.movable.tracks.contains(&id) && self.may.tracks.contains(&id),
            Key::Via(id) => {
                self.movable.vias.contains(&id)
                    && self.may.vias.contains(&id)
                    && self.following(id).iter().all(|t| {
                        let tid = self.work.copper().tracks[*t].id;
                        !self.new.contains(&tid) && self.may.tracks.contains(&tid)
                    })
            }
        }
    }

    /// The tracks (indices into the working copper) that follow via `id`.
    fn following(&self, id: Uuid) -> Vec<usize> {
        let copper = self.work.copper();
        let Some(v) = self.via_at(id) else {
            return Vec::new();
        };
        let via = &copper.vias[v];
        let group = copper.group[copper.track_base() + copper.tracks.len() + v];
        followers(copper, group, via.at, via.layers())
    }

    /// Why `key` can't move, after the clash's reason.
    fn stays(&self, key: Key) -> &'static str {
        let (Key::Track(id) | Key::Via(id)) = key;
        match self.movable.why.get(&id) {
            Some(why) => why,
            None => "it was laid in this run, so it stays",
        }
    }

    /// Mark `key` moved by `pusher` and queue it to push in turn.
    fn moved(&mut self, key: Key, pusher: Key) {
        let depth = self.marks.get(&pusher).map_or(0, |m| m.depth) + 1;
        let mark = self.marks.entry(key).or_insert(Mark {
            depth,
            parent: Some(pusher),
        });
        mark.depth = mark.depth.max(depth);
        mark.parent = Some(pusher);
        if !self.order.contains(&key) {
            self.order.push(key);
        }
        self.queue.push_back(key);
    }

    /// A push more, and how deep it is; or why not.
    fn count(&mut self, pusher: Key, at: Pt) -> Result<(), Why> {
        let depth = self.marks.get(&pusher).map_or(0, |m| m.depth) + 1;
        if depth > SHOVE_DEPTH {
            return Err(why(
                format!("Pushing aside would move copper more than {SHOVE_DEPTH} deep"),
                at,
            ));
        }
        self.pushes += 1;
        if self.pushes > SHOVE_MOVES {
            return Err(why("Too much copper to push aside".into(), at));
        }
        Ok(())
    }

    /// Push everything in the queue clear of what's round it.
    fn run(&mut self) -> Result<(), Why> {
        while let Some(pusher) = self.queue.pop_front() {
            while let Some((clash, piece)) = self.clash_of(pusher) {
                let shape = self.work.index().shapes[clash.shape].clone();
                let at = shape.bounds.center();
                let reason = self.work.reason(&clash);
                let Some(other) = self.key_of(&shape) else {
                    let what = match shape.item {
                        Item::Keepout(_) => "keep-outs don't move",
                        _ => "pads don't move",
                    };
                    return Err(why(format!("{reason}; {what}"), at));
                };
                if self.is_new(other) || self.above(pusher).contains(&other) {
                    let what = self.work.describe(&shape);
                    return Err(why(format!("No room to push {what} aside"), at));
                }
                if !self.may_move(other) {
                    return Err(why(format!("{reason}; {}", self.stays(other)), at));
                }
                self.count(pusher, at)?;
                match other {
                    Key::Track(id) => self.push_track(id, pusher, &clash, piece)?,
                    Key::Via(id) => self.push_via(id, pusher, clash.needs, piece)?,
                }
            }
        }
        Ok(())
    }

    /// The style track `id` keeps: its laid route's, or for copper with no
    /// record, 45° when every piece of it was level, upright or 45°.
    fn style_of(&self, id: Uuid) -> Style {
        if let Some(&r) = self.route_of.get(&id) {
            return self.board.routes[r].style;
        }
        let was = self.board.tracks.iter().find(|t| t.id == id);
        match was {
            Some(track) if !octagonal(&track.points) => Style::AnyAngle,
            _ => Style::Diagonal,
        }
    }

    /// Push track `id` clear of `pusher`'s piece `(a, b, p)`.
    fn push_track(
        &mut self,
        id: Uuid,
        pusher: Key,
        clash: &Clash,
        (a, b, p): Piece,
    ) -> Result<(), Why> {
        let shape = self.work.index().shapes[clash.shape].clone();
        let at = shape.bounds.center();
        let what = self.work.describe(&shape);
        let t = self
            .track_at(id)
            .ok_or_else(|| why(format!("No room to push {what} aside"), at))?;
        let start = self.start_of(Key::Track(id));
        let half = self.work.copper().tracks[t].width / 2.0;
        let r = clash.needs + p + half + ROOM;
        let room = room(a, b, r);
        let mut via_pushed = false;
        let walked = loop {
            let track = &self.work.copper().tracks[t];
            match walk_round(&track.points, &room, (a, b)) {
                Walk::Clear => return Err(why(format!("No room to push {what} aside"), at)),
                Walk::Crosses => {
                    let by = if self.is_new(pusher) {
                        "The new track"
                    } else {
                        "Copper pushed aside"
                    };
                    return Err(why(format!("{by} would cross {what}"), at));
                }
                Walk::EndInside(end) => {
                    let point = if end == 0 {
                        track.points[0]
                    } else {
                        track.points[track.points.len() - 1]
                    };
                    let via = (!via_pushed).then(|| self.via_on_end(t, point)).flatten();
                    match via {
                        Some(via) if self.may_move(Key::Via(via)) => {
                            self.count(pusher, at)?;
                            self.push_via(via, pusher, clash.needs, (a, b, p))?;
                            via_pushed = true;
                        }
                        _ => {
                            let there = self.what_is_at(point, track.layer);
                            return Err(why(
                                format!("{} ends in the way, at {there}", capital(&what)),
                                point,
                            ));
                        }
                    }
                }
                Walk::Round(points) => break points,
            }
        };
        let track = self.work.copper().tracks[t].clone();
        let layer = track.layer;
        let points = self.tidy(&track.points, walked, start, (layer, half), id, (a, b, r));
        let square = self.style_of(id) != Style::Square
            || Style::Square.allows(&points)
            || !Style::Square.allows(&track.points);
        if points == track.points || !square {
            return Err(why(format!("No room to push {what} aside"), at));
        }
        let outline = &self.board.outline;
        if outline.len() >= 3 && points.iter().any(|q| !polygon_contains(outline, *q)) {
            return Err(why(
                format!("Pushing aside would take {what} off the board"),
                at,
            ));
        }
        if let Some(was) = self.board.tracks.iter().find(|t| t.id == id) {
            if points
                .iter()
                .any(|q| to_path(*q, &was.points) > SHOVE_MOST + 1e-9)
            {
                return Err(why(
                    format!("{} would move more than {SHOVE_MOST:.0} mm", capital(&what)),
                    at,
                ));
            }
        }
        let pushed = Track { points, ..track };
        self.work.shift(&[pushed], &[]);
        self.moved(Key::Track(id), pusher);
        Ok(())
    }

    /// `walked` (`line` walked round the room `r` round the pusher piece
    /// `a`–`b`) with the stretch that changed tidied. A 45° track is
    /// hugged round the room ([`Shove::hug`]): only the stretch by the
    /// pusher moves, with as few corners as it can; pieces still not 45°
    /// (round a pusher that isn't) are drawn again at 45° where clear. An
    /// any-angle track is taken tight (with room for its arcs, if it has them), and one laid at 90° that and then
    /// drawn square.
    #[allow(clippy::too_many_arguments)]
    fn tidy(
        &self,
        line: &[Pt],
        walked: Vec<Pt>,
        start: Start,
        (layer, half): (CopperLayer, f64),
        id: Uuid,
        room: (Pt, Pt, f64),
    ) -> Vec<Pt> {
        let same = |p: &Pt, q: &Pt| p.distance(*q) < 1e-9;
        let prefix = line
            .iter()
            .zip(&walked)
            .take_while(|(p, q)| same(p, q))
            .count();
        let suffix = line
            .iter()
            .rev()
            .zip(walked.iter().rev())
            .take_while(|(p, q)| same(p, q))
            .count();
        let lo = prefix.saturating_sub(1);
        let hi = walked.len().saturating_sub(suffix).min(walked.len() - 1);
        if hi <= lo || prefix == 0 || suffix == 0 {
            return walked;
        }
        let stretch = &walked[lo..=hi];
        let tidy = match self.style_of(id) {
            Style::Diagonal => {
                // The line's pieces the walk leaves and comes back to.
                let back = line.len() - suffix;
                let pieces = (
                    (line[lo], line.get(lo + 1).copied().unwrap_or(line[lo])),
                    (line[back], line[back.saturating_sub(1)]),
                );
                let hugged = self.hug(stretch, pieces, start, (layer, half), room);
                if octagonal(&hugged) {
                    hugged
                } else {
                    let tight = tighten(&self.work, start, (layer, half), &hugged);
                    let (redrawn, all) =
                        finish(&self.work, start, (layer, half), tight, Style::Diagonal);
                    if all {
                        redrawn
                    } else {
                        hugged
                    }
                }
            }
            // Where it can't be, `push_track` refuses.
            Style::Square => {
                let tight = tighten(&self.work, start, (layer, half), stretch);
                finish(&self.work, start, (layer, half), tight, Style::Square).0
            }
            style @ (Style::AnyAngle | Style::Arcs) => {
                let tight = tighten(&self.work, start, (layer, half), stretch);
                finish(&self.work, start, (layer, half), tight, style).0
            }
        };
        let mut out: Vec<Pt> = walked[..lo].to_vec();
        out.extend(tidy);
        out.extend_from_slice(&walked[hi + 1..]);
        straighten(out)
    }

    /// `stretch` (a corner of the line, where it goes into the room, the
    /// room's corners, where it comes out, a corner of the line) hugging
    /// the room: it leaves its line `into` (from the corner before, along
    /// the piece the walk went in by) turning 45° straight for the
    /// furthest corner of the room it can reach clear, follows the room,
    /// and comes back to its line `out` of it the same way. A 45° turn off
    /// a line runs as far along it as off it, so the turn starts just
    /// before the room and the rest of the track stays put; where no
    /// corner can be reached so, the walked corners stay. Clear means of
    /// the pusher's room `r` round `a`–`b`, and of copper that can't move
    /// (what can is pushed in turn, as for the walked corners).
    fn hug(
        &self,
        stretch: &[Pt],
        (into, out): ((Pt, Pt), (Pt, Pt)),
        start: Start,
        (layer, half): (CopperLayer, f64),
        (a, b, r): (Pt, Pt, f64),
    ) -> Vec<Pt> {
        let n = stretch.len();
        if n < 4 {
            return stretch.to_vec();
        }
        let index = self.work.index();
        let fixed = |shape: &Shape| {
            !start.owns(shape)
                && self
                    .key_of(shape)
                    .is_none_or(|k| self.is_new(k) || !self.may_move(k))
        };
        let needs = |shape: &Shape| self.work.needs(start, shape);
        let clear = |p: Pt, q: Pt| {
            segment_distance(p, q, a, b) >= r - ROOM / 2.0
                && index.clash(layer, (p, q, half), fixed, needs).is_none()
        };
        // Where on the piece `from`–`toward` (up to `upto` along it) a 45°
        // turn off it reaches `c`.
        let turn = |(from, toward): (Pt, Pt), upto: Pt, c: Pt| -> Option<Pt> {
            let u = (toward - from).unit()?;
            let limit = if Geometry::distance_to_segment(upto, from, toward) < 1e-6 {
                (upto - from).dot(u)
            } else {
                0.0
            };
            let d = c - from;
            let off = (u.x * d.y - u.y * d.x).abs();
            let s = d.dot(u) - off;
            (off > 1e-9 && s >= -1e-9 && s <= limit + 1e-9).then(|| from + u * s.max(0.0))
        };
        let mut first = (1, stretch[1]);
        for k in (2..n - 1).rev() {
            if let Some(s) = turn(into, stretch[1], stretch[k]) {
                if clear(s, stretch[k]) {
                    first = (k, s);
                    break;
                }
            }
        }
        let mut last = (n - 2, stretch[n - 2]);
        for k in first.0.max(2)..n - 1 {
            if let Some(s) = turn(out, stretch[n - 2], stretch[k]) {
                if clear(stretch[k], s) {
                    last = (k, s);
                    break;
                }
            }
        }
        let mut hugged = vec![stretch[0], first.1];
        hugged.extend_from_slice(&stretch[first.0..=last.0.max(first.0)]);
        hugged.push(last.1);
        hugged.push(stretch[n - 1]);
        straighten(hugged)
    }

    /// The via of track `t`'s net (an index into the working copper)
    /// that its end `point` is on, if any.
    fn via_on_end(&self, t: usize, point: Pt) -> Option<Uuid> {
        let copper = self.work.copper();
        let group = copper.group[copper.track_base() + t];
        let layer = copper.tracks[t].layer;
        let via_base = copper.track_base() + copper.tracks.len();
        copper
            .vias
            .iter()
            .enumerate()
            .find(|(v, via)| {
                copper.group[via_base + v] == group && via.on(layer) && via.at.distance(point) <= ON
            })
            .map(|(_, via)| via.id)
    }

    /// What's at `point` on `layer`, in words: "U2 pad 3", "a via that
    /// stays".
    fn what_is_at(&self, point: Pt, layer: CopperLayer) -> String {
        let copper = self.work.copper();
        if let Some(pad) = copper
            .pads
            .iter()
            .find(|pad| pad.has_layer(layer) && pad.contains(point))
        {
            return format!("{} pad {}", pad.reference, pad.number);
        }
        if copper
            .vias
            .iter()
            .any(|via| via.at.distance(point) <= via.diameter / 2.0)
        {
            return "a via that stays".into();
        }
        "a corner that stays".into()
    }

    /// Push via `id` straight away from `pusher`'s piece `(a, b, p)`,
    /// `needs` apart (at least the fab's via gap); its tracks follow.
    fn push_via(&mut self, id: Uuid, pusher: Key, needs: f64, (a, b, p): Piece) -> Result<(), Why> {
        let v = self
            .via_at(id)
            .ok_or_else(|| why("No room to push a via aside".into(), a))?;
        let via = self.work.copper().vias[v].clone();
        let start = self.start_of(Key::Via(id));
        let shape = self
            .work
            .index()
            .shapes
            .iter()
            .find(|s| s.item == Item::Via(v))
            .cloned();
        let what = shape
            .as_ref()
            .map_or_else(|| "a via".to_string(), |s| self.work.describe(s));
        let fab = self.work.limits().fab;
        let c = via.at;
        let vr = via.diameter / 2.0;
        let far = needs.max(fab.via_gap) + p + vr + ROOM;
        let refuse = |reason: &str| Err(why(format!("No room to push {what} aside: {reason}"), c));
        let moved_to = if a.distance(b) < 1e-9 {
            (c - a).unit().map(|n| a + n * far)
        } else {
            let ab = b - a;
            let t = ((c - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0);
            let f = a + ab * t;
            let left = Pt::new(-ab.y, ab.x).unit();
            (c - f).unit().or(left).map(|n| f + n * far)
        };
        let Some(to) = moved_to else {
            return refuse("it's right on what pushes it");
        };
        let outline = &self.board.outline;
        if outline.len() >= 3 {
            if !polygon_contains(outline, to) {
                return refuse("it would leave the board");
            }
            let n = outline.len();
            let edge = fab.edge + vr;
            if (0..n)
                .any(|i| Geometry::distance_to_segment(to, outline[i], outline[(i + 1) % n]) < edge)
            {
                return refuse("too near the board's edge");
            }
        }
        if !crate::keepout::via_clear(&self.work.copper().keepouts, to, vr) {
            return refuse("a keep-out is there");
        }
        if self.work.crowds_own_pad(start, to, vr) {
            return refuse("it would be too near a pad");
        }
        let was = self
            .board
            .vias
            .iter()
            .find(|w| w.id == id)
            .map_or(c, |w| w.at);
        if to.distance(was) > SHOVE_MOST + 1e-9 {
            return refuse(&format!("it would move more than {SHOVE_MOST:.0} mm"));
        }
        // Its tracks follow: the end at the via moves with it, the piece
        // into it bent again.
        let mut tracks = Vec::new();
        for t in self.following(id) {
            let track = self.work.copper().tracks[t].clone();
            let style = self.style_of(track.id);
            let half = track.width / 2.0;
            let mut points = track.points.clone();
            let mut changed = false;
            for end in [false, true] {
                if end {
                    points.reverse();
                }
                if points.last().is_some_and(|q| q.distance(c) <= ON) && points.len() >= 2 {
                    points.pop();
                    let q = *points.last().unwrap_or(&to);
                    let ways = style.ways(q, to);
                    let way = ways
                        .iter()
                        .find(|way| {
                            self.work
                                .in_the_way(start, track.layer, half, q, way, to)
                                .is_none()
                        })
                        .or(ways.first())
                        .cloned()
                        .unwrap_or_else(|| vec![to]);
                    points.extend(way);
                    changed = true;
                }
                if end {
                    points.reverse();
                }
            }
            if changed {
                points.dedup_by(|p, q| p.distance(*q) < 1e-9);
                tracks.push(Track { points, ..track });
            }
        }
        let pushed = Via { at: to, ..via };
        self.work.shift(&tracks, &[pushed]);
        self.moved(Key::Via(id), pusher);
        // The tracks move at the via's depth, with its parent.
        let mark = self.marks[&Key::Via(id)];
        for track in &tracks {
            let key = Key::Track(track.id);
            let entry = self.marks.entry(key).or_insert(mark);
            entry.depth = entry.depth.max(mark.depth);
            entry.parent = mark.parent;
            if !self.order.contains(&key) {
                self.order.push(key);
            }
            self.queue.push_back(key);
        }
        Ok(())
    }

    /// The result, once everything is clear.
    fn result(self) -> Shoved {
        let copper = self.work.copper();
        let moved: Vec<Key> = self
            .order
            .iter()
            .copied()
            .filter(|k| !self.is_new(*k))
            .collect();
        let has = |key: Key| moved.contains(&key);
        let tracks: Vec<Track> = self
            .board
            .tracks
            .iter()
            .filter(|t| has(Key::Track(t.id)))
            .filter_map(|t| copper.tracks.iter().find(|w| w.id == t.id).cloned())
            .collect();
        let vias: Vec<Via> = self
            .board
            .vias
            .iter()
            .filter(|v| has(Key::Via(v.id)))
            .filter_map(|v| copper.vias.iter().find(|w| w.id == v.id).cloned())
            .collect();
        let routes = self
            .board
            .routes
            .iter()
            .enumerate()
            .filter(|(r, _)| self.route_of.values().any(|x| x == r))
            .map(|(_, route)| route)
            .filter(|route| {
                route.tracks.iter().any(|id| has(Key::Track(*id)))
                    || route.vias.iter().any(|id| has(Key::Via(*id)))
            })
            .map(|route| record_again(&self.work, route, &copper.tracks, &copper.vias))
            .collect();
        let depth = moved
            .iter()
            .filter_map(|k| self.marks.get(k))
            .map(|m| m.depth)
            .max()
            .unwrap_or(0);
        let track_most = tracks.iter().filter_map(|t| {
            let was = self.board.tracks.iter().find(|w| w.id == t.id)?;
            Some(
                t.points
                    .iter()
                    .map(|q| to_path(*q, &was.points))
                    .fold(0.0, f64::max),
            )
        });
        let via_most = vias.iter().filter_map(|v| {
            let was = self.board.vias.iter().find(|w| w.id == v.id)?;
            Some(v.at.distance(was.at))
        });
        let most = track_most.chain(via_most).fold(0.0, f64::max);
        Shoved {
            tracks,
            vias,
            routes,
            depth,
            most,
        }
    }
}

/// New copper (`tracks` and `vias` from `start`'s copper, not yet on the
/// board) with the copper in its way on `board` pushed aside, round the
/// copper `router` knows (the board's, without the new copper); only
/// copper in `may` that is still movable moves. Or why not. Geometry and
/// the router's rules only: see [`check_shove`].
pub fn shove(
    board: &Board,
    router: &Router,
    start: Start,
    (tracks, vias): (&[Track], &[Via]),
    may: &Pushable,
) -> Result<Shoved, Why> {
    let mut work = router.clone();
    // A route started in the open is a group of its own, of no net.
    let group = start.group.unwrap_or(router.copper().group.len());
    work.add_in(tracks, vias, group);
    work.refile();
    let open_ends = if start.group.is_none() {
        tracks
            .iter()
            .flat_map(|t| [t.points.first(), t.points.last()])
            .flatten()
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    let mut route_of = HashMap::new();
    for (r, route) in board.routes.iter().enumerate() {
        if !route.intact(board) {
            continue;
        }
        for id in route.tracks.iter().chain(&route.vias) {
            route_of.insert(*id, r);
        }
    }
    let new: HashSet<Uuid> = tracks
        .iter()
        .map(|t| t.id)
        .chain(vias.iter().map(|v| v.id))
        .collect();
    let keys: Vec<Key> = tracks
        .iter()
        .map(|t| Key::Track(t.id))
        .chain(vias.iter().map(|v| Key::Via(v.id)))
        .collect();
    let mut shove = Shove {
        board,
        movable: movable(board, router.copper()),
        work,
        own: Start {
            group: Some(group),
            net: start.net,
        },
        open_ends,
        new,
        may,
        route_of,
        marks: keys
            .iter()
            .map(|k| {
                (
                    *k,
                    Mark {
                        depth: 0,
                        parent: None,
                    },
                )
            })
            .collect(),
        order: Vec::new(),
        queue: keys.iter().copied().collect(),
        pushes: 0,
    };
    shove.run()?;
    // Everything once more, as it ends up: nothing may clash.
    for key in keys.iter().chain(&shove.order) {
        if let Some((clash, _)) = shove.clash_of(*key) {
            let at = shove.work.index().shapes[clash.shape].bounds.center();
            return Err(why("No room to push copper aside here".into(), at));
        }
    }
    Ok(shove.result())
}

/// The step from the last of `pending` (the track so far, on `layer`,
/// `width` wide, from `start`'s copper) to `to`, pushing copper aside:
/// each way [`bends`] gives, in order, the first that shoves. The way
/// (corners after the last of `pending`) and the shove of the whole
/// track, `id` being its id; or the first way's reason.
pub fn shove_step(
    board: &Board,
    router: &Router,
    start: Start,
    (layer, width, id): (CopperLayer, f64, Uuid),
    (pending, to): (&[Pt], Pt),
    may: &Pushable,
) -> Result<(Vec<Pt>, Shoved), Why> {
    let Some(&last) = pending.last() else {
        return Err(Why::plain("There's no track to go on from"));
    };
    let mut first: Option<Why> = None;
    for way in bends(last, to) {
        let mut points = pending.to_vec();
        points.extend(way.iter().copied());
        points.dedup_by(|p, q| p.distance(*q) < 1e-9);
        let track = Track {
            id,
            ..Track::new(layer, width, points)
        };
        match shove(board, router, start, (&[track], &[]), may) {
            Ok(shoved) => return Ok((way, shoved)),
            Err(why) => {
                first.get_or_insert(why);
            }
        }
    }
    match first {
        Some(why) => Err(why),
        None => Ok((Vec::new(), Shoved::default())),
    }
}

/// Whether `shoved` and the new copper (`tracks` and `vias`) put on the
/// board in `drawing` add no Design Check error and leave every pad joined
/// to those it was joined to; else why not, at the first new error.
pub fn check_shove(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    shoved: &Shoved,
    (tracks, vias): (&[Track], &[Via]),
) -> Result<(), Why> {
    let Some(page) = drawing.board_page_index() else {
        return Ok(());
    };
    let before = crate::checks::run(drawing, footprints, None);
    let known: HashSet<&str> = before
        .open
        .iter()
        .filter(|issue| issue.is_error())
        .map(|issue| issue.key.as_str())
        .collect();
    let mut after = drawing.clone();
    if let Some(board) = after.pages[page].board.as_mut() {
        board.apply_shove(shoved);
        board.tracks.extend(tracks.iter().cloned());
        board.vias.extend(vias.iter().cloned());
    }
    let report = crate::checks::run(&after, footprints, None);
    if let Some(issue) = report
        .open
        .iter()
        .find(|issue| issue.is_error() && !known.contains(issue.key.as_str()))
    {
        let at = match issue.place {
            crate::checks::Place::Board { at, .. } => Some(at),
            crate::checks::Place::Sheet { .. } => None,
        };
        return Err(Why {
            reason: format!("Pushing aside would break a rule: {}", issue.message),
            at,
            fix: None,
        });
    }
    // No pads joined before come apart: moved copper may join a moved
    // route's pads, or hand-drawn copper's.
    let was = BoardCopper::new(drawing, footprints);
    let copper = BoardCopper::new(&after, footprints);
    let mut first_of: HashMap<usize, usize> = HashMap::new();
    for p in 0..was.pads.len().min(copper.pads.len()) {
        let q = *first_of.entry(was.group[p]).or_insert(p);
        if copper.group[p] != copper.group[q] {
            let netlist = crate::netlist::Netlist::new(&after);
            let net = copper.pads[p]
                .net
                .and_then(|n| netlist.nets.get(n))
                .map_or_else(|| "its net".to_string(), |n| n.name.clone());
            return Err(why(
                format!("Pushing aside would break the connection on {net}"),
                copper.pads[p].center,
            ));
        }
    }
    Ok(())
}
