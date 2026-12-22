//! Candidates (P6): the connections asked for routed two or three ways, to
//! compare before choosing one. Each way is the new router's, round the
//! ones before as Suggest does, but in another order or steered onto
//! another layer:
//!
//! - **Shortest first**: the short hops first, so they take the direct ways.
//! - **Longest first**: the long runs first, so they get the open space.
//! - **Bottom first** (two or more layers): every track steered onto the
//!   bottom layer, leaving the top for parts and short hops.
//!
//! Each is scored on how many it routed, their length, their vias, their
//! bends, the worst detour, and the closest any of its copper comes to
//! another net's beyond the gap it needs (its rule margin), and given a
//! [`Cost`] that puts them in order ([`super::cost`]). Two ways that lay
//! the same copper are shown once.
//!
//! [`candidates_every`] runs every engine with every order, for Compare's
//! **Best of all**, and each way that leaves something unrouted again with
//! rip-up ("… · Rip-up", [`super::suggest_rip_up`]), carrying on from the
//! plain way rather than routing it again; then **Bus** where the
//! connections include a bundle ([`super::suggest_bus`]); then, unless a
//! way routed everything and broke no rule, **PathFinder**
//! ([`super::suggest_negotiated`]); then, where still none did and a
//! connection the best way left unrouted another way routed, **Tree
//! search** ([`super::suggest_mcts`]). [`best_first`] puts candidates best
//! first.

use std::collections::{HashMap, HashSet};

use super::breaks;
use super::cost::{bends, ranked, Cost, Figures};
use super::rip_up::Pass;
use super::{
    bus_bundles, suggest_bus, suggest_mcts, suggest_negotiated, suggest_steered, Suggestion,
};
use crate::board::Board;
use crate::board_copper::{segment_distance, BoardCopper};
use crate::connections::End;
use crate::engine::{default_engine, sequencers, RouteEngine, Sequencer, ShortestFirst};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, FillMemo};
use crate::rules::NetLimits;
use crate::shove::Pushable;
use crate::topo::Steer;
use crate::tuning;

/// How many ways' worth of steps PathFinder counts for the progress in
/// Best of all: round 1, the laying, and as many again for later rounds.
pub const PATHFINDER_SHARE: usize = 3;

/// How many ways' worth of steps the Bus way counts for the progress in
/// Best of all.
pub const BUS_SHARE: usize = 1;

/// How many ways' worth of steps Tree search counts for the progress in
/// Best of all; also its budget: this many routings per connection.
pub const MCTS_SHARE: usize = 4;

/// One way of routing the connections asked for, and how it scores.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// "Shortest first", "Longest first", "Bottom first".
    pub name: String,
    pub suggestions: Vec<Suggestion>,
    /// How many found a way.
    pub routed: usize,
    /// Connections open on the whole board, asked for or not, once its
    /// copper is laid and the pours filled again: a track can cut a pour
    /// that joined others.
    pub open: usize,
    /// Their tracks' length in all, millimetres.
    pub length: f64,
    pub vias: usize,
    /// How much room its copper has to spare beyond the gap it needs, at
    /// its closest to another net's, millimetres; `None` with no copper
    /// near another net's.
    pub margin: Option<f64>,
    /// Rules a fab would fail that the board breaks with its copper and
    /// didn't without, as Design Check finds them: copper or holes too
    /// close, a track too narrow, off the board or too near its edge, or
    /// in a keep-out. The routes at fault are taken up before it's scored
    /// (and count as unrouted), so these are only what that couldn't mend.
    pub clashes: usize,
    /// Straight-line length of the connections it routed, millimetres.
    pub direct: f64,
    /// Bends in its tracks, and of those the sharp ones (turning more than
    /// 90°).
    pub bends: usize,
    pub sharp: usize,
    /// The largest of its routed connections' length over straight distance.
    pub worst_detour: f64,
    /// Tracks and vias of other nets it pushes aside, all its routes
    /// together.
    pub moved: usize,
}

