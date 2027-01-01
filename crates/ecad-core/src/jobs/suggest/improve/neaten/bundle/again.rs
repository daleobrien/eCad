//! Routes taken up one at a time and laid again ([`Pass::lay_again`]), by
//! Maze, in the piece of board round them. A route's new tracks are tried
//! along lanes and moved as [`super::super`] does, and it's kept if the board
//! is neater by enough and no track has less room, leaves a pad on a slant that was left
//! square, or has a small dip more.
//!
//! Each is judged by itself, from the copper near it. The whole board is only
//! looked at for a few kept at a time. Where that finds it worse, they're put
//! on again one by one, each looked at.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use uuid::Uuid;

use super::super::{copper_near, gap, movable, Neaten, SAME_ROOM};
use super::{spent, Pass, Spare, Standing};
use crate::band::Style;
use crate::board::{Board, Track, Via};
use crate::board_copper::{layer_bit, BoardCopper};
use crate::board_shape::BoardShape;
use crate::copper_index::{CopperIndex, Item};
use crate::engine::{route_along, MAZE};
use crate::exits::{dips, leave_square};
use crate::geometry::{path_length, Pt, Rect};
use crate::laid::{record_again, LaidRoute, Laying};
use crate::model::Drawing;
use crate::neat::{bounds, marks, reach, Marks};
use crate::netlist::Netlist;
use crate::request::{setup, Request, Setup};
use crate::route::Router;
use crate::suggest::cost::bends;
use crate::suggest::improve::whole::{board_of, Seen};
use crate::suggest::improve::BoardScore;
use crate::suggest::style_of;
use crate::topo::Steer;
use crate::tuning;

/// How far round a route another way is looked for, millimetres.
const MARGIN: f64 = 6.0;
/// How many routes are kept before the whole board is looked at.
const BATCH: usize = 8;
/// How much neatness a route must gain for the share of the board's length it
/// adds, and the least it must gain.
const PRICE: f64 = 1.0;
const LEAST: f64 = 1e-4;
/// How much longer than there's length for a route may be before its tracks are
/// tried along lanes, which may shorten it, millimetres.
const OVER: f64 = 2.0;

/// The board as routes are put on it, and what it's known to be.
#[derive(Clone)]
struct State {
    drawing: Drawing,
    router: Router,
    score: BoardScore,
    marks: Marks,
}

/// A route laid again, to put on a board.
struct Change {
    was: Uuid,
    /// The tracks and vias taken up.
    gone: HashSet<Uuid>,
    tracks: Vec<Track>,
    vias: Vec<Via>,
    record: LaidRoute,
    group: usize,
}

/// Routes being laid again on one board.
struct Again<'a> {
    given: BoardScore,
    longest: f64,
    page: usize,
    setup: Setup,
    style: &'a (dyn Fn(usize) -> Style + Sync),
    /// The room each track has to another net's copper, and may not lose.
    room: HashMap<Uuid, f64>,
    now: State,
}

impl Pass<'_> {
    /// Each route of `now` taken up and laid again, where that's neater.
    /// `None` when told to stop.
    pub(super) fn lay_again(&mut self, now: &mut Standing, part: Range<f32>) -> Option<()> {
        let given = now.drawing.clone();
        let netlist = Netlist::new(&given);
        let style = style_of(&given, &netlist);
        let found = (
            given.board_page_index(),
            setup(&given),
            Neaten::new(&given, self.footprints, Vec::new()),
        );
        let (Some(page), Some(setup), Some(neaten)) = found else {
            return Some(());
        };
        let mut again = Again {
            given: self.given,
            longest: self.longest,
            page,
            setup,
            style: &style,
            room: neaten.rooms(),
            now: State {
                drawing: given.clone(),
                router: neaten.router,
                score: now.seen.score,
                marks: neaten.marks,
            },
        };
        // The last board that was looked at whole.
        let mut safe = again.now.clone();
        let mut batch = Vec::new();
        let ids = routes_of(&given, &now.seen.loose);
        for (n, id) in ids.iter().enumerate() {
            if !self.goes_on(&part, n, ids.len()) {
                return None;
            }
            batch.extend(again.another_way(*id));
            if batch.len() == BATCH || n + 1 == ids.len() {
                self.look(
                    &mut again,
                    &mut safe,
                    &mut now.seen,
                    std::mem::take(&mut batch),
                );
            }
        }
        now.drawing = safe.drawing;
        Some(())
    }

    /// Look at the whole board `again` has got to, with `batch` put on it since
    /// it was `safe`. What's no worse is safe, and was `seen`.
    fn look(&self, again: &mut Again, safe: &mut State, seen: &mut Seen, batch: Vec<Change>) {
        if batch.is_empty() {
            return;
        }
        if !self.takes(&mut again.now, &safe.marks, seen) {
            let mut good = safe.clone();
            for change in batch {
                let mut next = State {
                    drawing: change.on(&good.drawing, again.page),
                    router: change.routed(&good.router),
                    ..good
                };
                let fits = roomy(&next.router, &again.room, &change.tracks, &change.vias);
                if fits && self.takes(&mut next, &good.marks, seen) {
                    good = next;
                }
            }
            again.now = good;
        }
        *safe = again.now.clone();
    }

    /// Whether `next` as a whole may be had and is neater than `than`. If so,
    /// it's `seen`, and its score and marks are the real ones.
    fn takes(&self, next: &mut State, than: &Marks, seen: &mut Seen) -> bool {
        let look = self.whole.look(&next.drawing);
        let fresh = marks(&look.copper, None);
        let takes = self.fine(&look.score) && fresh.neatness().sum() < than.neatness().sum();
        if takes {
            (next.score, next.marks) = (look.score, fresh);
            *seen = look;
        }
        takes
    }
}

