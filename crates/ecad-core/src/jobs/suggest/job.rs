//! Long routing on a thread of the caller's, watched, stopped and carried on
//! from anywhere. Two kinds of [`Work`] run on it, for the app's buttons and
//! the server's commands alike: **Route** ([`Asked`]: the connections asked
//! for routed by every engine every way, [`super::candidates_every_from`])
//! and **Improve** ([`improve::Asked`]).
//!
//! A [`Job`] is a handle: clones share one job. [`Job::start`] begins it, or
//! carries it on from the last stage finished, and gives a [`Run`] for the
//! caller's thread to [`go`](Run::go). Everything the thread and its
//! watchers share is behind one lock, and each run has a number: a thread
//! told to stop may still be finishing a connection when the next run
//! starts, and by its number it can change nothing any more.
//!
//! What's found is tidied to show and keep on a thread beside the run's
//! (`tidier`), so the run needn't wait. What it found before a stop may
//! come a moment after it.

mod course;
pub mod improve;
#[cfg(test)]
mod tests;
mod tidier;

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use super::{candidates_every_from, ways_tried, Candidate, Resume, Suggestion};
use crate::connections::End;
use crate::engine::{engines, RouteEngine};
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::shove::Pushable;
use crate::threads::lock;

use course::Clock;
pub use course::{Better, Course};
use tidier::with_tidier;

/// What a [`Job`] does, fixed for its life.
pub trait Work: Send + Sync + Sized + 'static {
    /// What it has found so far.
    type Found: Clone + Default + Send + 'static;

    /// What else it needs to carry on after a stop.
    type Kept: Default + Send + 'static;

    /// The steps it has, or about the most.
    fn total(&self) -> usize;

    /// How many ways `found` holds.
    fn ways(found: &Self::Found) -> usize;

    /// Work until it's done, or `run` is no longer the one running, from
    /// what `run` has found already. `step` hears how many steps this run
    /// has done after each, with the lock let go.
    fn work(&self, run: &Run<Self>, step: &mut dyn FnMut(usize));
}

/// What a route job routes, fixed for its life so carrying on runs the same ways.
pub struct Asked {
    pub drawing: Arc<Drawing>,
    pub footprints: HashMap<String, Footprint>,
    pub wanted: Vec<(End, End)>,
    /// Tried in this order, so the first wins a tie.
    pub engines: Vec<&'static dyn RouteEngine>,
    /// Whether copper in the way may be pushed aside.
    pub push: bool,
}

/// Where a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    /// Told to stop, or not started yet: it can start.
    Stopped,
    Done,
    /// Its thread ended before its work did (a panic, or it never began).
    /// It can start again.
    Failed,
}

/// How far a job has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// Steps done, of `total`: a step is one connection routed one way.
    /// Not running, those of the stages finished, where carrying on starts.
    pub done: usize,
    pub total: usize,
    /// Ways found.
    pub ways: usize,
}

impl Status {
    /// [`percent`], and 100 once it's done.
    pub fn percent(&self) -> usize {
        match self.state {
            State::Done => 100,
            _ => percent(self.done, self.total),
        }
    }
}

/// How far a run has got, `done` steps of `total` (a step is one
/// connection routed one way), as a whole percent: it moves with every
/// connection, not only when a way ends. Never 100 before the end.
pub fn percent(done: usize, total: usize) -> usize {
    if total == 0 {
        return 0;
    }
    (done * 100 / total).min(99)
}