impl Candidate {
    /// The routes it found: their copper, millimetres of track and vias,
    /// e.g. "12 of 14 routed, 86.2 mm, 3 vias, 0.12 mm to spare".
    pub fn summary(&self) -> String {
        let mut out = format!(
            "{} of {} routed, {:.1} mm, {} via{}",
            self.routed,
            self.suggestions.len(),
            self.length,
            self.vias,
            if self.vias == 1 { "" } else { "s" }
        );
        if let Some(margin) = self.margin {
            out.push_str(&format!(", {margin:.2} mm to spare"));
        }
        if self.moved > 0 {
            out.push_str(&format!(" \u{b7} pushes {}", self.moved));
        }
        out
    }

    /// Its figures, as [`super::cost`] weighs them.
    pub fn figures(&self) -> Figures {
        Figures {
            clashes: self.clashes,
            unrouted: self.open,
            length: self.length,
            direct: self.direct,
            vias: self.vias,
            bends: self.bends,
            sharp: self.sharp,
            worst_detour: self.worst_detour,
            margin: self.margin,
            moved: self.moved,
        }
    }

    /// What it costs: rules broken, then open once the pours are filled,
    /// then quality (lower better).
    pub fn cost(&self) -> Cost {
        self.figures().cost()
    }

    /// How it scores past its summary, e.g. "score 1.24, 6 bends, worst
    /// detour 1.8×", with any rules broken and
    /// connections left open first.
    pub fn cost_note(&self) -> String {
        let mut parts = Vec::new();
        if self.clashes > 0 {
            parts.push(format!(
                "{} problem{}",
                self.clashes,
                if self.clashes == 1 { "" } else { "s" }
            ));
        }
        if self.open > 0 {
            parts.push(format!("{} left open", self.open));
        }
        parts.push(format!("score {:.2}", self.cost().quality));
        parts.push(format!(
            "{} bend{}",
            self.bends,
            if self.bends == 1 { "" } else { "s" }
        ));
        if self.sharp > 0 {
            parts.push(format!("{} sharp", self.sharp));
        }
        if self.routed > 0 {
            parts.push(format!("worst detour {:.1}\u{d7}", self.worst_detour));
        }
        parts.join(", ")
    }
}

/// Indices into `list`, best first by [`Candidate::cost`]; equal costs keep
/// their order.
pub fn best_first(list: &[Candidate]) -> Vec<usize> {
    let costs: Vec<Cost> = list.iter().map(Candidate::cost).collect();
    ranked(&costs)
}

/// `wanted` routed each way on the board in `drawing`, each scored; ways
/// that lay the same copper as one before are left out. `each` hears of
/// every suggestion as it's found, and stops the work when it says not
/// to go on (the ways done so far are kept); `done` is handed each
/// candidate as soon as it's scored.
pub fn candidates_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    candidates_using(drawing, footprints, wanted, None, each, done)
}

/// [`candidates_each`], every way routed by `engine` (`None` is the
/// default engine).
pub fn candidates_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engine: Option<&'static dyn RouteEngine>,
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    let engines: Vec<&'static dyn RouteEngine> = vec![engine.unwrap_or_else(default_engine)];
    candidates_among(drawing, footprints, wanted, &engines, each, done)
}

/// [`candidates_each`], routed by each of `engines`. A way is an engine
/// and a sequencer, tried engine first. With one engine the ways and
/// their names are as in [`candidates_using`]. With more, the first engine
/// runs every sequencer that applies, but each other engine runs only
/// "Shortest first", to keep the run short, and every name is
/// "{engine} · {sequencer}". A sequencer that steers (Bottom first) is
/// skipped for an engine that can't be steered. Ways that lay the same
/// copper show once, whichever engine laid it, the first kept.
pub fn candidates_among(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    ways(
        drawing,
        footprints,
        wanted,
        engines,
        (false, None),
        (&Resume::default(), &mut |_| {}),
        each,
        done,
    )
}

/// [`candidates_among`], but every engine runs every sequencer that
/// applies to it, and every name is "{engine} · {sequencer}" (with one
/// engine, the sequencer's alone): the most ways, for picking the best.
/// With `push`, a connection a way can't route is tried again pushing
/// aside the copper in it (R16b), in every way but Bus.
pub fn candidates_every(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    push: Option<&Pushable>,
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    candidates_every_from(
        drawing,
        footprints,
        wanted,
        engines,
        push,
        &Resume::default(),
        each,
        done,
        &mut |_| {},
    )
}

