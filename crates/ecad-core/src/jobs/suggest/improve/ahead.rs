//! Improve's tries, made ahead: while one is waited for, the crew
//! ([`crate::suggest::crew`]) makes those after it, each on a copy of the
//! same board. They're heard in order, and once one is kept the rest are
//! dropped, being tries on a board no longer worked from. So the board a run
//! ends with, and the steps it counts, don't depend on the threads.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::moves::{self, Move};
use super::{cleared, Improve, Stopped, Try, Whole};
use crate::connections::End;
use crate::engine::{Needed, RouteEngine};
use crate::model::Drawing;
use crate::suggest::crew::{with_crew, Crew, Event, Hear, Running};
use crate::suggest::{lay, suggest_rip_up};
use crate::swaps::Swap;
use crate::threads::lock;
use crate::topo::Steer;

/// How many tries are made at once: the most threads it can use. More were
/// no faster on 12 cores (half of them slow ones), as more are dropped.
pub(super) const AHEAD: usize = 6;

/// A try to make on the board `now`.
#[derive(Clone)]
pub(super) struct Job {
    pub now: Arc<Try>,
    /// The move to make; `None` to route what's open, nothing taken up.
    pub m: Option<Arc<Move>>,
    pub engine: &'static dyn RouteEngine,
}

/// What a job made, once it has: `None` when it can't be made.
type Made = Arc<Mutex<Option<Try>>>;

/// A job for the crew, and where to leave what it makes.
pub(super) type Stage = (Job, Made);

/// Makes tries, one at a time.
pub(super) struct Maker<'a, 'b> {
    pub ask: Improve<'a>,
    pub whole: &'b Whole<'a>,
    /// The rules the board given broke.
    pub had: usize,
    /// Told of each connection routed; whether to go on.
    pub step: &'b mut dyn FnMut() -> bool,
    pub needed: Needed<'b>,
}

impl Maker<'_, '_> {
    fn job(&mut self, job: &Job) -> Result<Option<Try>, Stopped> {
        let now = &job.now;
        match &job.m {
            Some(m) => self.make(now, m, job.engine),
            None => {
                let mut steps = now.steps.clone();
                steps.push("Route what's open".to_string());
                let (drawing, swaps) = (now.drawing.clone(), now.swaps.clone());
                self.route(drawing, &now.open, job.engine, swaps, steps)
                    .map(Some)
            }
        }
    }

    /// `m` made on `now` and what it opened routed with `engine`; `None`
    /// when it can't be made.
    pub fn make(
        &mut self,
        now: &Try,
        m: &Move,
        engine: &'static dyn RouteEngine,
    ) -> Result<Option<Try>, Stopped> {
        let mut drawing = now.drawing.clone();
        let Some(freed) = moves::take_up(&mut drawing, m, self.whole, now) else {
            return Ok(None);
        };
        let mut wanted = moves::wanted(&drawing, m, self.whole, &now.open, &freed);
        if self.ask.shorten.is_some() {
            let open = |(a, b): &(End, End)| {
                let mut open = now.open.iter();
                open.any(|(c, d)| (a == c && b == d) || (a == d && b == c))
            };
            wanted.retain(|pair| !open(pair));
        }
        let swaps = now.swaps.iter().chain(&m.swaps).cloned().collect();
        let steps = now.steps.iter().chain([&m.text]).cloned().collect();
        self.route(drawing, &wanted, engine, swaps, steps).map(Some)
    }

    /// `drawing` with `wanted` routed by `engine` and laid.
    fn route(
        &mut self,
        mut drawing: Drawing,
        wanted: &[(End, End)],
        engine: &'static dyn RouteEngine,
        swaps: Vec<Swap>,
        steps: Vec<String>,
    ) -> Result<Try, Stopped> {
        let steer = Steer::default().with_engine(Some(engine));
        let laid = suggest_rip_up(&drawing, self.ask.footprints, wanted, steer, self.step)
            .ok_or(Stopped)?;
        // Judging fills every pour again: not for a try already dropped.
        if !(self.needed)() {
            return Err(Stopped);
        }
        lay(&mut drawing, &laid);
        let next = Try::new(self.whole, drawing, swaps, steps);
        Ok(cleared(self.whole, self.had, next))
    }
}

/// `lead` with a crew of `threads` to make tries for `ask`, whose board
/// broke `had` rules.
pub(super) fn with_makers<R>(
    threads: usize,
    ask: Improve<'_>,
    had: usize,
    lead: impl FnOnce(&Crew<Stage>) -> R,
) -> R {
    // One for each thread at work, as each keeps its last fills.
    let wholes = Mutex::new(Vec::new());
    let work = |(job, made): Stage, needed: Needed, hear: &mut Hear| {
        let idle = lock(&wholes).pop();
        let whole = idle.or_else(|| Whole::scoped(ask.drawing, ask.footprints, ask.scope));
        let Some(whole) = whole else {
            return false;
        };
        let mut maker = Maker {
            ask,
            whole: &whole,
            had,
            step: &mut || hear(Event::Step { last: false }),
            needed,
        };
        let out = maker.job(&job);
        lock(&wholes).push(whole);
        let Ok(out) = out else {
            return false;
        };
        *lock(&made) = out;
        true
    };
    with_crew(threads, &work, |crew| lead(&crew))
}

/// Jobs in order, the first few of those left being made. Dropped, those
/// stop at their next step.
pub(super) struct Line<'c, 'w> {
    crew: &'c Crew<'w, Stage>,
    ahead: usize,
    left: VecDeque<Job>,
    running: VecDeque<(Running<Stage>, Made)>,
}

impl<'c, 'w> Line<'c, 'w> {
    /// `jobs`, at most `ahead` of them being made at once.
    pub fn new(crew: &'c Crew<'w, Stage>, ahead: usize, jobs: impl Iterator<Item = Job>) -> Self {
        Self {
            crew,
            ahead: ahead.max(1),
            left: jobs.collect(),
            running: VecDeque::new(),
        }
    }

    /// What the next job made; `None` after the last. `step` hears of each
    /// connection it routed, and stops it when it says no.
    pub fn next(&mut self, step: &mut dyn FnMut() -> bool) -> Option<Result<Option<Try>, Stopped>> {
        while self.running.len() < self.ahead {
            let Some(job) = self.left.pop_front() else {
                break;
            };
            let made = Made::default();
            let stage = self.crew.start((job, made.clone()));
            self.running.push_back((stage, made));
        }
        let (stage, made) = self.running.pop_front()?;
        if !self.crew.follow(stage, &mut |_| step()) {
            return Some(Err(Stopped));
        }
        let out = lock(&made).take();
        Some(Ok(out))
    }
}
