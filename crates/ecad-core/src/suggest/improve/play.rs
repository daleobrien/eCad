//! The free play in routes ([`free_play`]): how many have a piece that could
//! lie elsewhere, or a bend that could go the other way round, for the same
//! length and bends and clear of other copper. A board's score can't tell
//! such ways apart, which is what lets tracks be made neater for nothing
//! (`docs/neat_plan.md`). [`slid_at_random`] uses it all by chance: a board as
//! good but for its looks, to try a measure of neatness on.
//!
//! Only routes a move may take up count ([`super::whole::loose`]), and those
//! at 45°. Each is looked at with all the rest where they are.

use std::collections::HashMap;

use super::whole::{board_of, loose};
use crate::band::{turns, Style};
use crate::board::Track;
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::geometry::{path_length, Pt};
use crate::laid::record_again;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::random::Random;
use crate::route::{bends, Router};

/// How finely a piece is slid, millimetres.
const STEP: f64 = 0.1;
/// The least slide worth counting, millimetres.
const LEAST: f64 = 0.2;
/// How much longer counts as no longer, millimetres: rounding only.
pub(super) const SAME_LENGTH: f64 = 1e-6;

/// The free play in a board's routes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreePlay {
    /// The routes looked at.
    pub routes: usize,
    /// Those with a piece that could slide or a bend that could flip.
    pub free: usize,
    /// How far the pieces could slide in all, millimetres.
    pub slide: f64,
    /// The bends that could flip.
    pub flips: usize,
}