/// Where a stopped [`candidates_every`] run got to, to carry on from: the
/// ways it found and how many of its stages it finished. A stage is one
/// engine with one order (with its rip-up twin), then Bus, PathFinder and
/// Tree search; a stage cut short is run again from its start.
#[derive(Clone, Debug, Default)]
pub struct Resume {
    pub found: Vec<Candidate>,
    pub stages: usize,
}

/// [`candidates_every`] carrying on from `from`: the stages it finished are
/// skipped (they don't count in `each`), its ways kept and not handed to
/// `done` again. `finished` hears the number of stages finished, this run
/// and before, as each ends. Stopped and carried on, a run finds the same
/// ways as one let run.
#[allow(clippy::too_many_arguments)]
pub fn candidates_every_from(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    push: Option<&Pushable>,
    from: &Resume,
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
    finished: &mut dyn FnMut(usize),
) -> Vec<Candidate> {
    ways(
        drawing,
        footprints,
        wanted,
        engines,
        (true, push),
        (from, finished),
        each,
        done,
    )
}

/// How many ways [`candidates_among`] (or with `every`,
/// [`candidates_every`]) tries with `engines` on a board of `layers`. With
/// `every`, each way has a rip-up twin, so counts twice, and Bus,
/// PathFinder and Tree search count [`BUS_SHARE`], [`PATHFINDER_SHARE`]
/// and [`MCTS_SHARE`].
pub fn ways_tried(board: &Board, engines: &[&'static dyn RouteEngine], every: bool) -> usize {
    let mut n = 0;
    for (e, engine) in engines.iter().enumerate() {
        for (s, sequencer) in sequencers().iter().enumerate() {
            if tries(board, *engine, *sequencer, e, s, every) {
                n += if every { 2 } else { 1 };
            }
        }
    }
    if every {
        n += BUS_SHARE + PATHFINDER_SHARE + MCTS_SHARE;
    }
    n
}

/// Whether engine `engine` (the `e`th) runs sequencer `sequencer` (the
/// `s`th).
fn tries(
    board: &Board,
    engine: &dyn RouteEngine,
    sequencer: &dyn Sequencer,
    e: usize,
    s: usize,
    every: bool,
) -> bool {
    // Past the first engine, only the first sequencer (shortest first),
    // unless every way is wanted. A sequencer that steers needs an engine
    // that can be steered.
    sequencer.applies(board.layer_count.max(1) as usize)
        && (every || e == 0 || s == 0)
        && (sequencer.paint(board).is_none() || engine.can().steer)
}

#[allow(clippy::too_many_arguments)]
fn ways(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    (every, push): (bool, Option<&Pushable>),
    (from, finished): (&Resume, &mut dyn FnMut(usize)),
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    let netlist = crate::netlist::Netlist::new(drawing);
    let Some(page) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return Vec::new();
    };
    let mut judge = Judge::new(drawing, footprints);
    let mut out: Vec<Candidate> = from.found.clone();
    // Stages counted as they come, those `from` finished skipped.
    let mut stage = 0;
    let several = engines.len() > 1;
    for (e, engine) in engines.iter().enumerate() {
        for (s, sequencer) in sequencers().iter().enumerate() {
            if !tries(board, *engine, *sequencer, e, s, every) {
                continue;
            }
            stage += 1;
            if stage <= from.stages {
                continue;
            }
            let order = sequencer.order(board, wanted);
            let paint = sequencer.paint(board);
            let steer = Steer {
                paint: paint.as_ref(),
                guide: None,
                engine: Some(*engine),
                push,
                demand: None,
            };
            let name = if several {
                format!("{} \u{b7} {}", engine.name(), sequencer.name())
            } else {
                sequencer.name().to_string()
            };
            if !every {
                let mut found = Vec::new();
                let mut stopped = false;
                suggest_steered(drawing, footprints, &order, steer, &mut |s| {
                    found.push(s);
                    stopped = !each();
                    !stopped
                });
                if stopped && found.len() < order.len() {
                    return out;
                }
                keep(&mut out, done, judge.score(&name, found));
                finished(stage);
                continue;
            }
            // Best of all: the plain way, then its rip-up twin carrying on
            // from it, so the connections are routed once for both. The
            // twin counts as many steps as there are connections, for the
            // progress (see `ways_tried`).
            let Some(mut pass) = Pass::first(drawing, footprints, &netlist, &order, steer, each)
            else {
                return out;
            };
            keep(&mut out, done, judge.score(&name, pass.suggestions()));
            let made = if pass.left_unrouted() {
                let Some(made) = pass.retry(each) else {
                    return out;
                };
                let name = format!("{name} \u{b7} Rip-up");
                keep(&mut out, done, judge.score(&name, pass.into_suggestions()));
                made
            } else {
                0
            };
            for _ in made..order.len() {
                if !each() {
                    return out;
                }
            }
            finished(stage);
        }
    }
    if every {
        // Bus, only where there's a bundle to lay as one.
        stage += 1;
        let run = stage > from.stages;
        let share = if run { BUS_SHARE * wanted.len() } else { 0 };
        let mut made = 0;
        if run && !bus_bundles(wanted).is_empty() {
            let order = ShortestFirst.order(board, wanted);
            let engine = engines.first().copied().unwrap_or_else(default_engine);
            let mut counted = || {
                made += 1;
                each()
            };
            let Some(found) = suggest_bus(drawing, footprints, &order, engine, &mut counted) else {
                return out;
            };
            if found.buses > 0 {
                keep(&mut out, done, judge.score("Bus", found.suggestions));
            }
        }
        for _ in made..share {
            if !each() {
                return out;
            }
        }
        // PathFinder, only where no way routed everything cleanly: there
        // it can only gain on quality, for a Maze pass's time.
        if run {
            finished(stage);
        }
        stage += 1;
        let run = stage > from.stages;
        let share = if run {
            PATHFINDER_SHARE * wanted.len()
        } else {
            0
        };
        let clean = out
            .iter()
            .any(|c| c.routed == c.suggestions.len() && c.clashes == 0);
        let mut made = 0;
        if run && !clean && wanted.len() <= tuning::current().best.pathfinder_most {
            let order = ShortestFirst.order(board, wanted);
            let mut counted = || {
                made += 1;
                each()
            };
            let Some(found) = suggest_negotiated(drawing, footprints, &order, push, &mut counted)
            else {
                return out;
            };
            keep(&mut out, done, judge.score("PathFinder", found.suggestions));
        }
        for _ in made..share {
            if !each() {
                return out;
            }
        }
        // Tree search, only where no way routed everything cleanly and the
        // order decided something: a connection the best way left unrouted,
        // another way routed.
        if run {
            finished(stage);
        }
        stage += 1;
        let run = stage > from.stages;
        let share = if run { MCTS_SHARE * wanted.len() } else { 0 };
        let clean = out
            .iter()
            .any(|c| c.routed == c.suggestions.len() && c.clashes == 0);
        let mut made = 0;
        if run
            && !clean
            && wanted.len() <= tuning::current().best.pathfinder_most
            && order_mattered(&out)
        {
            let order = ShortestFirst.order(board, wanted);
            let mut counted = || {
                made += 1;
                each()
            };
            let found = {
                let tried: Vec<&[Suggestion]> = best_first(&out)
                    .into_iter()
                    .map(|i| out[i].suggestions.as_slice())
                    .collect();
                suggest_mcts(
                    drawing,
                    footprints,
                    &order,
                    &tried,
                    engines,
                    push,
                    share.min(tuning::current().best.mcts_most_routings),
                    &mut counted,
                )
            };
            let Some(found) = found else {
                return out;
            };
            if found.rollouts > 0 {
                keep(
                    &mut out,
                    done,
                    judge.score("Tree search", found.suggestions),
                );
            }
        }
        for _ in made..share {
            if !each() {
                return out;
            }
        }
        if run {
            finished(stage);
        }
    }
    out
}

