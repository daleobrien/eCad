//! **Re-route**: laying a track's route again with the new router. The
//! route is the one the router laid, or, for copper drawn by hand, the run
//! of tracks and vias from pad to pad the track is part of (one chain,
//! without branches). Its old copper is taken away first, so it's free to
//! go another way; if the board then joins its pads already (a pour round
//! them, say), nothing is laid in its place. Otherwise it goes the cheapest
//! way [`plan_connection`] finds: a track across, or short stubs and vias
//! to a pour. The new way is kept only when it costs less than the old
//! (its length, vias and bends), unless the old copper breaks a rule that
//! laying it again could put right, or goes against the routing options
//! ([`super::rematch`]) where the new way doesn't. Fix faulty ([`reroute_each`]) lays its
//! routes again whatever they cost. Either way a route keeps its old copper
//! where another ends at a via of its and the new way would leave it loose.
//!
//! A run can also go from a pad into a pour of its net and stop there (a
//! stub, perhaps with a via at its end). Laid again, it joins the pad to a
//! pad that pour joins, the cheapest way: nothing when the pour now
//! reaches the pad itself, else a stub, a stub and a via, or a via in the
//! pad. The new way is kept only when it costs less than the old.

use std::collections::HashMap;

use uuid::Uuid;

use super::cost::bends;
use super::improve::new_with_fewer_turns;
use super::rematch::breaks_options;
use super::{end_pads, joined, plan_connection_along, Pours, Request, Why};
use crate::board::{Board, CopperLayer, Track};
use crate::board_copper::BoardCopper;
use crate::checks::{Fix, Issue};
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::polygon_contains;
use crate::geometry::Pt;
use crate::laid::{LaidRoute, Laying};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, outline_of, piece_contains};
use crate::topo::Steer;
use crate::tuning;

/// The most pieces a hand-drawn run is followed through.
const MOST: usize = 256;
/// How near two track ends are to meet, millimetres.
const MEET: f64 = 1e-3;

/// What laying a track's route again takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Reroute {
    /// The pads it runs between (their centres).
    pub from: Pt,
    pub to: Pt,
    pub width: f64,
    /// The copper to take away first.
    pub tracks: Vec<Uuid>,
    pub vias: Vec<Uuid>,
    /// When it runs from the pad at `from` into a pour and stops there
    /// (`to` is where), rather than to another pad.
    pub pour: Option<PourEnd>,
    /// The route record to take away, if the new router laid it.
    pub route: Option<Uuid>,
}

/// Where a run from a pad stops in a pour.
#[derive(Clone, Debug, PartialEq)]
pub struct PourEnd {
    /// The layers its last piece is on: its track's, or each a via is on.
    pub layers: Vec<CopperLayer>,
    /// What it costs as it is: its length, and a via's cost for each via.
    pub cost: f64,
}

/// Where following a run stopped.
enum Stop {
    /// At a pad (its centre).
    Pad(Pt),
    /// Short of a pad, at a track's end or a via, on these layers.
    Loose(Pt, Vec<CopperLayer>),
}

impl Reroute {
    /// Track `id`'s route on `board` (whose copper, pours filled, is
    /// `copper`): the route the new router laid, if it's as laid; else the
    /// hand-drawn run of tracks and vias it's part of, when that runs from
    /// one pad to another, or from a pad into copper that joins it to
    /// another pad (a pour).
    pub fn of(board: &Board, copper: &BoardCopper, id: Uuid) -> Option<Reroute> {
        let track = board.tracks.iter().find(|t| t.id == id)?;
        if let Some(route) = board
            .routes
            .iter()
            .find(|r| r.tracks.contains(&id) && r.intact(board))
        {
            return Some(Reroute::laid(route));
        }
        let mut run = Run {
            board,
            copper,
            tracks: vec![id],
            vias: Vec::new(),
        };
        let first = *track.points.first()?;
        let last = *track.points.last()?;
        let (from, to, pour) = match (run.follow(track, first)?, run.follow(track, last)?) {
            (Stop::Pad(a), Stop::Pad(b)) => (a, b, None),
            (Stop::Pad(a), Stop::Loose(b, layers)) | (Stop::Loose(b, layers), Stop::Pad(a)) => {
                if !run.in_pour(a, b, &layers) || !run.joins_another_pad(id, a) {
                    return None;
                }
                let cost = run.cost();
                (a, b, Some(PourEnd { layers, cost }))
            }
            _ => return None,
        };
        (from.distance(to) > 1e-6).then_some(Reroute {
            from,
            to,
            width: track.width,
            tracks: run.tracks,
            vias: run.vias,
            pour,
            route: None,
        })
    }

