//! **Shorten**: Improve without the swaps ([`Improve::shorten`]). Each
//! route that's longer than it need be is taken up on its own, the worst
//! first, and laid again; the new way is kept when it costs less and the
//! whole board scores better. A route gone shorter leaves room for the
//! next, so it goes round again until none gets shorter. Then the poorest
//! are given the right of way ([`moves::right_of_way`]), and whenever that
//! helps it goes round once more.
//!
//! It never sets out to route a connection that was open, and moves no part
//! or pin. Asked for the whole board it trims dead copper first
//! ([`trim_dead_copper`]); asked for some routes it touches only those.
//!
//! [`Improve::shorten`]: super::Improve::shorten

use std::collections::HashSet;

use uuid::Uuid;

use super::whole::{board_of, length_of};
use super::{moves, BoardScore, Search, Stopped, Try};
use crate::band::Style;
use crate::board::Board;
use crate::engine::RouteEngine;
use crate::laid::LaidRoute;
use crate::model::Drawing;
use crate::suggest::reroute::{cheaper_way, Reroute};
use crate::trim::trim_dead_copper;
use crate::tuning;

/// The least a try must save to be kept, millimetres of track (vias and
/// bends charged as such).
const LEAST_MM: f64 = 0.05;

/// How far over its shortest a route is worth trying, millimetres.
const OVER_MM: f64 = 0.01;

/// How often each route is tried with each engine, about, for the steps
/// [`shorten_steps`] says.
const TRIES: usize = 8;

/// Which routes to shorten.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shorten {
    /// Only the routes these tracks and vias are part of; `None` for every
    /// route on the board.
    pub only: Option<HashSet<Uuid>>,
}

impl Shorten {
    /// The routes on `drawing`'s board it may lay again, going only by
    /// their records: just as the router laid them, from a pad to a pad.
    pub fn routes(&self, drawing: &Drawing) -> usize {
        let Some(board) = board_of(drawing) else {
            return 0;
        };
        let asked = |r: &LaidRoute| self.only.as_ref().is_none_or(|only| part_of(r, only));
        let routes = board.routes.iter();
        routes
            .filter(|r| between_pads(r) && asked(r) && r.intact(board))
            .count()
    }
}

/// The steps a [`Shorten`] gets unless told; 0 with nothing to shorten.
pub fn shorten_steps(
    drawing: &Drawing,
    shorten: &Shorten,
    engines: &[&'static dyn RouteEngine],
) -> usize {
    shorten.routes(drawing) * engines.len() * TRIES
}

/// Whether any of `ids` is `route`'s copper.
fn part_of(route: &LaidRoute, ids: &HashSet<Uuid>) -> bool {
    let mut own = route.tracks.iter().chain(&route.vias);
    own.any(|id| ids.contains(id))
}

fn between_pads(route: &LaidRoute) -> bool {
    route.from_pad.is_some() && route.to_pad.is_some()
}

/// The copper a run for some routes may take up: theirs, and whatever has
/// been laid since.
pub(super) struct Within {
    picked: HashSet<Uuid>,
    given: HashSet<Uuid>,
}

impl Within {
    /// The routes of `only` on the board in `given`.
    pub fn new(given: &Drawing, only: &HashSet<Uuid>) -> Self {
        let empty = Board::default();
        let board = board_of(given).unwrap_or(&empty);
        let picked = board.routes.iter().filter(|r| part_of(r, only));
        let tracks = board.tracks.iter().map(|t| t.id);
        Self {
            picked: picked
                .flat_map(|r| r.tracks.iter().chain(&r.vias).copied())
                .collect(),
            given: tracks.chain(board.vias.iter().map(|v| v.id)).collect(),
        }
    }

    pub fn has(&self, id: &Uuid) -> bool {
        self.picked.contains(id) || !self.given.contains(id)
    }
}

/// Whether `a` is shorter than `b`, and no worse by the rules or by what's
/// left open. The least that counts is a length, not a share of the board
/// as Improve's is: on a big board that would be most of a millimetre.
fn shorter(a: &BoardScore, b: &BoardScore) -> bool {
    let (new, old) = (a.cost(), b.cost());
    let whole = if a.reference > 1e-9 { a.reference } else { 1.0 };
    let saved = (old.quality - new.quality) * whole;
    new.unrouted <= old.unrouted
        && (new.clashes < old.clashes || (new.clashes == old.clashes && saved > LEAST_MM))
}

/// The routes on `now` worth laying again, the furthest over their
/// shortest first.
fn poor(now: &Try) -> Vec<LaidRoute> {
    let Some(board) = board_of(&now.drawing) else {
        return Vec::new();
    };
    let via_mm = tuning::current().cost.via_mm;
    let mut out: Vec<(f64, &LaidRoute)> = board
        .routes
        .iter()
        .filter(|r| between_pads(r))
        .filter(|r| {
            let mut own = r.tracks.iter().chain(&r.vias);
            own.all(|id| now.loose.contains(id))
        })
        .map(|r| {
            let own = board.tracks.iter().filter(|t| r.tracks.contains(&t.id));
            let length: f64 = own.map(length_of).sum();
            (length + via_mm * r.vias.len() as f64 - shortest(r), r)
        })
        .filter(|(over, _)| *over > OVER_MM)
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, r)| r.clone()).collect()
}

