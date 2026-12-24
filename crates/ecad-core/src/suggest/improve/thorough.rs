//! Improve's thorough search ([`Effort::Thorough`]), in three stages:
//!
//! 1. **Improve** as the quick search does ([`super::improve()`]), from the
//!    board given: so the end is never worse than this stage's.
//! 2. **Route** all the router laid afresh, every engine every way
//!    ([`candidates_every_from`]), on the best board's pins.
//! 3. **Breed** the best board and those ways ([`super::population`]).
//!
//! Every new best board is told as it's found. After each child, each way's
//! end and each new best of the first stage, [`Progress`] is handed over: a
//! run stopped anywhere carries on from the last one. In the first stage it
//! begins again from the best board; in the others it ends as if it hadn't
//! been stopped.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use super::population::{breed_on, Breed, Population, Start};
use super::whole::Whole;
use super::{beats, improve, moves, Improve, Improved};
use crate::connections::Connections;
use crate::engine::{threads, RouteEngine};
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::suggest::{candidates_every_from, Resume};

/// How hard Improve tries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effort {
    /// One board bettered, move by move ([`super::improve()`]).
    #[default]
    Quick,
    /// That, then a population of boards bred ([`thorough`]).
    Thorough,
}

/// The parts of [`thorough`]'s steps: one for Improve, about one for Route
/// and the rest for breeding. In all it's about what the breeding plan's G4
/// judged (Route and three parts), and Improve's part more.
const PARTS: usize = 5;

impl Effort {
    /// The steps it gets where the quick search gets `quick`
    /// ([`super::improve_steps`]).
    pub fn steps(self, quick: usize) -> usize {
        match self {
            Self::Quick => quick,
            Self::Thorough => quick * PARTS,
        }
    }
}

/// What to improve thoroughly.
#[derive(Clone, Copy)]
pub struct Thorough<'a> {
    pub drawing: &'a Drawing,
    pub footprints: &'a HashMap<String, Footprint>,
    pub engines: &'a [&'static dyn RouteEngine],
    /// About the most connections routed in all.
    pub budget: usize,
    /// Where an earlier run on the same `drawing` got to; what it routed
    /// counts in `budget`.
    pub from: Option<&'a Progress>,
}

/// The stage a thorough run is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Improving,
    Routing,
    Breeding,
}

/// How far a thorough run has got, to carry on from.
#[derive(Clone)]
pub struct Progress {
    stage: Stage,
    /// The best board so far, or the one given.
    best: Arc<Improved>,
    /// Connections routed.
    routings: usize,
    /// Boards tried by the stages finished.
    tries: usize,
}

#[derive(Clone)]
enum Stage {
    Improving,
    /// `Resume` is behind an `Arc` as this is cloned at every step kept.
    Routing(Arc<Improved>, Arc<Resume>),
    Breeding(Population),
}

impl Progress {
    pub fn doing(&self) -> Doing {
        match self.stage {
            Stage::Improving => Doing::Improving,
            Stage::Routing(..) => Doing::Routing,
            Stage::Breeding(_) => Doing::Breeding,
        }
    }

    /// Connections routed so far.
    pub fn routings(&self) -> usize {
        self.routings
    }

    /// `found` as the best board, if it is.
    fn better(&mut self, found: &Improved, tries: usize) -> bool {
        if !beats(&found.after, &self.best.after) {
            return false;
        }
        self.best = Arc::new(Improved {
            before: self.best.before,
            routings: self.routings,
            tries,
            stopped: false,
            ..found.clone()
        });
        true
    }
}

/// The board in `ask` improved thoroughly (see the module notes); `None`
/// without a board. `go_on` and `found` are as [`super::improve()`]'s, and
/// `kept` hears where to carry on from.
pub fn thorough(
    ask: Thorough<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
    kept: &mut dyn FnMut(&Progress),
) -> Option<Improved> {
    thorough_on(threads(), ask, go_on, found, kept)
}

/// [`thorough`], breeding on at most `threads`.
pub(super) fn thorough_on(
    threads: usize,
    ask: Thorough<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
    kept: &mut dyn FnMut(&Progress),
) -> Option<Improved> {
    let whole = Whole::new(ask.drawing, ask.footprints)?;
    let now = match ask.from {
        Some(from) => from.clone(),
        None => Progress::new(ask.drawing, &whole),
    };
    kept(&now);
    let mut run = Run {
        ask,
        threads,
        steps: now.routings,
        now,
        stopped: false,
        go_on,
        found,
        kept,
    };
    if matches!(run.now.stage, Stage::Improving) {
        run.improve();
    }
    if !run.stopped && matches!(run.now.stage, Stage::Routing(..)) {
        run.route(&whole);
    }
    if !run.stopped && matches!(run.now.stage, Stage::Breeding(_)) {
        run.breed();
    }
    let mut best = (*run.now.best).clone();
    best.routings = run.steps;
    best.stopped = run.stopped || run.steps >= ask.budget;
    Some(best)
}