impl Again<'_> {
    /// Route `id` laid another way and put on the board, if that's neater.
    fn another_way(&mut self, id: Uuid) -> Option<Change> {
        let board = board_of(&self.now.drawing)?;
        let route = board.routes.iter().find(|r| r.id == id)?;
        if route.from_pad.is_none() || route.to_pad.is_none() {
            return None;
        }
        let tracks = board.tracks.iter();
        let old: Vec<Track> = tracks
            .filter(|t| route.tracks.contains(&t.id))
            .cloned()
            .collect();
        let old_area = round_all(&old)?;
        let gone = taken_up(board, route);
        let gone_vias = board.vias.iter().filter(|v| gone.contains(&v.id)).count();

        // A piece of the board round it, big enough to judge it in.
        let crop = old_area.inset(MARGIN);
        let mut router = self
            .now
            .router
            .without(&gone, Some(crop.inset(2.0 * reach())));
        router.refile();
        let rooms = old.iter().filter_map(|t| self.room.get(&t.id));
        let had = rooms.fold(f64::INFINITY, |a, b| a.min(*b));
        let all = self.now.router.copper();
        let first = all.tracks.iter().position(|t| t.id == old[0].id)?;
        let start = self.now.router.start_of(all.track_base() + first);
        let group = all.group[all.track_base() + first];
        let laying = self.laid(&router, route, crop, had - self.gap_of(start.net))?;
        if self.now.score.vias + laying.vias.len() > self.given.vias + gone_vias {
            return None;
        }
        let area = old_area.union(round_all(&laying.tracks)?);
        let was_long = length(&old);
        let mut spare = Spare {
            left: self.longest - self.now.score.length - (length(&laying.tracks) - was_long),
            whole: self.given.length,
        };
        if spare.left < -OVER {
            return None;
        }

        router.add_in(&laying.tracks, &laying.vias, group);
        router.refile();
        let look = area.inset(reach());
        let part = |router: &Router| {
            let (near, _) = copper_near(router.copper(), look.inset(reach()), Some(group));
            marks(&near, Some(look))
        };
        let marked = self
            .now
            .marks
            .changed(&part(&self.now.router), &part(&router));
        let copper = router.copper();
        let first = copper.tracks.len() - laying.tracks.len();
        let rooms = copper.tracks.iter();
        let mut neaten = Neaten {
            routes: vec![(first..copper.tracks.len()).collect()],
            room: rooms
                .map(|t| self.room.get(&t.id).copied().unwrap_or(had))
                .collect(),
            marks: marked,
            moved: HashMap::new(),
            router,
        };
        for t in first..neaten.router.copper().tracks.len() {
            neaten.lane(0, t, PRICE, &mut spare);
            neaten.better(0, t);
        }

        let copper = neaten.router.copper();
        let tracks = copper.tracks[first..].to_vec();
        let (was_bent, bent) = (bends(&old), bends(&tracks));
        let longer = length(&tracks) - was_long;
        let more = bent.0 as i64 - was_bent.0 as i64;
        let gain = self.now.marks.neatness().sum() - neaten.marks.neatness().sum();
        let score = BoardScore {
            length: self.now.score.length + longer,
            vias: self.now.score.vias + laying.vias.len() - gone_vias,
            bends: (self.now.score.bends + bent.0).saturating_sub(was_bent.0),
            sharp: (self.now.score.sharp + bent.1).saturating_sub(was_bent.1),
            ..self.now.score
        };
        if spare.left < 0.0
            || gain < LEAST + PRICE * spent(longer, more) / self.given.length
            || score.sharp > self.given.sharp
        {
            return None;
        }
        let mut room = self.room.clone();
        room.extend(tracks.iter().map(|t| (t.id, had)));
        if !roomy(&neaten.router, &room, &tracks, &laying.vias) {
            return None;
        }
        let was = ends_and_dips(self.now.router.copper(), &old);
        let is = ends_and_dips(copper, &tracks);
        let slants = |(at, square): &(Pt, bool)| {
            let now = is.0.iter().find(|(p, _)| p.distance(*at) < 1e-6);
            *square && now.is_some_and(|(_, square)| !square)
        };
        if is.1 > was.1 || was.0.iter().any(slants) {
            return None;
        }
        let change = Change {
            was: id,
            gone,
            record: record_again(&neaten.router, &laying.route, &copper.tracks, &copper.vias),
            tracks,
            vias: laying.vias,
            group,
        };
        self.room = room;
        self.now = State {
            drawing: change.on(&self.now.drawing, self.page),
            router: change.routed(&self.now.router),
            score,
            marks: neaten.marks,
        };
        Some(change)
    }

    /// The gap net `net` keeps to another.
    fn gap_of(&self, net: Option<usize>) -> f64 {
        self.now.router.limits().gap_between(net, None)
    }

    /// `route` as Maze lays it on `router`, which is without it, inside `crop`.
    /// It's found `more` wider either side, so it has that much more room than
    /// its net needs. `None` when it can't be, or something else would have to
    /// change for it.
    fn laid(&self, router: &Router, route: &LaidRoute, crop: Rect, more: f64) -> Option<Laying> {
        let more = more.clamp(0.0, tuning::current().neat.room);
        let width = route.width + 2.0 * more;
        let request = Request {
            from: route.from,
            from_layers: None,
            to: route.to,
            to_layers: None,
            width: Some(width),
        };
        let setup = Setup {
            outline: BoardShape {
                outline: clipped(&self.setup.outline.outline, crop),
                holes: self
                    .setup
                    .outline
                    .holes
                    .iter()
                    .map(|hole| clipped(hole, crop))
                    .filter(|hole| hole.len() >= 3)
                    .collect(),
            },
            ..self.setup.clone()
        };
        let steer = Steer::default()
            .with_engine(Some(&MAZE))
            .with_full_width(more > 0.0);
        let mut laying = route_along(router, &setup, self.style, request, steer).ok()?;
        for track in &mut laying.tracks {
            if (track.width - width).abs() < 1e-9 {
                track.width = route.width;
            }
        }
        laying.route.width = route.width;
        let shoved = &laying.shoved;
        let alone = laying.more.is_empty() && shoved.tracks.is_empty() && shoved.vias.is_empty();
        alone.then_some(laying)
    }
}

