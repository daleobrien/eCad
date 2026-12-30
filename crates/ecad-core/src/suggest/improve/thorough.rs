//! Route, Improve and Combine as one run ([`thorough`]), in stages:
//!
//! 1. **Route** every engine every way ([`candidates_every_from`]), with
//!    what the router laid taken up first unless the [`Scope`] says to go
//!    round it. The best of the ways and the board given goes on.
//! 2. **Improve** that board, as [`super::improve()`] does. Going on to
//!    Combine, only if it has more than `tuning.breed.open` connections open:
//!    breeding makes Improve's moves too, on more threads, but gets fewer of
//!    many open connections in. With no Improve, breeding draws more
//!    children ahead (`tuning.breed.ahead_few`).
//! 3. **Combine** it with the ways, by breeding ([`super::population`]).
//!
//! [`Effort::Route`] ends after the first, [`Effort::Routed`] after the
//! second.
//!
//! The end is never worse than the board given. Every new best board is
//! told as it's found. After each child, each way's end and each new best of
//! Improve, [`Progress`] is handed over: a run stopped anywhere carries on
//! from the last one. Improving, it begins again from the best board; else it
//! ends as if it hadn't been stopped.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use super::population::{breed_on, Breed, Population, Start};
use super::whole::Whole;
use super::{beats, cleared, improve_on, moves, Improve, Improved, Scope, Try};
use crate::connections::Connections;
use crate::engine::{threads, RouteEngine};
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::suggest::{candidates_every_from, Candidate, Resume};
use crate::tuning;

/// How hard Improve tries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effort {
    /// The board given bettered, move by move ([`super::improve()`]).
    #[default]
    Quick,
    /// Route every way, the best kept if it's better ([`thorough`]).
    Route,
    /// Route first, then Improve from the best way ([`thorough`]).
    Routed,
    /// Route first, Improve if that leaves many connections open, then a
    /// population of the ways bred ([`thorough`]).
    Thorough,
}

impl Effort {
    /// The steps it gets where the quick search gets `quick`
    /// ([`super::improve_steps`]).
    pub fn steps(self, quick: usize) -> usize {
        quick * self.parts()
    }

    /// The parts of its steps: about one for Route, one for Improve and,
    /// when thorough, three for breeding, as the breeding plan's G4 judged:
    /// four with no Improve.
    fn parts(self) -> usize {
        match self {
            Self::Quick | Self::Route => 1,
            Self::Routed => 2,
            Self::Thorough => 5,
        }
    }
}

/// What to improve thoroughly.
#[derive(Clone, Copy)]
pub struct Thorough<'a> {
    pub drawing: &'a Drawing,
    pub footprints: &'a HashMap<String, Footprint>,
    pub engines: &'a [&'static dyn RouteEngine],
    /// Where it ends; [`Effort::Quick`] is as [`Effort::Routed`].
    pub effort: Effort,
    /// About the most connections routed in all.
    pub budget: usize,
    /// Where an earlier run on the same `drawing` got to; what it routed
    /// counts in `budget`.
    pub from: Option<&'a Progress>,
    /// What it may do; `None` for the whole board.
    pub scope: Option<&'a Scope>,
}

/// The stage a thorough run is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Routing,
    Improving,
    Breeding,
}

/// How far a thorough run has got, to carry on from.
#[derive(Clone)]
pub struct Progress {
    stage: Stage,
    /// The best board so far, or the one given.
    best: Arc<Improved>,
    /// Connections routed, and those when the stage began.
    routings: usize,
    began: usize,
    /// Boards tried by the stages finished.
    tries: usize,
    /// How many parts the steps are in ([`Effort::parts`]).
    parts: usize,
}

/// `Resume` and the ways are behind an `Arc` as they're cloned at every step
/// kept.
#[derive(Clone)]
enum Stage {
    Routing(Arc<Resume>),
    /// With Route's ways, for breeding.
    Improving(Arc<Vec<Start>>),
    Breeding(Population),
}