    /// The route `route` records, as the router laid it.
    pub(super) fn laid(route: &LaidRoute) -> Reroute {
        Reroute {
            from: route.from,
            to: route.to,
            width: route.width,
            tracks: route.tracks.clone(),
            vias: route.vias.clone(),
            pour: None,
            route: Some(route.id),
        }
    }

    /// Take its old copper (and route record) off the board on `page`. A
    /// via of it that another track still meets stays: another route
    /// reuses it (a via in a pad joins that pad on every layer), and the
    /// route laid again reuses it too.
    pub fn take_away(&self, drawing: &mut Drawing, page: usize) {
        if let Some(board) = drawing.pages[page].board.as_mut() {
            board.tracks.retain(|t| !self.tracks.contains(&t.id));
            let tracks = &board.tracks;
            let used = |v: &crate::board::Via| {
                tracks.iter().any(|t| {
                    v.on(t.layer)
                        && t.points
                            .iter()
                            .any(|p| p.distance(v.at) <= v.diameter / 2.0)
                })
            };
            board.vias.retain(|v| !self.vias.contains(&v.id) || used(v));
            board.routes.retain(|r| Some(r.id) != self.route);
        }
    }

    /// Put its old copper (and route record) on the board on `page` of
    /// `to` back as it was in `from`.
    pub fn put_back(&self, from: &Drawing, to: &mut Drawing, page: usize) {
        let (Some(old), Some(board)) = (
            from.pages[page].board.as_ref(),
            to.pages[page].board.as_mut(),
        ) else {
            return;
        };
        let tracks = old.tracks.iter().filter(|t| self.tracks.contains(&t.id));
        board.tracks.extend(tracks.cloned());
        // A via [`Reroute::take_away`] left (another track met it) is
        // there already.
        let vias: Vec<_> = old
            .vias
            .iter()
            .filter(|v| self.vias.contains(&v.id) && !board.vias.iter().any(|b| b.id == v.id))
            .cloned()
            .collect();
        board.vias.extend(vias);
        let route = old.routes.iter().filter(|r| Some(r.id) == self.route);
        board.routes.extend(route.cloned());
    }

    /// Whether it runs between `a` and `b` (either way round).
    pub fn joins(&self, a: Pt, b: Pt) -> bool {
        const NEAR: f64 = 1e-3;
        (self.from.distance(a) < NEAR && self.to.distance(b) < NEAR)
            || (self.from.distance(b) < NEAR && self.to.distance(a) < NEAR)
    }
}

/// A hand-drawn run being followed, and the copper in it so far.
struct Run<'a> {
    board: &'a Board,
    copper: &'a BoardCopper,
    tracks: Vec<Uuid>,
    vias: Vec<Uuid>,
}

