//! How a job has gone: how long it has run, not counting the time it stood
//! stopped, and each time the best it had got better, for the app to draw.

use std::time::Duration;

use web_time::Instant;

use crate::suggest::cost::Cost;

/// The best a job had, from one moment until the next.
#[derive(Clone, Copy, Debug)]
pub struct Better {
    /// How long the job had run.
    pub at: Duration,
    /// What it costs, connections left open on the whole board included.
    pub cost: Cost,
}

/// How a job has gone so far.
#[derive(Clone, Debug, Default)]
pub struct Course {
    /// How long it has run, its stops left out.
    pub ran: Duration,
    /// Each new best, in order.
    pub betters: Vec<Better>,
}

/// What a job keeps to tell its [`Course`].
#[derive(Default)]
pub(super) struct Clock {
    /// How long the runs that have ended took.
    before: Duration,
    /// When the run going began.
    since: Option<Instant>,
    betters: Vec<Better>,
}

impl Clock {
    pub fn start(&mut self) {
        self.since = Some(Instant::now());
    }

    pub fn stop(&mut self) {
        self.before = self.ran();
        self.since = None;
    }

    fn ran(&self) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    /// Something that costs `cost` is found: noted if it's better than all
    /// before.
    pub fn found(&mut self, cost: Cost) {
        let last = self.betters.last();
        if last.is_none_or(|last| cost.compare(&last.cost).is_lt()) {
            let at = self.ran();
            self.betters.push(Better { at, cost });
        }
    }

    pub fn course(&self) -> Course {
        Course {
            ran: self.ran(),
            betters: self.betters.clone(),
        }
    }
}