/// Whether the best of `out` (by [`best_first`]) left a connection
/// unrouted that another candidate routed.
fn order_mattered(out: &[Candidate]) -> bool {
    let Some(&best) = best_first(out).first() else {
        return false;
    };
    out[best]
        .suggestions
        .iter()
        .filter(|s| s.result.is_err())
        .any(|s| {
            out.iter().enumerate().any(|(i, c)| {
                i != best
                    && c.suggestions
                        .iter()
                        .any(|o| o.result.is_ok() && o.from == s.from && o.to == s.to)
            })
        })
}

/// Add `candidate` to `out` (and say so with `done`) unless one there lays
/// the same copper, or is the same way: a stage run again after a stop
/// finds the ways it had found once more, and one that lays nothing has no
/// copper to know it by.
fn keep(out: &mut Vec<Candidate>, done: &mut dyn FnMut(&Candidate), candidate: Candidate) {
    let there = |c: &Candidate| c.name == candidate.name || same_copper(c, &candidate);
    if !out.iter().any(there) {
        done(&candidate);
        out.push(candidate);
    }
}

/// Whether `a` and `b` lay the same copper, and push the same aside.
fn same_copper(a: &Candidate, b: &Candidate) -> bool {
    let copper = |c: &Candidate| {
        let mut pieces: Vec<String> = c
            .suggestions
            .iter()
            .filter_map(|s| s.result.as_ref().ok())
            .flat_map(|l| {
                let moved = l
                    .shoved
                    .tracks
                    .iter()
                    .map(|t| format!("moved {:?}{:?}", t.layer, round(&t.points)))
                    .chain(
                        l.shoved
                            .vias
                            .iter()
                            .map(|v| format!("moved via{:?}", round(&[v.at]))),
                    );
                l.tracks
                    .iter()
                    .map(|t| format!("{:?}{:?}", t.layer, round(&t.points)))
                    .chain(l.vias.iter().map(|v| format!("via{:?}", round(&[v.at]))))
                    .chain(moved)
                    .collect::<Vec<_>>()
            })
            .collect();
        pieces.sort();
        pieces
    };
    // Ways that lay nothing are kept apart: each says why it found no way.
    let mine = copper(a);
    !mine.is_empty() && mine == copper(b)
}