impl<'a> Run<'a> {
    /// Follow the run on from `track`'s end `at` to where it stops: the
    /// pad it ends on, or a track's end or via short of one; `None` if it
    /// branches or loops.
    fn follow(&mut self, track: &'a Track, at: Pt) -> Option<Stop> {
        let (mut track, mut at) = (track, at);
        for _ in 0..MOST {
            if let Some(pad) = self.pad_at(at, track.layer) {
                return Some(Stop::Pad(pad));
            }
            let next = match self.via_at(at) {
                Some(via) => {
                    if self.vias.contains(&via.id) {
                        return None;
                    }
                    self.vias.push(via.id);
                    // A via in a pad ends the run there.
                    if let Some(pad) = self.pad_on_any(via.at) {
                        return Some(Stop::Pad(pad));
                    }
                    let next = self.only(|t| {
                        t.id != track.id
                            && ends(t).any(|p| p.distance(via.at) <= via.diameter / 2.0)
                    })?;
                    match next {
                        Some(next) => next,
                        None => {
                            let layers = self.board.layers();
                            let on = layers.into_iter().filter(|l| via.on(*l)).collect();
                            return Some(Stop::Loose(via.at, on));
                        }
                    }
                }
                None => {
                    let next = self.only(|t| {
                        t.id != track.id
                            && t.layer == track.layer
                            && ends(t).any(|p| p.distance(at) < MEET)
                    })?;
                    match next {
                        Some(next) => next,
                        // Ending on another track's middle is a branch.
                        None if self.lands_on_track(track, at) => return None,
                        None => return Some(Stop::Loose(at, vec![track.layer])),
                    }
                }
            };
            if self.tracks.contains(&next.id) {
                return None;
            }
            self.tracks.push(next.id);
            // On from its far end: the end away from where it was met.
            let far = ends(next).max_by(|p, q| p.distance(at).total_cmp(&q.distance(at)))?;
            track = next;
            at = far;
        }
        None
    }

    /// The track `meets` picks out: `Some(None)` when it picks none,
    /// `None` when it picks more than one.
    fn only(&self, meets: impl Fn(&Track) -> bool) -> Option<Option<&'a Track>> {
        let board: &'a Board = self.board;
        let mut found = board.tracks.iter().filter(|t| meets(t));
        let Some(first) = found.next() else {
            return Some(None);
        };
        found.next().is_none().then_some(Some(first))
    }

    /// Whether `at`, an end of `track`, lands on another track on its
    /// layer.
    fn lands_on_track(&self, track: &Track, at: Pt) -> bool {
        self.board
            .tracks
            .iter()
            .any(|t| t.id != track.id && t.layer == track.layer && Netlist::is_on(at, &t.points))
    }

    /// Whether `at` is inside a pour of the net of the pad at `pad`, on
    /// one of `layers`.
    fn in_pour(&self, pad: Pt, at: Pt, layers: &[CopperLayer]) -> bool {
        let copper = self.copper;
        let Some(net) = copper
            .pads
            .iter()
            .filter(|p| p.center.distance(pad) < 1e-6)
            .find_map(|p| p.net)
        else {
            return false;
        };
        self.board
            .zones
            .iter()
            .zip(&copper.zone_nets)
            .any(|(zone, n)| {
                *n == Some(net)
                    && layers.contains(&zone.layer)
                    && polygon_contains(outline_of(zone, self.board), at)
            })
    }

    /// Whether track `id`'s copper joins a pad besides the one at `pad`.
    fn joins_another_pad(&self, id: Uuid, pad: Pt) -> bool {
        let copper = self.copper;
        let Some(t) = copper.tracks.iter().position(|t| t.id == id) else {
            return false;
        };
        let group = copper.group[copper.track_base() + t];
        copper
            .pads
            .iter()
            .enumerate()
            .any(|(i, p)| copper.group[i] == group && p.center.distance(pad) > 1e-6)
    }

    /// What the run costs: its length, and a via's cost for each via.
    fn cost(&self) -> f64 {
        let length: f64 = self
            .board
            .tracks
            .iter()
            .filter(|t| self.tracks.contains(&t.id))
            .flat_map(|t| t.points.windows(2))
            .map(|w| w[0].distance(w[1]))
            .sum();
        length + tuning::current().topo.via_cost * self.vias.len() as f64
    }

    fn via_at(&self, at: Pt) -> Option<&'a crate::board::Via> {
        let board: &'a Board = self.board;
        board
            .vias
            .iter()
            .find(|v| v.at.distance(at) <= v.diameter / 2.0)
    }

    fn pad_at(&self, at: Pt, layer: CopperLayer) -> Option<Pt> {
        self.copper
            .pads
            .iter()
            .find(|pad| pad.has_layer(layer) && pad.contains(at))
            .map(|pad| pad.center)
    }

    fn pad_on_any(&self, at: Pt) -> Option<Pt> {
        self.copper
            .pads
            .iter()
            .find(|pad| !pad.unplated && pad.contains(at))
            .map(|pad| pad.center)
    }
}