/// Every engine, `first` before the rest (so it wins a tie). With Best of
/// all, which isn't an engine of its own, every engine in order.
pub fn engine_order(first: &'static dyn RouteEngine) -> Vec<&'static dyn RouteEngine> {
    if !engines().iter().any(|e| e.id() == first.id()) {
        return engines().to_vec();
    }
    let rest = engines().iter().copied().filter(|e| e.id() != first.id());
    std::iter::once(first).chain(rest).collect()
}

/// A job, routing unless said: a handle to it, cheap to clone.
pub struct Job<W: Work = Asked> {
    asked: Arc<W>,
    shared: Arc<Shared<W>>,
}

impl<W: Work> Clone for Job<W> {
    fn clone(&self) -> Self {
        Job {
            asked: self.asked.clone(),
            shared: self.shared.clone(),
        }
    }
}

/// What the running thread and its watchers share.
struct Shared<W: Work> {
    now: Mutex<Now<W>>,
    /// Told whenever the job stops running.
    ended: Condvar,
    total: usize,
}

struct Now<W: Work> {
    /// Which run is the current one; an older one changes nothing.
    run: u64,
    state: State,
    done: usize,
    /// The stages finished, and the steps done then: where carrying on
    /// starts.
    stages: usize,
    steps: usize,
    found: W::Found,
    kept: W::Kept,
    /// Route's first way as it grows ([`Job::laying`]).
    laying: Vec<Suggestion>,
    /// How long it has run, and when it got better.
    clock: Clock,
}

impl<W: Work> Now<W> {
    /// No longer running, back at the last stage finished.
    fn end(&mut self, state: State) {
        self.state = state;
        self.done = self.steps;
        self.laying.clear();
        self.clock.stop();
    }
}

impl<W: Work> Job<W> {
    /// A job for `asked`, not started.
    pub fn new(asked: W) -> Self {
        let total = asked.total();
        Job {
            asked: Arc::new(asked),
            shared: Arc::new(Shared {
                now: Mutex::new(Now {
                    run: 0,
                    state: State::Stopped,
                    done: 0,
                    stages: 0,
                    steps: 0,
                    found: W::Found::default(),
                    kept: W::Kept::default(),
                    laying: Vec::new(),
                    clock: Clock::default(),
                }),
                ended: Condvar::new(),
                total,
            }),
        }
    }

    pub fn asked(&self) -> &W {
        &self.asked
    }

    /// Start it, or carry it on from the last stage finished: it's running
    /// from now, and the run is the caller's to [`go`](Run::go) on a thread.
    /// `None` when it's running already, or done.
    pub fn start(&self) -> Option<Run<W>> {
        let mut now = self.now();
        if matches!(now.state, State::Running | State::Done) {
            return None;
        }
        now.run += 1;
        now.state = State::Running;
        now.done = now.steps;
        now.clock.start();
        Some(Run {
            job: self.clone(),
            id: now.run,
        })
    }

    /// Stop it, keeping the ways found. It's stopped at once; its thread
    /// ends at the next connection.
    pub fn stop(&self) {
        let mut now = self.now();
        if now.state == State::Running {
            now.end(State::Stopped);
            self.shared.ended.notify_all();
        }
    }

    pub fn status(&self) -> Status {
        self.status_of(&self.now())
    }

    /// What it has found so far. Route's ways are in the order found, and
    /// only grow, so a way's place holds for the job's life.
    pub fn found(&self) -> W::Found {
        self.now().found.clone()
    }

    /// How it has gone so far: how long it has run, and each new best.
    pub fn course(&self) -> Course {
        self.now().clock.course()
    }

    /// Wait until it isn't running, or for `at_most`.
    pub fn wait(&self, at_most: Duration) -> Status {
        let running = |now: &mut Now<W>| now.state == State::Running;
        let (now, _) = self
            .shared
            .ended
            .wait_timeout_while(self.now(), at_most, running)
            .unwrap_or_else(|e| e.into_inner());
        self.status_of(&now)
    }

    fn status_of(&self, now: &Now<W>) -> Status {
        Status {
            state: now.state,
            // Mending may take more than its share of the steps.
            done: now.done.min(self.shared.total),
            total: self.shared.total,
            ways: W::ways(&now.found),
        }
    }

    fn now(&self) -> MutexGuard<'_, Now<W>> {
        lock(&self.shared.now)
    }
}

impl Job {
    /// While it runs with no way found yet: the connections the first way
    /// has laid so far, to show it growing. Empty once there's a way.
    pub fn laying(&self) -> Vec<Suggestion> {
        self.now().laying.clone()
    }
}

