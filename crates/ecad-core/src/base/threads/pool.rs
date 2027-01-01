//! Standing helpers, for where a thread is slow to start (see
//! [`super`]): each is a thread given to [`help`] for good. A team claims
//! the idle ones it wants at once and never waits for more, so work that
//! shares out its own parts can't end up waiting for itself.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};

use super::lock;

static HELPERS: AtomicUsize = AtomicUsize::new(0);
/// How to call each helper that has nothing to do.
static IDLE: Mutex<Vec<Sender<Call>>> = Mutex::new(Vec::new());

/// How many helpers there are, idle or not.
pub fn helpers() -> usize {
    HELPERS.load(Ordering::Relaxed)
}

/// Stand by as a helper, for good.
pub fn help() {
    let (ring, calls) = channel::<Call>();
    HELPERS.fetch_add(1, Ordering::Relaxed);
    let mut ended = None;
    loop {
        // Idle again before saying it has ended, so that whoever waited
        // finds it for the next piece of work.
        lock(&IDLE).push(ring.clone());
        drop(ended.take());
        let Ok(call) = calls.recv() else {
            return;
        };
        ended = Some(call.ended);
        // SAFETY: `Claimed::run` lent this, and doesn't return until
        // `ended` is dropped, which is after this.
        unsafe { (*call.work.0)() };
    }
}

/// Work lent to a helper.
struct Lent(*const (dyn Fn() + Sync));

// SAFETY: what it points to is `Sync`, and outlives its use (see `help`).
unsafe impl Send for Lent {}

struct Call {
    work: Lent,
    ended: Ended,
}

/// How many helpers are still at it.
#[derive(Default)]
struct Out {
    left: Mutex<usize>,
    none_left: Condvar,
}

/// Counts a helper as ended when dropped, as it is if its work panics.
struct Ended(Arc<Out>);

impl Drop for Ended {
    fn drop(&mut self) {
        let mut left = lock(&self.0.left);
        *left -= 1;
        if *left == 0 {
            self.0.none_left.notify_all();
        }
    }
}

/// Waits for every helper when dropped, so even if the lead panics.
struct Wait(Arc<Out>);

impl Drop for Wait {
    fn drop(&mut self) {
        let mut left = lock(&self.0.left);
        while *left > 0 {
            let waited = self.0.none_left.wait(left);
            left = waited.unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// Helpers taken for one team; let go again if it never runs.
pub(super) struct Claimed(Vec<Sender<Call>>);

impl Claimed {
    pub fn new(wanted: usize) -> Self {
        if wanted == 0 {
            return Claimed(Vec::new());
        }
        let mut idle = lock(&IDLE);
        let rest = idle.len().saturating_sub(wanted);
        Claimed(idle.split_off(rest))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// See [`super::Team::run`].
    pub fn run<R>(mut self, work: &(dyn Fn() + Sync), lead: impl FnOnce() -> R) -> R {
        let helpers = std::mem::take(&mut self.0);
        if helpers.is_empty() {
            return lead();
        }
        let out = Arc::new(Out {
            left: Mutex::new(helpers.len()),
            none_left: Condvar::new(),
        });
        let _wait = Wait(out.clone());
        // SAFETY: only the lifetime changes. `_wait` keeps this from
        // returning, or unwinding, until no helper has it.
        let work: &'static (dyn Fn() + Sync) = unsafe { std::mem::transmute(work) };
        for helper in helpers {
            // One that's gone drops the call, and so counts as ended.
            let _ = helper.send(Call {
                work: Lent(work),
                ended: Ended(out.clone()),
            });
        }
        lead()
    }
}

impl Drop for Claimed {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            lock(&IDLE).append(&mut self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All in one test, as the pool is shared by the whole program.
    #[test]
    fn helpers_are_shared_out_and_come_back() {
        for _ in 0..3 {
            std::thread::spawn(help);
        }
        let idle = || lock(&IDLE).len();
        while idle() < 3 {
            std::thread::yield_now();
        }
        assert_eq!(helpers(), 3);

        // Put back when not used.
        let claimed = Claimed::new(2);
        assert_eq!(idle(), 1);
        assert!(!claimed.is_empty() && Claimed::new(0).is_empty());
        drop(claimed);
        assert_eq!(idle(), 3);

        // Work that shares out its own parts gets what's left, and never
        // waits; every helper is back each time.
        for _ in 0..500 {
            let ran = AtomicUsize::new(0);
            let part = || {
                ran.fetch_add(1, Ordering::Relaxed);
            };
            let whole = || {
                Claimed::new(9).run(&part, part);
            };
            let team = Claimed::new(2);
            assert_eq!(team.0.len(), 2);
            team.run(&whole, whole);
            // Three wholes, and the helpers each found idle. One that ends
            // early is idle again for the next: at most one for the first
            // whole, two for the second, and all three for the lead's.
            let ran = ran.into_inner();
            assert!((3..=9).contains(&ran), "{ran} parts ran");
            assert_eq!(idle(), 3);
        }
    }
}