/// A track's two ends.
fn ends(track: &Track) -> impl Iterator<Item = Pt> + '_ {
    track
        .points
        .first()
        .into_iter()
        .chain(track.points.last())
        .copied()
}

/// `list` laid again in turn on a copy of the board in `drawing`, each
/// with its old copper taken away first; a route whose pads the board
/// joins without it (by a pour) is just taken away. `step` is called after
/// each, and stops it by saying not to go on. A route whose new way costs
/// no less keeps its old copper, unless that breaks a rule ([`faulty`]).
/// The board as it ends up, or why one couldn't be laid.
pub fn reroute(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    list: &[Reroute],
    step: &mut dyn FnMut() -> bool,
) -> Result<Drawing, String> {
    reroute_using(drawing, footprints, list, None, step)
}

/// [`reroute`], each laid by `engine` (`None` is the default engine).
pub fn reroute_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    list: &[Reroute],
    engine: Option<&'static dyn RouteEngine>,
    step: &mut dyn FnMut() -> bool,
) -> Result<Drawing, String> {
    let steer = Steer::default().with_engine(engine);
    let page = drawing
        .board_page_index()
        .ok_or_else(|| "There's no board".to_string())?;
    let mut without = drawing.clone();
    for re in list {
        re.take_away(&mut without, page);
    }
    let netlist = Netlist::new(&without);
    let mut pours = Pours::default();
    for re in list {
        let old = Some(Old {
            drawing,
            page,
            judge: true,
        });
        let keep = relay(
            &mut without,
            footprints,
            &netlist,
            &mut pours,
            re,
            steer,
            old,
        )
        .map_err(|why| why.reason)?;
        if keep {
            re.put_back(drawing, &mut without, page);
            pours = Pours::default();
        }
        if !step() {
            return Err(String::new());
        }
    }
    Ok(new_with_fewer_turns(drawing, without, footprints))
}

/// `re` laid again by `engine` on the board in `drawing`, when that costs
/// less than its old copper, or at any cost with `any_cost`. `None` when it
/// doesn't, or there's no way. Whether either breaks a rule is the
/// caller's to judge.
pub(super) fn cheaper_way(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    re: &Reroute,
    engine: &'static dyn RouteEngine,
    any_cost: bool,
) -> Option<Drawing> {
    let steer = Steer::default().with_engine(Some(engine));
    let page = drawing.board_page_index()?;
    let mut now = drawing.clone();
    re.take_away(&mut now, page);
    let netlist = Netlist::new(&now);
    let mut pours = Pours::default();
    let old = (!any_cost).then_some(Old {
        drawing,
        page,
        judge: false,
    });
    match relay(&mut now, footprints, &netlist, &mut pours, re, steer, old) {
        Ok(false) => Some(now),
        _ => None,
    }
}

/// The board with a run's old copper on it, to compare its new way with.
#[derive(Clone, Copy)]
struct Old<'a> {
    drawing: &'a Drawing,
    page: usize,
    /// Whether old copper that breaks a rule goes whatever the new costs
    /// ([`faulty`]).
    judge: bool,
}