/// One go at a job, for the caller's own thread. Dropped before its work is
/// done (its thread panicked, or never began), the job has failed.
pub struct Run<W: Work = Asked> {
    job: Job<W>,
    id: u64,
}

impl<W: Work> Run<W> {
    /// Work until the job is done or stopped.
    pub fn go(self) {
        self.go_with(&mut |_| {});
    }

    /// [`Run::go`], `step` hearing how many steps this run has done after
    /// each, with the lock let go.
    fn go_with(self, step: &mut dyn FnMut(usize)) {
        // Stopped before the thread began.
        if !self.update(|_| {}) {
            return;
        }
        self.job.asked.work(&self, step);
        let total = self.job.shared.total;
        self.finish(State::Done, |now| now.steps = total);
    }

    /// Change what's shared, if this run is still the one running. Whether
    /// it is.
    fn update(&self, change: impl FnOnce(&mut Now<W>)) -> bool {
        let mut now = self.job.now();
        let current = now.run == self.id && now.state == State::Running;
        if current {
            change(&mut now);
        }
        current
    }

    /// [`Self::update`], when the run may have been stopped since too, as long
    /// as no other has started: for what was found before the stop.
    fn update_late(&self, change: impl FnOnce(&mut Now<W>)) {
        let mut now = self.job.now();
        if now.run == self.id && matches!(now.state, State::Running | State::Stopped) {
            change(&mut now);
        }
    }

    /// End the job as `state`, if this run is still the one running, and
    /// tell those waiting.
    fn finish(&self, state: State, change: impl FnOnce(&mut Now<W>)) {
        let ended = self.update(|now| {
            change(now);
            now.end(state);
        });
        if ended {
            self.job.shared.ended.notify_all();
        }
    }
}

impl<W: Work> Drop for Run<W> {
    fn drop(&mut self) {
        self.finish(State::Failed, |_| {});
    }
}

impl Work for Asked {
    /// The ways with their needless turns gone, to show and lay.
    type Found = Vec<Candidate>;
    /// The same ways as they were routed, to carry on from.
    type Kept = Vec<Candidate>;

    fn total(&self) -> usize {
        let board = self
            .drawing
            .board_page_index()
            .and_then(|page| self.drawing.pages[page].board.as_ref());
        let ways = board.map_or(1, |board| ways_tried(board, &self.engines, true));
        self.wanted.len() * ways.max(1)
    }

    fn ways(found: &Self::Found) -> usize {
        found.len()
    }

    fn work(&self, run: &Run<Self>, step: &mut dyn FnMut(usize)) {
        let mut from = None;
        let mut untidied = Vec::new();
        run.update(|now| {
            // Stopped, and started again before the last was tidied.
            untidied = now.kept[now.found.len()..].to_vec();
            from = Some(Resume {
                found: now.kept.clone(),
                stages: now.stages,
            })
        });
        let Some(from) = from else {
            return;
        };
        // What may be pushed aside: the board as the job began.
        let may = self
            .push
            .then(|| Pushable::of(&self.drawing, &self.footprints));
        let mut steps = 0;
        with_tidier(self, run, |tidy| {
            untidied.into_iter().for_each(tidy);
            candidates_every_from(
                &self.drawing,
                &self.footprints,
                &self.wanted,
                &self.engines,
                may.as_ref(),
                &from,
                &mut || {
                    if !run.update(|now| now.done += 1) {
                        return false;
                    }
                    steps += 1;
                    step(steps);
                    true
                },
                &mut |way| {
                    if run.update(|now| now.kept.push(way.clone())) {
                        tidy(way.clone());
                    }
                },
                &mut |stages| {
                    run.update(|now| {
                        now.stages = stages;
                        now.steps = now.done;
                    });
                },
                &mut |suggestion| {
                    run.update(|now| {
                        if now.kept.is_empty() {
                            now.laying.push(suggestion);
                        }
                    });
                },
            );
        });
    }
}