impl Progress {
    pub fn doing(&self) -> Doing {
        match self.stage {
            Stage::Routing(_) => Doing::Routing,
            Stage::Improving(_) => Doing::Improving,
            Stage::Breeding(_) => Doing::Breeding,
        }
    }

    /// Connections routed so far.
    pub fn routings(&self) -> usize {
        self.routings
    }

    /// How much of the stage's steps are gone, 0 to 1, with `done` routed
    /// in all of `budget`.
    pub fn stage_part(&self, done: usize, budget: usize) -> f32 {
        let steps = match self.stage {
            Stage::Routing(_) | Stage::Improving(_) => budget / self.parts,
            Stage::Breeding(_) => budget.saturating_sub(self.began),
        };
        let done = done.saturating_sub(self.began);
        (done as f32 / steps.max(1) as f32).min(1.0)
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

    /// At the start: the board given.
    fn new(ask: &Thorough, whole: &Whole) -> Self {
        let score = whole.look(ask.drawing).score;
        Self {
            stage: Stage::Routing(Arc::default()),
            best: Arc::new(Improved {
                drawing: ask.drawing.clone(),
                swaps: Vec::new(),
                steps: Vec::new(),
                before: score,
                after: score,
                routings: 0,
                tries: 0,
                stopped: false,
            }),
            routings: 0,
            began: 0,
            tries: 0,
            parts: ask.effort.parts(),
        }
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

/// [`thorough`], improving and breeding on at most `threads`.
pub(super) fn thorough_on(
    threads: usize,
    ask: Thorough<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
    kept: &mut dyn FnMut(&Progress),
) -> Option<Improved> {
    let whole = Whole::scoped(ask.drawing, ask.footprints, ask.scope)?;
    let now = match ask.from {
        Some(from) => from.clone(),
        None => Progress::new(&ask, &whole),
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
    if matches!(run.now.stage, Stage::Routing(_)) {
        run.route(&whole);
    }
    if run.goes_on() && matches!(run.now.stage, Stage::Improving(_)) {
        run.improve(&whole);
    }
    if run.goes_on() && matches!(run.now.stage, Stage::Breeding(_)) {
        run.breed();
    }
    let mut best = (*run.now.best).clone();
    best.routings = run.steps;
    best.stopped = !run.goes_on();
    Some(best)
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
    /// Whether there's leave, and steps, for more.
    fn goes_on(&self) -> bool {
        !self.stopped && self.steps < self.ask.budget
    }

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

    /// Begin the next stage.
    fn begin(&mut self, stage: Stage) {
        self.now.stage = stage;
        self.now.began = self.steps;
        self.keep();
    }

    /// `board` found, `tries` boards tried by then: told if it's the best.
    fn hear(&mut self, board: &Improved, tries: usize) {
        self.now.routings = self.steps;
        if self.now.better(board, tries) {
            (self.found)(&self.now.best);
        }
    }

    /// `way` laid on `bare`, without what breaks a rule the board given
    /// didn't: told if it's the best.
    fn way(&mut self, whole: &Whole, bare: &Drawing, way: &Candidate) -> Start {
        let start = Start::way(bare, &way.suggestions);
        let steps = vec![format!("Route: {}", way.name)];
        let had = self.now.best.before.broken;
        let laid = Try::new(whole, start.drawing, Vec::new(), steps);
        let laid = cleared(whole, had, laid);
        self.now.tries += 1;
        let board = Improved {
            drawing: laid.drawing,
            swaps: laid.swaps,
            steps: laid.steps,
            before: self.now.best.before,
            after: laid.score,
            routings: self.steps,
            tries: self.now.tries,
            stopped: false,
        };
        self.hear(&board, self.now.tries);
        Start {
            drawing: board.drawing,
            swaps: board.swaps,
            steps: board.steps,
        }
    }

    /// The first stage: every way there is to route what's wanted.
    fn route(&mut self, whole: &Whole) {
        let Stage::Routing(from) = self.now.stage.clone() else {
            return;
        };
        let mut bare = self.ask.drawing.clone();
        if self.ask.scope.is_none_or(|scope| scope.afresh) {
            moves::remove(&mut bare, &whole.look(self.ask.drawing).loose);
        }
        let wanted = Connections::pairs(&whole.open(&bare));
        // `way` counts them again.
        self.now.tries = 0;
        let ways = from.found.iter().map(|way| self.way(whole, &bare, way));
        let ways = RefCell::new(ways.collect::<Vec<Start>>());
        if !wanted.is_empty() {
            let budget = self.ask.budget;
            let (footprints, engines) = (self.ask.footprints, self.ask.engines);
            let run = RefCell::new(&mut *self);
            let found = RefCell::new(from.found.clone());
            candidates_every_from(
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
                &mut |way| {
                    let laid = run.borrow_mut().way(whole, &bare, way);
                    ways.borrow_mut().push(laid);
                    found.borrow_mut().push(way.clone());
                },
                &mut |stages| {
                    let found = found.borrow().clone();
                    let mut run = run.borrow_mut();
                    run.now.stage = Stage::Routing(Arc::new(Resume { found, stages }));
                    run.keep();
                },
                &mut |_| {},
            );
        }
        if self.stopped {
            return;
        }
        let ways = ways.into_inner();
        let breed = &tuning::current().breed;
        let few = self.now.best.after.open <= breed.open;
        match self.ask.effort {
            Effort::Route => self.keep(),
            Effort::Thorough if few => self.begin_breeding(whole, &ways, breed.ahead_few),
            _ => self.begin(Stage::Improving(Arc::new(ways))),
        }
    }

    /// On to breeding the best board so far, which may be the one given, and
    /// Route's `ways`, drawing `ahead` children before the first is judged.
    fn begin_breeding(&mut self, whole: &Whole, ways: &[Start], ahead: usize) {
        let best = &self.now.best;
        let first = Start {
            drawing: best.drawing.clone(),
            swaps: best.swaps.clone(),
            steps: best.steps.clone(),
        };
        let starts: Vec<Start> = std::iter::once(first).chain(ways.iter().cloned()).collect();
        if let Some(population) = Population::new(&starts, self.ask.engines, whole, ahead) {
            self.begin(Stage::Breeding(population));
        }
    }

    /// Improve, from the best board so far; then breeding, if it goes on to.
    fn improve(&mut self, whole: &Whole) {
        let Stage::Improving(ways) = self.now.stage.clone() else {
            return;
        };
        let from = Improved {
            routings: self.steps,
            tries: self.now.tries,
            ..(*self.now.best).clone()
        };
        let part = (self.ask.budget / self.now.parts).max(1);
        let ask = Improve {
            drawing: self.ask.drawing,
            footprints: self.ask.footprints,
            engines: self.ask.engines,
            budget: (self.now.began + part).min(self.ask.budget),
            finish: false,
            from: Some(&from),
            shorten: None,
            clear: false,
            scope: self.ask.scope,
        };
        let threads = self.threads;
        let run = RefCell::new(&mut *self);
        let out = improve_on(
            threads,
            ask,
            &mut || run.borrow_mut().step(),
            &mut |better| {
                let mut run = run.borrow_mut();
                run.hear(better, better.tries);
                run.keep();
            },
        );
        if self.stopped {
            return;
        }
        self.now.tries = out.map_or(self.now.tries, |out| out.tries);
        if self.ask.effort == Effort::Thorough {
            self.begin_breeding(whole, &ways, tuning::current().breed.ahead);
        } else {
            self.keep();
        }
    }

    /// Breeding, until nothing helps or the steps run out.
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
            scope: self.ask.scope,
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
