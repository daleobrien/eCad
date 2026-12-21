//! The route job: the connections asked for routed by every engine every way
//! ([`super::candidates_every_from`]) on a thread of the caller's, watched,
//! stopped and carried on from anywhere. The app's Route button and the
//! server's `route` both run on it.
//!
//! A [`Job`] is a handle: clones share one job. [`Job::start`] begins it, or
//! carries it on from the last stage finished, and gives a [`Run`] for the
//! caller's thread to [`go`](Run::go). Everything the thread and its
//! watchers share is behind one lock, and each run has a number: a thread
//! told to stop may still be finishing a connection when the next run
//! starts, and by its number it can change nothing any more.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use super::{candidates_every_from, ways_tried, Candidate, Resume};
use crate::connections::End;
use crate::engine::{engines, RouteEngine};
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::shove::Pushable;

/// What a job routes, fixed for its life so carrying on runs the same ways.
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

/// A route job: a handle to it, cheap to clone.
#[derive(Clone)]
pub struct Job {
    asked: Arc<Asked>,
    shared: Arc<Shared>,
}

/// What the running thread and its watchers share.
struct Shared {
    now: Mutex<Now>,
    /// Told whenever the job stops running.
    ended: Condvar,
    total: usize,
}

struct Now {
    /// Which run is the current one; an older one changes nothing.
    run: u64,
    state: State,
    done: usize,
    /// The stages finished, and the steps done then: where carrying on
    /// starts.
    stages: usize,
    steps: usize,
    found: Vec<Candidate>,
}

impl Now {
    /// No longer running, back at the last stage finished.
    fn end(&mut self, state: State) {
        self.state = state;
        self.done = self.steps;
    }
}

impl Job {
    /// A job for `asked`, not started.
    pub fn new(asked: Asked) -> Job {
        let board = asked
            .drawing
            .board_page_index()
            .and_then(|page| asked.drawing.pages[page].board.as_ref());
        let ways = board.map_or(1, |board| ways_tried(board, &asked.engines, true));
        let total = asked.wanted.len() * ways.max(1);
        Job {
            asked: Arc::new(asked),
            shared: Arc::new(Shared {
                now: Mutex::new(Now {
                    run: 0,
                    state: State::Stopped,
                    done: 0,
                    stages: 0,
                    steps: 0,
                    found: Vec::new(),
                }),
                ended: Condvar::new(),
                total,
            }),
        }
    }

    pub fn asked(&self) -> &Asked {
        &self.asked
    }

    /// Start it, or carry it on from the last stage finished: it's running
    /// from now, and the run is the caller's to [`go`](Run::go) on a thread.
    /// `None` when it's running already, or done.
    pub fn start(&self) -> Option<Run> {
        let mut now = self.now();
        if matches!(now.state, State::Running | State::Done) {
            return None;
        }
        now.run += 1;
        now.state = State::Running;
        now.done = now.steps;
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

    /// The ways found so far, in the order found. It only grows, so a way's
    /// place in it holds for the job's life.
    pub fn found(&self) -> Vec<Candidate> {
        self.now().found.clone()
    }

    /// Wait until it isn't running, or for `at_most`.
    pub fn wait(&self, at_most: Duration) -> Status {
        let running = |now: &mut Now| now.state == State::Running;
        let (now, _) = self
            .shared
            .ended
            .wait_timeout_while(self.now(), at_most, running)
            .unwrap_or_else(|e| e.into_inner());
        self.status_of(&now)
    }

    fn status_of(&self, now: &Now) -> Status {
        Status {
            state: now.state,
            done: now.done,
            total: self.shared.total,
            ways: now.found.len(),
        }
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.shared.now.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One go at a job, for the caller's own thread. Dropped before its work is
/// done (its thread panicked, or never began), the job has failed.
pub struct Run {
    job: Job,
    id: u64,
}

impl Run {
    /// Route until the job is done or stopped.
    pub fn go(self) {
        self.go_with(&mut |_| {});
    }

    /// [`Run::go`], `step` hearing how many steps this run has done after
    /// each, with the lock let go.
    fn go_with(self, step: &mut dyn FnMut(usize)) {
        // Stopped before the thread began.
        let Some(from) = self.resume() else {
            return;
        };
        let asked = &self.job.asked;
        // What may be pushed aside: the board as the job began.
        let may = asked
            .push
            .then(|| Pushable::of(&asked.drawing, &asked.footprints));
        let mut steps = 0;
        candidates_every_from(
            &asked.drawing,
            &asked.footprints,
            &asked.wanted,
            &asked.engines,
            may.as_ref(),
            &from,
            &mut || {
                if !self.update(|now| now.done += 1) {
                    return false;
                }
                steps += 1;
                step(steps);
                true
            },
            &mut |way| {
                self.update(|now| now.found.push(way.clone()));
            },
            &mut |stages| {
                self.update(|now| {
                    now.stages = stages;
                    now.steps = now.done;
                });
            },
        );
        let total = self.job.shared.total;
        self.finish(State::Done, |now| now.steps = total);
    }

    /// Where this run carries on from, while it's the one running.
    fn resume(&self) -> Option<Resume> {
        let mut from = None;
        self.update(|now| {
            from = Some(Resume {
                found: now.found.clone(),
                stages: now.stages,
            })
        });
        from
    }

    /// Change what's shared, if this run is still the one running. Whether
    /// it is.
    fn update(&self, change: impl FnOnce(&mut Now)) -> bool {
        let mut now = self.job.now();
        let current = now.run == self.id && now.state == State::Running;
        if current {
            change(&mut now);
        }
        current
    }

    /// End the job as `state`, if this run is still the one running, and
    /// tell those waiting.
    fn finish(&self, state: State, change: impl FnOnce(&mut Now)) {
        let ended = self.update(|now| {
            change(now);
            now.end(state);
        });
        if ended {
            self.job.shared.ended.notify_all();
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.finish(State::Failed, |_| {});
    }
}