/// The shortest `route` could be with nothing in its way, in its style.
fn shortest(route: &LaidRoute) -> f64 {
    let by = route.to - route.from;
    let (long, short) = (by.x.abs().max(by.y.abs()), by.x.abs().min(by.y.abs()));
    match route.style {
        Style::AnyAngle | Style::Arcs => route.from.distance(route.to),
        Style::Diagonal => long + (std::f64::consts::SQRT_2 - 1.0) * short,
        Style::Square => long + short,
    }
}

impl Search<'_, '_> {
    /// The shortest board found from `start`, and whether tries were left.
    pub(super) fn shorten(&mut self, start: Try) -> (Try, bool) {
        let mut now = start;
        let whole_board = self.ask.shorten.is_some_and(|s| s.only.is_none());
        if whole_board && self.ask.from.is_none() {
            self.trim(&mut now);
        }
        // What's been tried on a board, so it isn't again.
        let mut tried: HashSet<(Uuid, &str, u64)> = HashSet::new();
        'again: loop {
            for engine in self.ask.engines {
                let mut gone_shorter = false;
                for route in poor(&now) {
                    if !tried.insert((route.id, engine.id(), now.mark)) {
                        continue;
                    }
                    match self.lay_again(&now, &route, *engine) {
                        Ok(Some(next)) => {
                            now = next;
                            gone_shorter = true;
                            self.tell_shorter(&now);
                        }
                        Ok(None) => {}
                        Err(Stopped) => return (now, true),
                    }
                }
                if gone_shorter {
                    continue 'again;
                }
            }
            let ways = board_of(&now.drawing)
                .map(|board| moves::right_of_way(board, &now.loose, &now.copper))
                .unwrap_or_default();
            for engine in self.ask.engines {
                for m in &ways {
                    if self.routings >= self.ask.budget {
                        return (now, true);
                    }
                    match self.make(&now, m, *engine) {
                        Ok(Some(next)) if shorter(&next.score, &now.score) => {
                            now = next;
                            self.tell_shorter(&now);
                            continue 'again;
                        }
                        Ok(_) => {}
                        Err(Stopped) => return (now, true),
                    }
                }
            }
            return (now, false);
        }
    }

    /// `now` without its dead copper, unless that's no better.
    fn trim(&mut self, now: &mut Try) {
        let mut drawing = now.drawing.clone();
        if trim_dead_copper(&mut drawing, self.ask.footprints).is_empty() {
            return;
        }
        let steps = vec!["Trim dead copper".to_string()];
        let next = Try::new(&self.whole, drawing, Vec::new(), steps);
        self.tries += 1;
        if shorter(&next.score, &now.score) {
            *now = next;
            self.tell_shorter(now);
        }
    }

    /// `route` on `now` laid again by `engine`, when that's shorter.
    fn lay_again(
        &mut self,
        now: &Try,
        route: &LaidRoute,
        engine: &'static dyn RouteEngine,
    ) -> Result<Option<Try>, Stopped> {
        // An earlier try of this round may have taken it up.
        let there = board_of(&now.drawing)
            .is_some_and(|b| b.routes.iter().any(|r| r.id == route.id) && route.intact(b));
        if !there {
            return Ok(None);
        }
        if self.routings >= self.ask.budget {
            return Err(Stopped);
        }
        self.routings += 1;
        if !(self.go_on)() {
            return Err(Stopped);
        }
        let again = Reroute::laid(route);
        // One that breaks a rule may go a longer way to put it right.
        let own = |id: &Uuid| again.tracks.contains(id) || again.vias.contains(id);
        let at_fault = now.breaks.iter().flatten().any(own);
        let (drawing, footprints) = (&now.drawing, self.ask.footprints);
        let Some(drawing) = cheaper_way(drawing, footprints, &again, engine, at_fault) else {
            return Ok(None);
        };
        self.tries += 1;
        let name = |pad: Option<crate::laid::PadRef>| {
            let pads = &now.copper.pads;
            let pad = pad.and_then(|p| {
                pads.iter()
                    .find(|q| q.placement == p.placement && q.index == p.pad)
            });
            pad.map_or_else(String::new, |p| format!("{}.{}", p.reference, p.number))
        };
        let mut steps = now.steps.clone();
        steps.push(format!(
            "Shorten {} to {}",
            name(route.from_pad),
            name(route.to_pad)
        ));
        let next = Try::new(&self.whole, drawing, Vec::new(), steps);
        Ok(shorter(&next.score, &now.score).then_some(next))
    }

    /// [`Search::tell`], once it's enough to be worth keeping.
    fn tell_shorter(&mut self, now: &Try) {
        if self.improved(now).better() {
            self.tell(now);
        }
    }
}
