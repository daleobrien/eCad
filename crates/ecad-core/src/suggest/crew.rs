//! The crew: threads that run Route's stages at the same time
//! ([`super::candidates`]), while one listener hears them in order.
//!
//! A stage is started, and later followed: what it tells (a step done, a
//! way found) is kept until the listener comes to it. So the listener
//! hears the same things in the same order as if the stages had run one
//! after another, whichever ends first: the ways found, the steps counted
//! and where a stop leaves off don't depend on the threads. A stage nobody
//! will follow any more (its [`Running`] dropped) stops at its next step.
//! With one thread, a stage runs when it's followed, on the listener's own.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

use super::Suggestion;
use crate::engine::Needed;

/// What a stage tells as it goes.
pub(super) enum Event {
    /// One connection routed, or one try. When `last`, the way is whole
    /// with it, and is kept even if the listener would stop here.
    Step { last: bool },
    /// A connection the way it's working on has laid, before its step: to
    /// look at meanwhile, as the way may yet lay it otherwise.
    Laid(Box<Suggestion>),
    /// A way found, by name.
    Way(String, Vec<Suggestion>),
    /// The way it's working on will leave at least this many unrouted.
    AtLeastOpen(usize),
}

/// Hears a stage's events; whether to go on.
pub(super) type Hear<'h> = dyn FnMut(Event) -> bool + 'h;

/// Runs a stage, telling what it does; whether it got to its end (it's
/// to stop when told not to go on). It may also ask, from any thread,
/// whether it's still needed, between steps too far apart.
pub(super) type Work<'w, S> = dyn Fn(S, Needed, &mut Hear) -> bool + Sync + 'w;

/// What a thread sends to whoever follows its stage.
pub(super) enum Told {
    /// Nothing, sent to find out whether anyone will follow: it can't be
    /// sent when nobody will.
    Asking,
    Event(Event),
    Ended,
}

/// A stage started.
pub(super) enum Running<S> {
    /// To run when it's followed.
    Waiting(S),
    /// On a thread, or in line for one.
    Ahead(Receiver<Told>),
}

/// The threads stages are handed to (see the module's doc).
pub(super) struct Crew<'w, S> {
    work: &'w Work<'w, S>,
    /// Stages for the threads, taken in order; `None` with no threads.
    line: Option<Sender<(S, Sender<Told>)>>,
}

impl<S> Crew<'_, S> {
    /// Start `stage`.
    pub fn start(&self, stage: S) -> Running<S> {
        let Some(line) = &self.line else {
            return Running::Waiting(stage);
        };
        let (tell, told) = channel();
        // The threads take stages for as long as the crew lasts.
        let _ = line.send((stage, tell));
        Running::Ahead(told)
    }

    /// Hear all of a stage, from its start to its end. Whether it got
    /// there: not when `hear` said to stop, or its thread panicked (the
    /// panic carries on from [`with_crew`]).
    pub fn follow(&self, stage: Running<S>, hear: &mut Hear) -> bool {
        let told = match stage {
            Running::Waiting(stage) => return (self.work)(stage, &|| true, hear),
            Running::Ahead(told) => told,
        };
        loop {
            match told.recv() {
                Ok(Told::Asking) => {}
                Ok(Told::Event(event)) => {
                    if !hear(event) {
                        return false;
                    }
                }
                Ok(Told::Ended) => return true,
                Err(_) => return false,
            }
        }
    }
}

/// `lead` with a crew of `threads` that does `work`; with one or none,
/// there are no threads but the caller's.
pub(super) fn with_crew<S: Send, R>(
    threads: usize,
    work: &Work<S>,
    lead: impl FnOnce(Crew<S>) -> R,
) -> R {
    if threads <= 1 {
        return lead(Crew { work, line: None });
    }
    let (line, stages) = channel::<(S, Sender<Told>)>();
    let stages = Mutex::new(stages);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let next = stages.lock().unwrap_or_else(|e| e.into_inner()).recv();
                // The crew is gone, and with it the line.
                let Ok((stage, tell)) = next else {
                    break;
                };
                let needed = || tell.send(Told::Asking).is_ok();
                if !needed() {
                    continue;
                }
                if work(stage, &needed, &mut |event| {
                    tell.send(Told::Event(event)).is_ok()
                }) {
                    let _ = tell.send(Told::Ended);
                }
            });
        }
        lead(Crew {
            work,
            line: Some(line),
        })
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Barrier;

    use super::*;

    /// The names of the ways stages 0 to 3 tell, `threads` running them.
    fn names(threads: usize, work: &Work<usize>) -> Vec<String> {
        with_crew(threads, work, |crew| {
            let started: Vec<_> = (0..4).map(|n| crew.start(n)).collect();
            let mut names = Vec::new();
            for stage in started {
                crew.follow(stage, &mut |event| {
                    if let Event::Way(name, _) = event {
                        names.push(name);
                    }
                    true
                });
            }
            names
        })
    }

    #[test]
    fn stages_run_together_are_heard_in_order() {
        // None ends until all four have begun, the last of them first.
        let (begun, turn) = (Barrier::new(4), AtomicUsize::new(3));
        let together = |n: usize, _: Needed, tell: &mut Hear| {
            begun.wait();
            while turn.load(Ordering::SeqCst) != n {
                std::thread::yield_now();
            }
            let on = tell(Event::Way(n.to_string(), Vec::new()));
            turn.store(n.wrapping_sub(1), Ordering::SeqCst);
            on
        };
        assert_eq!(names(4, &together), ["0", "1", "2", "3"]);
        let alone =
            |n: usize, _: Needed, tell: &mut Hear| tell(Event::Way(n.to_string(), Vec::new()));
        assert_eq!(names(1, &alone), ["0", "1", "2", "3"]);
        assert_eq!(names(2, &alone), ["0", "1", "2", "3"]);
    }

    #[test]
    fn a_stage_nobody_follows_stops() {
        // Never ends unless it's told to: the crew would wait for ever.
        let endless = |_: usize, _: Needed, tell: &mut Hear| {
            while tell(Event::Step { last: false }) {
                std::thread::yield_now();
            }
            false
        };
        for threads in [1, 3] {
            let mut heard = 0;
            let ended = with_crew(threads, &endless, |crew| {
                let first = crew.start(0);
                let _never = crew.start(1);
                drop(crew.start(2));
                crew.follow(first, &mut |_| {
                    heard += 1;
                    heard < 5
                })
            });
            assert!(!ended);
            assert_eq!(heard, 5, "{threads} threads");
        }
    }

    #[test]
    fn a_stage_can_ask_whether_it_is_needed_without_a_step() {
        // The second only ends once it's let go, and tells no step.
        let work = |n: usize, needed: Needed, tell: &mut Hear| {
            while n == 1 && needed() {
                std::thread::yield_now();
            }
            n == 0 && tell(Event::Step { last: false })
        };
        let ended = with_crew(2, &work, |crew| {
            let first = crew.start(0);
            let _never = crew.start(1);
            crew.follow(first, &mut |_| true)
        });
        assert!(ended);
    }

    #[test]
    #[should_panic]
    fn a_stages_panic_is_the_crews() {
        let faulty = |n: usize, _: Needed, tell: &mut Hear| {
            assert_ne!(n, 1, "on purpose");
            tell(Event::Way(n.to_string(), Vec::new()))
        };
        names(2, &faulty);
    }
}