fn round(points: &[Pt]) -> Vec<(i64, i64)> {
    points
        .iter()
        .map(|p| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64))
        .collect()
}

/// Scores the ways found on one board.
pub(super) struct Judge<'a> {
    drawing: &'a Drawing,
    footprints: &'a HashMap<String, Footprint>,
    netlist: Netlist,
    /// The keys of the rules the board breaks already, which no way is
    /// held to ([`breaks::keys`]).
    had: HashSet<String>,
    /// The last fills: a pour two ways leave alike is filled once.
    memo: FillMemo,
}

impl<'a> Judge<'a> {
    pub fn new(drawing: &'a Drawing, footprints: &'a HashMap<String, Footprint>) -> Self {
        Self {
            drawing,
            footprints,
            netlist: Netlist::new(drawing),
            had: breaks::keys(drawing, footprints),
            memo: FillMemo::default(),
        }
    }

    /// `suggestions` scored as candidate `name`, those that break a rule
    /// taken up first ([`breaks::take_up_faulty`]).
    pub fn score(&mut self, name: &str, mut suggestions: Vec<Suggestion>) -> Candidate {
        let (laid, clashes) =
            breaks::take_up_faulty(self.drawing, self.footprints, &self.had, &mut suggestions);
        let figures = figures_of(&suggestions);
        let layings: Vec<_> = suggestions
            .iter()
            .filter_map(|s| s.result.as_ref().ok())
            .collect();
        let margin = clearance(&laid, self.footprints, &layings);
        Candidate {
            name: name.to_string(),
            routed: suggestions.len() - figures.unrouted,
            open: self.open(&laid),
            length: figures.length,
            vias: figures.vias,
            margin,
            clashes,
            direct: figures.direct,
            bends: figures.bends,
            sharp: figures.sharp,
            worst_detour: figures.worst_detour,
            moved: figures.moved,
            suggestions,
        }
    }

    /// The connections open on `laid`, a copy of the board with routes put,
    /// its pours filled.
    fn open(&mut self, laid: &Drawing) -> usize {
        let memo = Some(&mut self.memo);
        let fills = fill_board_with(laid, self.footprints, &self.netlist, memo);
        BoardCopper::with_netlist(laid, self.footprints, Some(&fills), &self.netlist)
            .unrouted()
            .len()
    }
}