/// [`lay_again`], except that a via of its old copper another route ends
/// at must still be joined to it after: if not, `now` is left as it was,
/// and the old copper is to be kept (`true`), or with no `old` to judge
/// it by, that's why there's no way.
fn relay(
    now: &mut Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    re: &Reroute,
    steer: Steer<'_>,
    old: Option<Old<'_>>,
) -> Result<bool, Why> {
    let page = now.board_page_index();
    let board = page.and_then(|page| now.pages[page].board.as_ref());
    let shared: Vec<Uuid> = board
        .into_iter()
        .flat_map(|board| &board.vias)
        .filter(|via| re.vias.contains(&via.id))
        .map(|via| via.id)
        .collect();
    if shared.is_empty() {
        return lay_again(now, footprints, netlist, pours, re, steer, old);
    }
    let before = now.clone();
    if lay_again(now, footprints, netlist, pours, re, steer, old)? {
        return Ok(true);
    }
    let copper = pours.with_copper(now, footprints).1;
    let first_via = copper.track_base() + copper.tracks.len();
    let vias = || copper.vias.iter().enumerate();
    let end = end_pads(copper, re.from, re.to).0.or_else(|| {
        let at = vias().find(|(_, via)| via.at.distance(re.from) < 1e-6);
        at.map(|(v, _)| first_via + v)
    });
    let joined = end.is_some_and(|end| {
        vias()
            .filter(|(_, via)| shared.contains(&via.id))
            .all(|(v, _)| copper.group[first_via + v] == copper.group[end])
    });
    if joined {
        return Ok(false);
    }
    *now = before;
    pours.changed();
    match old {
        Some(_) => Ok(true),
        None => Err(Why::plain("Another route ends at its via")),
    }
}

/// Lay `re` again on `now` (its old copper already taken away): nothing
/// when the board joins its ends without it, else the cheapest way. A run
/// into a pour joins its pad to the nearest pad that pour joins, and is
/// laid only when that costs less than it did: `true` says to keep the old
/// copper (put it back). So is a run between pads when `old` is given.
fn lay_again(
    now: &mut Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    pours: &mut Pours,
    re: &Reroute,
    steer: Steer<'_>,
    old: Option<Old<'_>>,
) -> Result<bool, Why> {
    let to = match &re.pour {
        None => re.to,
        Some(end) => pour_pad(now, footprints, pours, re.from, re.to, &end.layers)
            .ok_or_else(|| Why::plain("The pour it runs into joins no other pad"))?,
    };
    if joined(now, footprints, pours, re.from, to) {
        return Ok(false);
    }
    let request = Request {
        from: re.from,
        from_layers: None,
        to,
        to_layers: None,
        width: Some(re.width),
    };
    let laying = plan_connection_along(now, footprints, netlist, pours, request, steer)?;
    if let Some(end) = &re.pour {
        if super::cost(&laying) >= end.cost - 1e-6 {
            return Ok(true);
        }
    } else if let Some(old) = old {
        let new_cost = way_cost(&laying.tracks, laying.vias.len());
        let old_way = old_cost(old.drawing, now, old.page, re);
        if new_cost >= old_way - 1e-6
            && new_cost >= old_way + own_way_worth(now, footprints, netlist, &laying, re, &old)
        {
            if !old.judge {
                return Ok(true);
            }
            // Judged beside what's been laid since, which may be in its way.
            let mut back = now.clone();
            re.put_back(old.drawing, &mut back, old.page);
            // Nor may it stay for being cheaper when it goes against the
            // routing options, and the new way doesn't.
            let vias: Vec<Uuid> = laying.vias.iter().map(|v| v.id).collect();
            let tracks: Vec<Uuid> = laying.tracks.iter().map(|t| t.id).collect();
            let mut new = now.clone();
            super::put(&mut new, &laying);
            let against = breaks_options(&back, footprints, &re.tracks, &re.vias)
                && !breaks_options(&new, footprints, &tracks, &vias);
            if !against && !faulty(&back, footprints, re) {
                return Ok(true);
            }
        }
    }
    pours.put(now, &laying);
    Ok(false)
}

/// What a way between two pads costs, millimetres: its length, its vias
/// as the router charges them, and its bends as Best of all does (so a
/// staircase loses to one bend, though it's no longer).
pub(super) fn way_cost(tracks: &[Track], vias: usize) -> f64 {
    let length: f64 = tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    let (all, sharp) = bends(tracks);
    let tuning = tuning::current();
    length
        + tuning.topo.via_cost * vias as f64
        + tuning.cost.bend_mm * all as f64
        + tuning.cost.sharp_mm * sharp as f64
}