impl Change {
    fn on(&self, drawing: &Drawing, page: usize) -> Drawing {
        let mut next = drawing.clone();
        if let Some(board) = next.pages[page].board.as_mut() {
            board.tracks.retain(|t| !self.gone.contains(&t.id));
            board.vias.retain(|v| !self.gone.contains(&v.id));
            board.routes.retain(|r| r.id != self.was);
            board.tracks.extend(self.tracks.iter().cloned());
            board.vias.extend(self.vias.iter().cloned());
            board.routes.push(self.record.clone());
        }
        next
    }

    fn routed(&self, router: &Router) -> Router {
        let mut router = router.without(&self.gone, None);
        router.add_in(&self.tracks, &self.vias, self.group);
        router.refile();
        router
    }
}

/// The routes on `drawing` made of `loose` that may be laid again.
fn routes_of(drawing: &Drawing, loose: &HashSet<Uuid>) -> Vec<Uuid> {
    let may: HashSet<Vec<Uuid>> = movable(drawing, loose).into_iter().collect();
    let routes = board_of(drawing).map_or(&[][..], |board| &board.routes);
    let routes = routes.iter().filter(|r| may.contains(&r.tracks));
    routes.map(|r| r.id).collect()
}

/// What's taken up with `route`: its copper, but for a via another track
/// meets.
fn taken_up(board: &Board, route: &LaidRoute) -> HashSet<Uuid> {
    let met = |via: &Via| {
        board.tracks.iter().any(|t| {
            !route.tracks.contains(&t.id)
                && via.on(t.layer)
                && t.points
                    .iter()
                    .any(|p| p.distance(via.at) <= via.diameter / 2.0)
        })
    };
    let vias = board.vias.iter();
    let vias = vias.filter(|v| route.vias.contains(&v.id) && !met(v));
    let tracks = route.tracks.iter().copied();
    tracks.chain(vias.map(|v| v.id)).collect()
}