impl Progress {
    /// At the start: the board given.
    fn new(drawing: &Drawing, whole: &Whole) -> Self {
        let score = whole.look(drawing).score;
        Self {
            stage: Stage::Improving,
            best: Arc::new(Improved {
                drawing: drawing.clone(),
                swaps: Vec::new(),
                steps: Vec::new(),
                before: score,
                after: score,
                routings: 0,
                tries: 0,
                stopped: false,
            }),
            routings: 0,
            tries: 0,
        }
    }
}

struct Run<'a, 'b> {
    ask: Thorough<'a>,
    threads: usize,
    now: Progress,
    /// Connections routed, those since `now` was last kept too.
    steps: usize,
    /// Told to stop by `go_on`.
    stopped: bool,
    go_on: &'b mut dyn FnMut() -> bool,
    found: &'b mut dyn FnMut(&Improved),
    kept: &'b mut dyn FnMut(&Progress),
}

impl Run<'_, '_> {
    /// Count a connection routed; whether to go on.
    fn step(&mut self) -> bool {
        self.steps += 1;
        self.stopped |= !(self.go_on)();
        !self.stopped
    }

    /// Hand over where to carry on from.
    fn keep(&mut self) {
        self.now.routings = self.steps;
        (self.kept)(&self.now);
    }

    /// `board` found, `tries` boards tried by then: told if it's the best.
    fn hear(&mut self, board: &Improved, tries: usize) {
        self.now.routings = self.steps;
        if self.now.better(board, tries) {
            (self.found)(&self.now.best);
        }
    }

    /// The first stage, from the best board so far.
    fn improve(&mut self) {
        let from = self.now.best.clone();
        let ask = Improve {
            drawing: self.ask.drawing,
            footprints: self.ask.footprints,
            engines: self.ask.engines,
            budget: (self.ask.budget / PARTS).max(1),
            finish: false,
            from: Some(&from),
            shorten: None,
            clear: false,
        };
        let run = RefCell::new(&mut *self);
        let out = improve(ask, &mut || run.borrow_mut().step(), &mut |better| {
            let mut run = run.borrow_mut();
            run.hear(better, better.tries);
            run.keep();
        });
        if self.stopped {
            return;
        }
        self.now.tries = out.map_or(0, |out| out.tries);
        let best = self.now.best.clone();
        self.now.stage = Stage::Routing(best, Arc::default());
        self.keep();
    }

    /// The second: every way there is to route the best board afresh, and
    /// then the population of them.
    fn route(&mut self, whole: &Whole) {
        let Stage::Routing(best, from) = self.now.stage.clone() else {
            return;
        };
        let mut bare = best.drawing.clone();
        moves::remove(&mut bare, &whole.look(&best.drawing).loose);
        let wanted = Connections::pairs(&whole.open(&bare));
        let mut ways = from.found.clone();
        if !wanted.is_empty() {
            let budget = self.ask.budget;
            let (footprints, engines) = (self.ask.footprints, self.ask.engines);
            let run = RefCell::new(&mut *self);
            let found = RefCell::new(ways);
            ways = candidates_every_from(
                &bare,
                footprints,
                &wanted,
                engines,
                None,
                &from,
                &mut || {
                    let mut run = run.borrow_mut();
                    run.step() && run.steps < budget
                },
                &mut |way| found.borrow_mut().push(way.clone()),
                &mut |stages| {
                    let mut run = run.borrow_mut();
                    let found = found.borrow().clone();
                    let resume = Arc::new(Resume { found, stages });
                    run.now.stage = Stage::Routing(best.clone(), resume);
                    run.keep();
                },
                &mut |_| {},
            );
        }
        if self.stopped {
            return;
        }
        let first = Start {
            drawing: best.drawing.clone(),
            swaps: best.swaps.clone(),
            steps: best.steps.clone(),
        };
        let afresh = ways.iter().map(|way| {
            let mut steps = best.steps.clone();
            steps.push(format!("Route all afresh: {}", way.name));
            Start {
                swaps: best.swaps.clone(),
                steps,
                ..Start::way(&bare, &way.suggestions)
            }
        });
        let starts: Vec<Start> = std::iter::once(first).chain(afresh).collect();
        self.now.tries += ways.len();
        if let Some(population) = Population::new(&starts, self.ask.engines, whole) {
            self.hear(&population.improved(), self.now.tries);
            self.now.stage = Stage::Breeding(population);
        }
        self.keep();
    }

    /// The last: breeding, until nothing helps or the steps run out.
    fn breed(&mut self) {
        let Stage::Breeding(from) = self.now.stage.clone() else {
            return;
        };
        // What was routed before breeding began.
        let before = self.steps.saturating_sub(from.routings());
        let ask = Breed {
            drawing: self.ask.drawing,
            footprints: self.ask.footprints,
            engines: self.ask.engines,
            starts: &[],
            budget: self.ask.budget.saturating_sub(before),
            cross: true,
            from: Some(&from),
        };
        let (threads, tries) = (self.threads, self.now.tries);
        let run = RefCell::new(&mut *self);
        breed_on(
            threads,
            ask,
            &mut || run.borrow_mut().step(),
            &mut |better| run.borrow_mut().hear(better, tries + better.tries),
            &mut |population| {
                let mut run = run.borrow_mut();
                run.now.stage = Stage::Breeding(population.clone());
                run.keep();
            },
        );
    }
}