/// What `re`'s copper on the board in `old` costs. A via of it still on
/// `now`, with its copper taken away, serves another route too: free.
fn old_cost(old: &Drawing, now: &Drawing, page: usize, re: &Reroute) -> f64 {
    let (Some(old), Some(now)) = (&old.pages[page].board, &now.pages[page].board) else {
        return f64::INFINITY;
    };
    let tracks: Vec<Track> = old
        .tracks
        .iter()
        .filter(|t| re.tracks.contains(&t.id))
        .cloned()
        .collect();
    let shared = |id: &Uuid| now.vias.iter().any(|v| v.id == *id);
    way_cost(&tracks, re.vias.iter().filter(|id| !shared(id)).count())
}

/// What `laying`, a way through the pour, is worth over `re`'s old copper for
/// the pads that no longer share a way into it ([`super::sharing`]),
/// millimetres. 0 for a way that isn't through a pour.
fn own_way_worth(
    now: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    laying: &Laying,
    re: &Reroute,
    old: &Old<'_>,
) -> f64 {
    let tuning = tuning::current();
    if laying.route.to_pad.is_some() || tuning.cost.shared_pour <= 0.0 {
        return 0.0;
    }
    let shared = |drawing: &Drawing| {
        let fills = fill_board_with(drawing, footprints, netlist, None);
        let copper = BoardCopper::with_netlist(drawing, footprints, Some(&fills), netlist);
        let board = drawing.pages[old.page].board.as_ref();
        board.map_or(0, |board| {
            super::sharing(drawing, netlist, board, &copper, &fills).pads
        })
    };
    let (mut before, mut after) = (now.clone(), now.clone());
    re.put_back(old.drawing, &mut before, old.page);
    super::put(&mut after, laying);
    let fewer = shared(&before) as f64 - shared(&after) as f64;
    fewer * tuning.cost.shared_pour * tuning.topo.via_cost
}

/// Whether Design Check finds something wrong with `re`'s copper on the
/// board in `drawing` that laying it again could put right. Too narrow
/// isn't: it's laid again as wide as it was.
fn faulty(drawing: &Drawing, footprints: &HashMap<String, Footprint>, re: &Reroute) -> bool {
    // A problem lists its tracks; its key names its vias.
    let names_a_via = |issue: &Issue| {
        let mut ids = issue.key.split(':').filter_map(|part| part.parse().ok());
        ids.any(|id: Uuid| re.vias.contains(&id))
    };
    crate::checks::run(drawing, footprints, None)
        .open
        .iter()
        .filter(|issue| !matches!(issue.fix, Some(Fix::WidenTrack { .. })))
        .any(|issue| {
            issue.tracks.iter().any(|id| re.tracks.contains(id))
                || (issue.is_error() && names_a_via(issue))
        })
}

/// The pad nearest `from` (other than the one there) that the piece of
/// its net's pour holding `at`, on one of `layers`, joins: one it covers,
/// or one joined to copper it covers (a pour keeps back from its pads,
/// so it often joins them through a track or via). Its centre.
fn pour_pad(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    pours: &mut Pours,
    from: Pt,
    at: Pt,
    layers: &[CopperLayer],
) -> Option<Pt> {
    let (fills, copper) = pours.with_copper(drawing, footprints);
    let net = copper
        .pads
        .iter()
        .filter(|p| p.center.distance(from) < 1e-6)
        .find_map(|p| p.net)?;
    let mut best: Option<Pt> = None;
    for fill in fills
        .iter()
        .filter(|f| f.net == Some(net) && layers.contains(&f.layer))
    {
        for piece in fill.shapes.iter().filter(|piece| piece_contains(piece, at)) {
            let groups: Vec<usize> = copper
                .touching(piece, fill.layer)
                .into_iter()
                .map(|i| copper.group[i])
                .collect();
            let pads = copper
                .pads
                .iter()
                .enumerate()
                .filter(|(i, _)| groups.contains(&copper.group[*i]))
                .map(|(_, pad)| pad.center)
                .filter(|c| c.distance(from) > 1e-6);
            for c in pads {
                if best.is_none_or(|b| c.distance(from) < b.distance(from)) {
                    best = Some(c);
                }
            }
        }
    }
    best
}