/// The free play in the routes on `drawing`'s board.
pub fn free_play(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> FreePlay {
    let mut play = FreePlay::default();
    let Some((router, routes)) = movable(drawing, footprints) else {
        return play;
    };
    for tracks in routes {
        play.routes += 1;
        let mut free = false;
        for track in &tracks {
            for i in 1..track.points.len().saturating_sub(2) {
                let slide =
                    slides(&track.points, i, &clear(&router, track)).map_or(0.0, |(a, b)| b - a);
                if slide >= LEAST {
                    play.slide += slide;
                    free = true;
                }
            }
            for i in 1..track.points.len().saturating_sub(1) {
                if flipped(&track.points, i, &clear(&router, track)).is_some() {
                    play.flips += 1;
                    free = true;
                }
            }
        }
        play.free += usize::from(free);
    }
    play
}

/// `drawing` with every route's free pieces slid and bends flipped by chance
/// from `seed`, each clear of all there is by then.
pub fn slid_at_random(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    seed: u64,
) -> Drawing {
    let mut out = drawing.clone();
    let mut random = Random(seed);
    let Some((mut router, routes)) = movable(drawing, footprints) else {
        return out;
    };
    let mut moved: HashMap<_, Vec<Pt>> = HashMap::new();
    for mut track in routes.into_iter().flatten() {
        for i in 1..track.points.len().saturating_sub(1) {
            let flip =
                flipped(&track.points, i, &clear(&router, &track)).filter(|_| random.one_in(2));
            if let Some(points) = flip {
                track.points = points;
                router.shift(std::slice::from_ref(&track), &[]);
            }
        }
        for i in 1..track.points.len().saturating_sub(2) {
            let play = slides(&track.points, i, &clear(&router, &track));
            if let Some((a, b)) = play {
                let by = a + (b - a) * random.unit();
                track.points = slid(&track.points, i, by);
                router.shift(std::slice::from_ref(&track), &[]);
            }
        }
        moved.insert(track.id, track.points);
    }
    let page = drawing.board_page_index();
    let Some(board) = page.and_then(|page| out.pages[page].board.as_mut()) else {
        return out;
    };
    for track in &mut board.tracks {
        if let Some(points) = moved.get(&track.id) {
            track.points.clone_from(points);
        }
    }
    for route in &mut board.routes {
        if route.tracks.iter().any(|id| moved.contains_key(id)) {
            *route = record_again(&router, route, &board.tracks, &board.vias);
        }
    }
    out
}

/// A router over `drawing`'s board, and the tracks of each route that may
/// move.
fn movable(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
) -> Option<(Router, Vec<Vec<Track>>)> {
    let board = board_of(drawing)?;
    let router = Router::new(drawing, footprints)?;
    let copper = BoardCopper::new(drawing, footprints);
    let may = loose(drawing, &Netlist::new(drawing), &copper, board);
    let by_id: HashMap<_, &Track> = board.tracks.iter().map(|t| (t.id, t)).collect();
    let routes = board
        .routes
        .iter()
        .filter(|r| r.style == Style::Diagonal && r.tracks.iter().all(|t| may.contains(t)))
        .map(|r| {
            let own = r.tracks.iter().filter_map(|id| by_id.get(id));
            own.map(|&t| t.clone()).collect::<Vec<_>>()
        })
        .filter(|tracks| !tracks.is_empty())
        .collect();
    Some((router, routes))
}

/// How far the piece from corner `i` of `p` to the next can slide back (0 or
/// less) and on along the pieces either side, while it `fits`; `None` where
/// those don't run the same way, as sliding it would then change the length.
fn slides(p: &[Pt], i: usize, fits: &dyn Fn(&[Pt]) -> bool) -> Option<(f64, f64)> {
    let (before, after) = (p[i] - p[i - 1], p[i + 2] - p[i + 1]);
    let way = before.unit()?;
    if way.dot(after.unit()?) < 1.0 - 1e-9 {
        return None;
    }
    let far = |most: f64, sign: f64| {
        let mut at = 0.0;
        while at < most {
            // Never quite to the next corner: there'd be a bend less.
            let next = (at + STEP).min(most);
            if !fits(&slid(p, i, next * sign)) {
                break;
            }
            at = next;
        }
        at * sign
    };
    let room = |piece: Pt| (piece.length() - STEP).max(0.0);
    Some((far(room(before), -1.0), far(room(after), 1.0)))
}

/// Places worth sliding the piece from corner `i` of `p` to, by how far:
/// either end of its play, the middle, and those `in_line` gives that are in
/// between and fit.
pub(super) fn places(
    p: &[Pt],
    i: usize,
    fits: &dyn Fn(&[Pt]) -> bool,
    in_line: impl FnOnce() -> Vec<f64>,
) -> Vec<f64> {
    let Some((a, b)) = slides(p, i, fits).filter(|(a, b)| b - a >= LEAST) else {
        return Vec::new();
    };
    let mut found = vec![a, b, (a + b) / 2.0];
    found.extend(in_line().into_iter().filter(|by| (a..=b).contains(by)));
    found.sort_by(f64::total_cmp);
    found.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    // It stands at 0 already, and only every `STEP` was looked at.
    found.retain(|by| by.abs() > 1e-6 && fits(&slid(p, i, *by)));
    found
}

/// `points` with the piece from corner `i` slid `by` along the one before it.
pub(super) fn slid(points: &[Pt], i: usize, by: f64) -> Vec<Pt> {
    let mut out = points.to_vec();
    if let Some(way) = (points[i] - points[i - 1]).unit() {
        out[i] += way * by;
        out[i + 1] += way * by;
    }
    out
}

/// `p` with the bend at corner `i` the other way round, if that's as short,
/// has as many bends and `fits`.
pub(super) fn flipped(p: &[Pt], i: usize, fits: &dyn Fn(&[Pt]) -> bool) -> Option<Vec<Pt>> {
    let was = turns(p);
    bends(p[i - 1], p[i + 1])
        .into_iter()
        .filter(|way| way.len() == 2 && way[0].distance(p[i]) > LEAST)
        .map(|way| {
            let mut points = p.to_vec();
            points[i] = way[0];
            points
        })
        .find(|points| {
            let now = turns(points);
            path_length(points) <= path_length(p) + SAME_LENGTH
                && now.0 == was.0
                && now.1 <= was.1 + 1e-6
                && fits(points)
        })
}

/// Whether `track` would be clear of other copper and the edge at some points.
fn clear<'a>(router: &'a Router, track: &'a Track) -> impl Fn(&[Pt]) -> bool + 'a {
    let copper = router.copper();
    let at = copper.tracks.iter().position(|t| t.id == track.id);
    let start = at.map(|at| router.start_of(copper.track_base() + at));
    move |points| {
        let (half, from, way) = (track.width / 2.0, points[0], &points[1..]);
        let to = points[points.len() - 1];
        start.is_some_and(|start| {
            router
                .in_the_way(start, track.layer, half, from, way, to)
                .is_none()
        }) && router.clear_of_edge(half, from, way)
    }
}
