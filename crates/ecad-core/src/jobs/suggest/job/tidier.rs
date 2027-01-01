//! Takes the needless turns out of each way Route finds while it looks for
//! the next ([`with_tidier`]), on a thread of its own: Route's stages wait
//! for whoever hears them.

use std::sync::mpsc::channel;
use std::sync::Mutex;

use super::{Asked, Run};
use crate::engine::threads;
use crate::suggest::candidates::Judge;
use crate::suggest::improve::way_with_fewer_turns;
use crate::suggest::Candidate;
use crate::threads::{lock, Team};

/// `lead` given what takes each way `run` finds, to tidy and add to those
/// found, in order; back once all have been. With one thread each is tidied
/// as it's given.
pub(super) fn with_tidier(asked: &Asked, run: &Run<Asked>, lead: impl FnOnce(&dyn Fn(Candidate))) {
    let tidy = |judge: &mut Judge<'_>, way: Candidate| {
        let on = (&*asked.drawing, &asked.footprints);
        let tidy = way_with_fewer_turns(judge, on, &way);
        run.update_late(|now| {
            now.laying.clear();
            now.clock.found(tidy.cost());
            now.found.push(tidy);
        });
    };
    let judge = || Judge::new(&asked.drawing, &asked.footprints);
    let team = Team::gather(usize::from(threads() > 1));
    if team.is_empty() {
        let judge = Mutex::new(judge());
        return lead(&|way| tidy(&mut lock(&judge), way));
    }
    let (give, ways) = channel();
    let ways = Mutex::new(ways);
    let work = || {
        let mut judge = judge();
        // Until the lead has ended, and `give` with it.
        lock(&ways).iter().for_each(|way| tidy(&mut judge, way));
    };
    team.run(&work, move || {
        lead(&|way| {
            // Only a helper that panicked isn't there, and that carries on
            // from the team.
            let _ = give.send(way);
        });
    });
}