/// The figures of `suggestions` as a way's: routed, length, vias,
/// bends, straight length and worst detour; no clashes and no margin
/// (`score` adds those).
pub fn figures_of(suggestions: &[Suggestion]) -> Figures {
    let layings: Vec<_> = suggestions
        .iter()
        .filter_map(|s| s.result.as_ref().ok())
        .collect();
    // An empty f64 sum is -0.0, which prints as "-0.0".
    let length = layings.iter().map(|l| l.length()).sum::<f64>() + 0.0;
    let vias = layings.iter().map(|l| l.vias.len()).sum();
    let moved = layings
        .iter()
        .map(|l| l.shoved.tracks.len() + l.shoved.vias.len())
        .sum();
    let (mut all_bends, mut sharp, mut direct, mut worst_detour) = (0, 0, 0.0, 1.0_f64);
    for s in suggestions {
        let Ok(laying) = s.result.as_ref() else {
            continue;
        };
        let (b, sh) = bends(&laying.tracks);
        all_bends += b;
        sharp += sh;
        let straight = s.from.at.distance(s.to.at);
        direct += straight;
        if straight > 1e-6 {
            worst_detour = worst_detour.max(laying.length() / straight);
        }
    }
    Figures {
        clashes: 0,
        unrouted: suggestions.len() - layings.len(),
        length,
        direct,
        vias,
        bends: all_bends,
        sharp,
        worst_detour,
        margin: None,
        moved,
    }
}

/// How much room the new copper in `layings` has beyond the gap it needs
/// to other nets' copper on the board in `laid` (which has it put), at
/// its closest.
fn clearance(
    laid: &Drawing,
    footprints: &HashMap<String, Footprint>,
    layings: &[&crate::laid::Laying],
) -> Option<f64> {
    let board = laid.pages[laid.board_page_index()?].board.as_ref()?;
    let netlist = Netlist::new(laid);
    let limits = NetLimits::new(laid, &netlist, board);
    let copper = BoardCopper::new(laid, footprints);
    // Each track's and via's net, looked up once.
    let nets = copper.net_of_group();
    let base = copper.track_base();
    let net_of = |i: usize| nets.get(&copper.group[i]).copied();
    let net_of_track = |t: usize| net_of(base + t);
    let net_of_via = |v: usize| net_of(base + copper.tracks.len() + v);
    // The new tracks, and those they push aside.
    let new_tracks: std::collections::HashSet<uuid::Uuid> = layings
        .iter()
        .flat_map(|l| l.tracks.iter().chain(&l.shoved.tracks).map(|t| t.id))
        .collect();
    let mut least: Option<f64> = None;
    let mut keep = |room: f64| {
        least = Some(least.map_or(room, |l: f64| l.min(room)));
    };
    for (t, track) in copper.tracks.iter().enumerate() {
        if !new_tracks.contains(&track.id) {
            continue;
        }
        let net = net_of_track(t);
        let half = track.width / 2.0;
        for w in track.points.windows(2) {
            // Other nets' tracks on its layer.
            for (u, other) in copper.tracks.iter().enumerate() {
                let theirs = net_of_track(u);
                if u == t || other.layer != track.layer || theirs == net {
                    continue;
                }
                for v in other.points.windows(2) {
                    let gap = segment_distance(w[0], w[1], v[0], v[1]) - half - other.width / 2.0;
                    keep(gap - limits.gap_between(net, theirs));
                }
            }
            // Other nets' pads on its layer.
            for pad in &copper.pads {
                if pad.net == net || !pad.has_layer(track.layer) {
                    continue;
                }
                let gap = pad.distance_to_segment(w[0], w[1]) - half;
                keep(gap - limits.gap_between(net, pad.net));
            }
            // Other nets' vias.
            for (v, via) in copper.vias.iter().enumerate() {
                let theirs = net_of_via(v);
                if theirs == net || !via.on(track.layer) {
                    continue;
                }
                let gap = segment_distance(w[0], w[1], via.at, via.at) - half - via.diameter / 2.0;
                keep(gap - limits.gap_between(net, theirs));
            }
        }
    }
    // Only near misses matter: copper far apart has room to spare anyway.
    least.filter(|m| *m < 1.0)
}
