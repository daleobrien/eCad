//! Tidies the boards a run finds while it goes on looking
//! ([`with_tidier`]). A board to show and keep is tidied first
//! ([`Improved::tidy`]), which on a crowded one takes longer than finding
//! the next, so it's done on a thread of its own, and only to the newest:
//! one still waiting when a better comes is let go. The last is always
//! done before the run ends, so what a run ends with is the same.

use std::sync::{Arc, Condvar, Mutex};

use super::{Asked, Improved};
use crate::engine::threads;
use crate::suggest::job::Run;
use crate::threads::{lock, Team};

/// Takes each new best board.
pub(super) type Give<'g> = dyn Fn(Arc<Improved>) + 'g;

/// `lead` given what takes each new best board of `run`, to tidy and put
/// where it's found; back once the last has been. With one thread each is
/// tidied as it's given.
pub(super) fn with_tidier<R>(
    asked: &Asked,
    run: &Run<Asked>,
    lead: impl FnOnce(&Give<'_>) -> R,
) -> R {
    let team = Team::gather(usize::from(threads() > 1));
    let tidier = Tidier {
        asked,
        run,
        line: Mutex::default(),
        came: Condvar::new(),
    };
    if team.is_empty() {
        let last = Mutex::default();
        return lead(&|board| tidier.tidy(&mut lock(&last), board));
    }
    team.run(&|| tidier.work(), || {
        // Said however this ends, or the helper would wait for ever.
        let _over = Over(&tidier);
        lead(&|board| {
            lock(&tidier.line).next = Some(board);
            tidier.came.notify_one();
        })
    })
}

struct Tidier<'a> {
    asked: &'a Asked,
    run: &'a Run<Asked>,
    line: Mutex<Line>,
    /// Something in `line` changed.
    came: Condvar,
}

#[derive(Default)]
struct Line {
    /// The newest board, not begun.
    next: Option<Arc<Improved>>,
    /// No more will come.
    over: bool,
}

/// The last board tidied, as it was given and as it came out.
type Last = Option<(Arc<Improved>, Arc<Improved>)>;

impl Tidier<'_> {
    fn work(&self) {
        let mut last = None;
        loop {
            let mut line = lock(&self.line);
            while line.next.is_none() && !line.over {
                line = self.came.wait(line).unwrap_or_else(|e| e.into_inner());
            }
            let Some(board) = line.next.take() else {
                return;
            };
            drop(line);
            self.tidy(&mut last, board);
        }
    }

    /// `board` tidied and put where it's found, if this run is still the last
    /// one started. One `last` was is only given its new counts.
    fn tidy(&self, last: &mut Last, board: Arc<Improved>) {
        let known = last
            .as_ref()
            .filter(|(was, _)| was.drawing == board.drawing);
        let tidy = Arc::new(match known {
            Some((_, tidy)) => Improved {
                drawing: tidy.drawing.clone(),
                after: tidy.after,
                ..(*board).clone()
            },
            None => self.asked.tidied(&board),
        });
        *last = Some((board, tidy.clone()));
        self.run.update_late(|now| {
            now.clock.found(tidy.after.cost());
            now.found = Some(tidy);
        });
    }
}

/// Dropped, no more boards will come.
struct Over<'a, 'b>(&'a Tidier<'b>);

impl Drop for Over<'_, '_> {
    fn drop(&mut self) {
        lock(&self.0.line).over = true;
        self.0.came.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::asked;
    use super::*;
    use crate::suggest::job::improve::ImproveJob;
    use crate::suggest::{improve, Improve};

    /// Each new best board of [`asked`], as routed.
    fn boards() -> Vec<Arc<Improved>> {
        let asked = asked();
        let ask = Improve {
            drawing: &asked.drawing,
            footprints: &asked.footprints,
            engines: &asked.engines,
            budget: asked.steps,
            finish: false,
            from: None,
            shorten: None,
            clear: false,
            scope: None,
        };
        let mut boards = Vec::new();
        let mut found = |board: &Improved| boards.push(Arc::new(board.clone()));
        improve(ask, &mut || true, &mut found).expect("a board");
        boards
    }

    #[test]
    fn the_last_board_given_is_found_tidied_even_after_a_stop() {
        let boards = boards();
        assert!(boards.len() > 1);
        let last = boards.last().unwrap();
        let job = ImproveJob::new(asked());
        let run = job.start().unwrap();
        with_tidier(job.asked(), &run, |give| {
            boards.iter().for_each(|board| give(board.clone()));
            job.stop();
        });
        let found = job.found().expect("the last board");
        let tidy = job.asked().tidied(last);
        assert_eq!((&found.drawing, found.after), (&tidy.drawing, tidy.after));

        // Given again with more tries counted, it's the same board.
        let run = job.start().unwrap();
        with_tidier(job.asked(), &run, |give| {
            give(last.clone());
            let tries = last.tries + 7;
            give(Arc::new(Improved {
                tries,
                ..(**last).clone()
            }));
        });
        let again = job.found().unwrap();
        assert_eq!((&again.drawing, again.after), (&tidy.drawing, tidy.after));
        assert_eq!(again.tries, last.tries + 7);
    }

    #[test]
    fn a_run_another_has_followed_changes_nothing() {
        let boards = boards();
        let job = ImproveJob::new(asked());
        let run = job.start().unwrap();
        let mut next = None;
        with_tidier(job.asked(), &run, |give| {
            job.stop();
            next = job.start();
            give(boards[0].clone());
        });
        assert!(next.is_some() && job.found().is_none());
    }
}
