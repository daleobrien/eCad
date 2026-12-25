//! Threads to share work out to, and locks the screen's thread may take.
//!
//! Work is shared with a [`Team`]: helpers that all run one closure while
//! the thread that gathered them does its own part. On a desktop they are
//! threads started for it. A browser starts threads (web workers) too slowly
//! for that, and never waits on its page's thread, so there the helpers are
//! workers started with the page, which stand by for a team to call on
//! ([`pool`]). A team there may be smaller than asked for, or empty: one
//! gathered by work that is itself a helper's gets those still idle, and the
//! page's own thread gets none.

#[cfg(any(target_family = "wasm", test))]
pub mod pool;

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, TryLockError};

thread_local! {
    static ON_PAGE: Cell<bool> = const { Cell::new(false) };
}

/// Say that this is a web page's own thread, where waiting is an error.
pub fn this_is_the_page() {
    ON_PAGE.set(true);
}

/// `of`, locked; one whose holder panicked is taken as it was left. A web
/// page's thread mustn't wait, so there it asks until it gets it: hold a lock
/// the screen takes only for a moment.
pub fn lock<T: ?Sized>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    while ON_PAGE.get() {
        match of.try_lock() {
            Ok(guard) => return guard,
            Err(TryLockError::Poisoned(e)) => return e.into_inner(),
            Err(TryLockError::WouldBlock) => std::hint::spin_loop(),
        }
    }
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// How many threads there are to run on, the caller's included.
pub fn available() -> usize {
    #[cfg(target_family = "wasm")]
    return pool::helpers() + 1;
    #[cfg(not(target_family = "wasm"))]
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// Helpers to run something at the same time as the caller.
pub struct Team {
    #[cfg(target_family = "wasm")]
    helpers: pool::Claimed,
    #[cfg(not(target_family = "wasm"))]
    helpers: usize,
}

impl Team {
    /// Up to `wanted` helpers (see the module's doc).
    pub fn gather(wanted: usize) -> Self {
        Team {
            #[cfg(target_family = "wasm")]
            helpers: pool::Claimed::new(if ON_PAGE.get() { 0 } else { wanted }),
            #[cfg(not(target_family = "wasm"))]
            helpers: wanted,
        }
    }

    pub fn is_empty(&self) -> bool {
        #[cfg(target_family = "wasm")]
        return self.helpers.is_empty();
        #[cfg(not(target_family = "wasm"))]
        return self.helpers == 0;
    }

    /// `lead` on this thread, while every helper runs `work`; back when
    /// they've all ended. A panic in one carries on from here.
    pub fn run<R>(self, work: &(dyn Fn() + Sync), lead: impl FnOnce() -> R) -> R {
        #[cfg(target_family = "wasm")]
        return self.helpers.run(work, lead);
        #[cfg(not(target_family = "wasm"))]
        std::thread::scope(|scope| {
            for _ in 0..self.helpers {
                scope.spawn(work);
            }
            lead()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_team_runs_beside_its_lead() {
        let ran = AtomicUsize::new(0);
        let work = || {
            ran.fetch_add(1, Ordering::Relaxed);
        };
        let led = Team::gather(3).run(&work, || 7);
        assert_eq!((led, ran.into_inner()), (7, 3));
        assert!(Team::gather(0).is_empty());
    }

    #[test]
    fn the_page_gets_a_lock_another_thread_holds() {
        let of = Mutex::new(0);
        let held = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut of = lock(&of);
                held.wait();
                std::thread::sleep(std::time::Duration::from_millis(20));
                *of = 5;
            });
            scope.spawn(|| {
                this_is_the_page();
                held.wait();
                assert_eq!(*lock(&of), 5);
            });
        });
    }
}