fn length(tracks: &[Track]) -> f64 {
    tracks.iter().map(|t| path_length(&t.points)).sum()
}

/// The box round `tracks`.
fn round_all(tracks: &[Track]) -> Option<Rect> {
    let each = tracks.iter().map(|t| bounds(&t.points));
    each.reduce(|a, b| a.union(b))
}

/// Whether `tracks` and `vias`, which are on `router`, leave every track the
/// `room` it had.
fn roomy(router: &Router, room: &HashMap<Uuid, f64>, tracks: &[Track], vias: &[Via]) -> bool {
    let copper = router.copper();
    let index = CopperIndex::new(copper, 0.0);
    let most = tuning::current().neat.room;
    let room_of = |t: usize| room.get(&copper.tracks[t].id).copied().unwrap_or(most);
    let new_tracks = copper.tracks.len() - tracks.len()..copper.tracks.len();
    let tracks_fit = new_tracks.into_iter().all(|t| {
        let track = &copper.tracks[t];
        let start = router.start_of(copper.track_base() + t);
        let half = track.width / 2.0;
        let near = bounds(&track.points).inset(most + half);
        index.near(layer_bit(track.layer), near).iter().all(|&s| {
            let shape = &index.shapes[s];
            let theirs = match shape.item {
                _ if start.owns(shape) => return true,
                Item::Keepout(_) => return true,
                Item::Track { track, .. } => room_of(track),
                _ => 0.0,
            };
            gap(shape, &track.points, half) >= room_of(t).max(theirs) - SAME_ROOM
        })
    });
    let via_base = copper.track_base() + copper.tracks.len();
    let new_vias = copper.vias.len() - vias.len()..copper.vias.len();
    tracks_fit
        && new_vias.into_iter().all(|v| {
            let via = &copper.vias[v];
            let start = router.start_of(via_base + v);
            let half = via.diameter / 2.0;
            let near = Rect::from_corners(via.at, via.at).inset(most + half);
            index.near(u32::MAX, near).iter().all(|&s| {
                let shape = &index.shapes[s];
                let Item::Track { track, .. } = shape.item else {
                    return true;
                };
                start.owns(shape)
                    || !via.on(copper.tracks[track].layer)
                    || shape.distance_to_segment(via.at, via.at) - half
                        >= room_of(track) - SAME_ROOM
            })
        })
}

/// `outline` cut off at the edges of `area`.
pub(super) fn clipped(outline: &[Pt], area: Rect) -> Vec<Pt> {
    // How far inside each edge a point is.
    let edges: [&dyn Fn(Pt) -> f64; 4] = [
        &|p| p.x - area.min_x(),
        &|p| area.max_x() - p.x,
        &|p| p.y - area.min_y(),
        &|p| area.max_y() - p.y,
    ];
    let mut left = outline.to_vec();
    for inside in edges {
        let mut cut = Vec::new();
        for (i, &a) in left.iter().enumerate() {
            let b = left[(i + 1) % left.len()];
            let (x, y) = (inside(a), inside(b));
            if x >= 0.0 {
                cut.push(a);
            }
            if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) {
                cut.push(a + (b - a) * (x / (x - y)));
            }
        }
        left = cut;
    }
    left
}

/// The ends of `tracks`, some of `copper`'s, on pads with straight sides, each
/// with whether it leaves square; and how many small dips they have.
fn ends_and_dips(copper: &BoardCopper, tracks: &[Track]) -> (Vec<(Pt, bool)>, usize) {
    let mut ends = Vec::new();
    for track in tracks {
        let Some(t) = copper.tracks.iter().position(|x| x.id == track.id) else {
            continue;
        };
        let points = &track.points;
        let at = points.first().into_iter().chain(points.last());
        let square = leave_square(copper, t, points);
        ends.extend(at.zip(square).filter_map(|(at, is)| Some((*at, is?))));
    }
    (ends, tracks.iter().map(|t| dips(&t.points)).sum())
}
