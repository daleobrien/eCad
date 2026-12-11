//! **Re-route**: laying a track's route again with the new router. The
//! route is the one the router laid, or, for copper drawn by hand, the run
//! of tracks and vias from pad to pad the track is part of (one chain,
//! without branches). Its old copper is taken away first, so it's free to
//! go another way; if the board then joins its pads already (a pour round
//! them, say), nothing is laid in its place. Otherwise it goes the cheapest
//! way [`plan_connection`] finds: a track across, or short stubs and vias
//! to a pour.

use std::collections::HashMap;

use uuid::Uuid;

use super::{joined, plan_connection_along, Pours, Request};
use crate::board::{Board, CopperLayer, Track};
use crate::board_copper::BoardCopper;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::topo::Steer;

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
    /// The route record to take away, if the new router laid it.
    pub route: Option<Uuid>,
}

impl Reroute {
    /// Track `id`'s route on `board` (whose copper is `copper`): the route
    /// the new router laid, if it's as laid; else the hand-drawn run of
    /// tracks and vias it's part of, when that runs from one pad to
    /// another.
    pub fn of(board: &Board, copper: &BoardCopper, id: Uuid) -> Option<Reroute> {
        let track = board.tracks.iter().find(|t| t.id == id)?;
        if let Some(route) = board
            .routes
            .iter()
            .find(|r| r.tracks.contains(&id) && r.intact(board))
        {
            return Some(Reroute {
                from: route.from,
                to: route.to,
                width: route.width,
                tracks: route.tracks.clone(),
                vias: route.vias.clone(),
                route: Some(route.id),
            });
        }
        let mut run = Run {
            board,
            copper,
            tracks: vec![id],
            vias: Vec::new(),
        };
        let first = *track.points.first()?;
        let last = *track.points.last()?;
        let from = run.follow(track, first)?;
        let to = run.follow(track, last)?;
        (from.distance(to) > 1e-6).then_some(Reroute {
            from,
            to,
            width: track.width,
            tracks: run.tracks,
            vias: run.vias,
            route: None,
        })
    }

    /// Take its old copper (and route record) off the board on `page`.
    pub fn take_away(&self, drawing: &mut Drawing, page: usize) {
        if let Some(board) = drawing.pages[page].board.as_mut() {
            board.tracks.retain(|t| !self.tracks.contains(&t.id));
            board.vias.retain(|v| !self.vias.contains(&v.id));
            board.routes.retain(|r| Some(r.id) != self.route);
        }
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
    /// Follow the run on from `track`'s end `at` to the pad it ends on (its
    /// centre); `None` if it branches, stops short of a pad or loops.
    fn follow(&mut self, track: &'a Track, at: Pt) -> Option<Pt> {
        let (mut track, mut at) = (track, at);
        for _ in 0..MOST {
            if let Some(pad) = self.pad_at(at, track.layer) {
                return Some(pad);
            }
            let next = match self.via_at(at) {
                Some(via) => {
                    if self.vias.contains(&via.id) {
                        return None;
                    }
                    self.vias.push(via.id);
                    // A via in a pad ends the run there.
                    if let Some(pad) = self.pad_on_any(via.at) {
                        return Some(pad);
                    }
                    self.only(|t| {
                        t.id != track.id
                            && ends(t).any(|p| p.distance(via.at) <= via.diameter / 2.0)
                    })?
                }
                None => self.only(|t| {
                    t.id != track.id
                        && t.layer == track.layer
                        && ends(t).any(|p| p.distance(at) < MEET)
                })?,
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

    /// The one track `meets` picks out, if there's exactly one.
    fn only(&self, meets: impl Fn(&Track) -> bool) -> Option<&'a Track> {
        let board: &'a Board = self.board;
        let mut found = board.tracks.iter().filter(|t| meets(t));
        let first = found.next()?;
        found.next().is_none().then_some(first)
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
/// each, and stops it by saying not to go on. The board as it ends up, or
/// why one couldn't be laid.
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
        if !joined(&without, footprints, &mut pours, re.from, re.to) {
            let request = Request {
                from: re.from,
                from_layers: None,
                to: re.to,
                to_layers: None,
                width: Some(re.width),
            };
            let laying =
                plan_connection_along(&without, footprints, &netlist, &mut pours, request, steer)
                    .map_err(|why| why.reason)?;
            pours.put(&mut without, &laying);
        }
        if !step() {
            return Err(String::new());
        }
    }
    Ok(without)
}