/// The routes to lay again to put `issues` right: the route of each track
/// a problem names (see [`Reroute::of`]), once each, at least as wide as a
/// problem asks. A track that isn't part of a run from a pad to another
/// pad or into a pour is left out.
pub fn for_issues(board: &Board, copper: &BoardCopper, issues: &[Issue]) -> Vec<Reroute> {
    let mut out: Vec<Reroute> = Vec::new();
    for issue in issues {
        let wider = match issue.fix {
            Some(Fix::WidenTrack { width, .. }) => width,
            _ => 0.0,
        };
        for id in &issue.tracks {
            if let Some(re) = out.iter_mut().find(|re| re.tracks.contains(id)) {
                re.width = re.width.max(wider);
                continue;
            }
            if let Some(mut re) = Reroute::of(board, copper, *id) {
                re.width = re.width.max(wider);
                out.push(re);
            }
        }
    }
    out
}

/// The tracks to widen where they are to put `issues` right: each a
/// problem says is too narrow that `list` doesn't lay again (a track in a
/// branching run, say), widest asked for, once each.
pub fn widenings(issues: &[Issue], list: &[Reroute]) -> Vec<Fix> {
    let mut out: Vec<(Uuid, f64)> = Vec::new();
    for issue in issues {
        let Some(Fix::WidenTrack { track, width }) = issue.fix else {
            continue;
        };
        if list.iter().any(|re| re.tracks.contains(&track)) {
            continue;
        }
        match out.iter_mut().find(|(id, _)| *id == track) {
            Some((_, w)) => *w = w.max(width),
            None => out.push((track, width)),
        }
    }
    out.into_iter()
        .map(|(track, width)| Fix::WidenTrack { track, width })
        .collect()
}

/// Each of `widen` (tracks to widen, from [`widenings`]) made on the board
/// in `drawing`, unless the wider track would then break a rule it didn't
/// before (too close to other copper, say): how many were widened, and
/// how many were left as they were.
pub fn widen_where_clear(
    drawing: &mut Drawing,
    footprints: &HashMap<String, Footprint>,
    widen: &[Fix],
) -> (usize, usize) {
    let errors = |d: &Drawing, track: Uuid| {
        crate::checks::run(d, footprints, None)
            .open
            .iter()
            .filter(|i| i.is_error() && i.tracks.contains(&track))
            .count()
    };
    let (mut widened, mut left) = (0, 0);
    for fix in widen {
        let Fix::WidenTrack { track, .. } = fix else {
            continue;
        };
        let mut tried = drawing.clone();
        if !fix.apply(&mut tried) {
            continue;
        }
        if errors(&tried, *track) > errors(drawing, *track) {
            left += 1;
        } else {
            *drawing = tried;
            widened += 1;
        }
    }
    (widened, left)
}

/// [`reroute_using`], except that a run between pads is laid again
/// whatever it costs, and one that can't be laid keeps its old copper and
/// the rest go on: the board as it ends up, and for each one
/// kept, its place in `list` and why. `None` when `step` stopped it.
pub fn reroute_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    list: &[Reroute],
    engine: Option<&'static dyn RouteEngine>,
    step: &mut dyn FnMut() -> bool,
) -> Option<(Drawing, Vec<(usize, String)>)> {
    let steer = Steer::default().with_engine(engine);
    let Some(page) = drawing.board_page_index() else {
        return Some((drawing.clone(), Vec::new()));
    };
    let mut now = drawing.clone();
    for re in list {
        re.take_away(&mut now, page);
    }
    let netlist = Netlist::new(&now);
    let mut pours = Pours::default();
    let mut kept = Vec::new();
    for (i, re) in list.iter().enumerate() {
        match relay(&mut now, footprints, &netlist, &mut pours, re, steer, None) {
            Ok(false) => {}
            Ok(true) => {
                re.put_back(drawing, &mut now, page);
                pours = Pours::default();
            }
            Err(why) => {
                re.put_back(drawing, &mut now, page);
                // The board changed under the fills.
                pours = Pours::default();
                kept.push((i, why.reason));
            }
        }
        if !step() {
            return None;
        }
    }
    Some((now, kept))
}
