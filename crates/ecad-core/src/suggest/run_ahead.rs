//! Work run ahead of its turn. A connection there's no way for leaves the
//! board as it was, so the ones after it can be tried on that board at the
//! same time, and many hard ones in a row are what the longest runs wait
//! for. What's tried is heard in order. Once a try did change the board, or
//! the run is to stop, those after it are dropped, to be tried again on the
//! new board: the same comes out as one after another, whatever the threads.
//! Only threads with nothing else to do ([`crate::threads::spare`]) are
//! used, and further ahead the longer nothing has changed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::engine::{threads, Needed};
use crate::threads::{lock, spare, AtWork, Team};

/// How many tries in a row are to change nothing before more are run ahead:
/// one by itself says little of the next.
const IN_A_ROW: usize = 2;

/// How far ahead to run, going by how it went before.
pub(super) struct Ahead {
    /// How many tries in a row have changed nothing.
    unchanged: usize,
}

/// Does one item, and may stop when it's not needed any more.
type Work<'w, T> = dyn Fn(usize, Needed) -> T + Sync + 'w;

impl Ahead {
    /// To begin with, `likely` says whether most tries will change nothing.
    pub fn new(likely: bool) -> Self {
        Self {
            unchanged: if likely { IN_A_ROW } else { 0 },
        }
    }

    pub fn heard(&mut self, changed: bool) {
        self.unchanged = if changed { 0 } else { self.unchanged + 1 };
    }

    /// How many threads there are to run ahead on: none soon after a try that
    /// changed the board, as the next may too.
    pub fn helpers(&self) -> usize {
        #[cfg(test)]
        if let Some(helpers) = HELPERS.get() {
            return helpers;
        }
        if self.unchanged < IN_A_ROW {
            0
        } else {
            spare(threads())
        }
    }

    /// `work` done on `items` on this thread and `helpers` more. `hear` is
    /// told of each in order, on this thread, until it says one changed the
    /// board or the run is to stop (`false`).
    pub fn run<T: Send>(
        &mut self,
        helpers: usize,
        items: &[usize],
        work: &Work<T>,
        hear: &mut dyn FnMut(usize, T) -> bool,
    ) {
        let team = Team::gather(helpers.min(items.len().saturating_sub(1)));
        let line = Line {
            items,
            work,
            at: Mutex::new(At {
                next: 0,
                until: 1 + self.unchanged,
                lost: false,
                done: items.iter().map(|_| None).collect(),
            }),
            moved: Condvar::new(),
            over: AtomicBool::new(false),
        };
        team.run(&|| line.help(), || {
            // Dropped however this ends, or the helpers would wait for ever.
            let _over = Over(&line);
            for (i, item) in items.iter().enumerate() {
                let Some(made) = line.made(i) else {
                    // A helper panicked: that carries on from the team.
                    return;
                };
                self.heard(false);
                line.move_on(i + 1 + self.unchanged);
                if !hear(*item, made) {
                    return;
                }
            }
        });
    }
}

/// Items being done, those first in line first.
struct Line<'a, T> {
    items: &'a [usize],
    work: &'a Work<'a, T>,
    at: Mutex<At<T>>,
    /// Something in `at` changed, or it's over.
    moved: Condvar,
    /// Nothing more is wanted.
    over: AtomicBool,
}

struct At<T> {
    /// The first that nobody has begun.
    next: usize,
    /// Those before this may be begun.
    until: usize,
    /// Whether a helper has panicked.
    lost: bool,
    done: Vec<Option<T>>,
}

impl<T> Line<'_, T> {
    fn is_over(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    fn wait<'g>(&self, at: MutexGuard<'g, At<T>>) -> MutexGuard<'g, At<T>> {
        self.moved.wait(at).unwrap_or_else(|e| e.into_inner())
    }

    /// Do items as they may be begun, until there are no more.
    fn help(&self) {
        let _at_work = AtWork::start();
        let _lost = Lost(self);
        loop {
            let mut at = lock(&self.at);
            while !self.is_over() && at.next < self.items.len() && at.next >= at.until {
                at = self.wait(at);
            }
            let i = at.next;
            if self.is_over() || i >= self.items.len() {
                break;
            }
            at.next += 1;
            drop(at);
            let over = &self.over;
            let made = (self.work)(self.items[i], &|| !over.load(Ordering::SeqCst));
            lock(&self.at).done[i] = Some(made);
            self.moved.notify_all();
        }
    }

    /// What's made of the `i`th, those before it having been asked for: done
    /// here, if nobody has begun it. `None` when a helper is lost.
    fn made(&self, i: usize) -> Option<T> {
        let mut at = lock(&self.at);
        if at.next == i {
            at.next += 1;
            drop(at);
            return Some((self.work)(self.items[i], &|| true));
        }
        loop {
            if let Some(made) = at.done[i].take() {
                return Some(made);
            }
            if at.lost {
                return None;
            }
            at = self.wait(at);
        }
    }

    /// Those before `until` may be begun.
    fn move_on(&self, until: usize) {
        lock(&self.at).until = until;
        self.moved.notify_all();
    }
}

/// Dropped, the line is over.
struct Over<'a, 'l, T>(&'a Line<'l, T>);

impl<T> Drop for Over<'_, '_, T> {
    fn drop(&mut self) {
        // With the lock held, so none is between asking and waiting.
        let at = lock(&self.0.at);
        self.0.over.store(true, Ordering::SeqCst);
        drop(at);
        self.0.moved.notify_all();
    }
}

/// Dropped by a panic, says a helper is lost.
struct Lost<'a, 'l, T>(&'a Line<'l, T>);

impl<T> Drop for Lost<'_, '_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(&self.0.at).lost = true;
            self.0.moved.notify_all();
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many threads to run ahead on in a test, whatever there is and
    /// however it goes.
    pub(super) static HELPERS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's heard of 10 to 39, each doubled, up to the first of `last`.
    fn heard(helpers: usize, last: &[usize], work: &Work<usize>) -> Vec<(usize, usize)> {
        let items: Vec<usize> = (10..40).collect();
        let mut heard = Vec::new();
        Ahead::new(true).run(helpers, &items, work, &mut |item, made| {
            heard.push((item, made));
            !last.contains(&item)
        });
        heard
    }

    #[test]
    fn its_heard_in_order_up_to_the_first_change() {
        let upto = |last: usize| -> Vec<_> { (10..=last).map(|n| (n, n * 2)).collect() };
        // Some take longer than those after them.
        let work = |n: usize, _: Needed| {
            for _ in 0..(40 - n) * 50 {
                std::thread::yield_now();
            }
            n * 2
        };
        for helpers in [0, 1, 5] {
            assert_eq!(heard(helpers, &[17, 23], &work), upto(17), "{helpers}");
            assert_eq!(heard(helpers, &[], &work), upto(39), "{helpers}");
        }
        Ahead::new(true).run(2, &[], &work, &mut |_, _| panic!("nothing to hear"));
    }

    #[test]
    fn whats_not_needed_any_more_stops() {
        // Those after the first never end unless told to.
        let work = |n: usize, needed: Needed| {
            while n > 10 && needed() {
                std::thread::yield_now();
            }
            n
        };
        assert_eq!(heard(3, &[10], &work), [(10, 10)]);
    }

    #[test]
    #[should_panic]
    fn a_helpers_panic_carries_on() {
        let lead = std::thread::current().id();
        let work = |n: usize, _: Needed| {
            assert!(std::thread::current().id() == lead, "on purpose");
            // Long enough for a helper to begin.
            std::thread::sleep(std::time::Duration::from_millis(20));
            n
        };
        heard(3, &[], &work);
    }

    #[test]
    fn after_a_change_nothing_is_run_ahead() {
        let mut ahead = Ahead::new(true);
        ahead.heard(true);
        ahead.heard(false);
        assert_eq!(ahead.helpers(), 0);
    }
}
