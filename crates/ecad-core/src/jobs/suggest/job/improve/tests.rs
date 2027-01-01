//! Improve jobs on the test's own thread: run through, stopped at every
//! step and carried on, and whether what's found still fits a drawing.

use std::collections::HashSet;
use std::path::Path;

use super::super::State;
use super::*;
use crate::board_copper::BoardCopper;
use crate::connections::Connections;
use crate::engine::engines;
use crate::footprints;
use crate::neat::neatness;
use crate::suggest::{improve_steps, lay, shorten_steps, suggest};
use crate::trim::clear_tracks_and_vias;

/// The crossed board, no tracks on it.
pub(super) fn asked() -> Asked {
    asked_of("crossed")
}

fn asked_of(name: &str) -> Asked {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kicad")
        .join(format!("{name}.kicad_pcb"));
    let imported = crate::kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    let footprints = footprints::for_board(&drawing, None);
    Asked {
        steps: improve_steps(&drawing, &footprints, engines()),
        drawing: Arc::new(drawing),
        footprints,
        engines: engines().to_vec(),
        effort: Effort::Quick,
        shorten: None,
        scope: None,
        neater: false,
    }
}

#[test]
fn run_through_it_finds_what_a_direct_call_does() {
    let asked = asked();
    assert!(asked.steps > 0);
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
    let direct = improve(ask, &mut || true, &mut |_| {}).unwrap();
    let job = ImproveJob::new(asked);
    assert!(job.found().is_none());
    job.start().unwrap().go();
    let status = job.status();
    assert_eq!((status.state, status.percent()), (State::Done, 100));
    let found = job.found().expect("a better board");
    assert!(found.better());
    assert_eq!(found.after.open, 0);
    assert_eq!(found.after, direct.after);
    assert_eq!(found.steps, direct.steps);
    assert_eq!(found.routings, direct.routings);
    // Each new best is noted, the last of them the one found.
    let course = job.course();
    let last = course.betters.last().expect("it got better");
    assert_eq!(last.cost, found.after.cost());
    for pair in course.betters.windows(2) {
        assert!(pair[0].at <= pair[1].at);
        assert!(pair[1].cost.compare(&pair[0].cost).is_lt());
    }
    assert!(last.at <= course.ran);
    assert_eq!(job.course().ran, course.ran, "it's over");
}

#[test]
fn stopped_anywhere_and_carried_on_it_ends_no_worse_than_it_stopped() {
    let whole = ImproveJob::new(asked());
    let mut steps = 0;
    whole.start().unwrap().go_with(&mut |n| steps = n);
    for at in 1..=steps {
        let job = ImproveJob::new(asked());
        let watch = job.clone();
        job.start().unwrap().go_with(&mut |n| {
            if n == at {
                watch.stop();
            }
        });
        assert_eq!(job.status().state, State::Stopped, "at {at}");
        let then = job.found();
        job.start().unwrap().go();
        assert_eq!(job.status().state, State::Done, "at {at}");
        let found = job.found().expect("a better board");
        assert_eq!((found.after.broken, found.after.open), (0, 0), "at {at}");
        if let Some(then) = then {
            let (now, then) = (found.after.cost(), then.after.cost());
            assert!(now.compare(&then).is_le(), "at {at}");
        }
    }
}

#[test]
fn what_saving_changes_leaves_it_fitting_and_an_edit_does_not() {
    let asked = asked();
    let mut saved = (*asked.drawing).clone();
    saved.view = Some(Default::default());
    assert!(asked.still(&saved));
    // Footprints kept in it, or not there yet, but not one changed.
    let kept = std::mem::take(&mut saved.footprints);
    assert!(asked.still(&saved));
    saved.footprints = kept;
    let mut changed = saved.clone();
    let footprint = changed.footprints.values_mut().next().unwrap();
    footprint.pads[0].center.x += 0.1;
    assert!(!asked.still(&changed));
    let mut moved = saved.clone();
    let page = moved.board_page_index().unwrap();
    let board = moved.pages[page].board.as_mut().unwrap();
    board.placements[0].offset.x += 1.0;
    assert!(!asked.still(&moved));

    let job = ImproveJob::new(asked);
    job.start().unwrap().go();
    let found = job.found().unwrap();
    let onto = found.onto(&saved);
    assert_eq!(
        (&onto.view, &onto.footprints),
        (&saved.view, &saved.footprints)
    );
    assert_eq!(onto.pages, found.drawing.pages);
}

#[test]
fn shortening_some_routes_carries_on_with_just_those() {
    let mut routed = asked();
    let job = ImproveJob::new(asked());
    job.start().unwrap().go();
    routed.drawing = Arc::new(job.found().unwrap().drawing.clone());
    let page = routed.drawing.board_page_index().unwrap();
    let board = |d: &Drawing| d.pages[page].board.clone().unwrap();
    let before = board(&routed.drawing);
    let only = Some(HashSet::from([before.routes[0].tracks[0]]));
    let shorten = Shorten { only };
    let steps = shorten_steps(&routed.drawing, &shorten, &routed.engines);
    assert_eq!(steps % routed.engines.len(), 0);
    for at in 1..=3 {
        let job = ImproveJob::new(Asked {
            drawing: routed.drawing.clone(),
            footprints: routed.footprints.clone(),
            engines: routed.engines.clone(),
            effort: Effort::Quick,
            steps,
            shorten: Some(shorten.clone()),
            scope: None,
            neater: false,
        });
        let watch = job.clone();
        job.start().unwrap().go_with(&mut |n| {
            if n == at {
                watch.stop();
            }
        });
        if let Some(run) = job.start() {
            run.go();
        }
        assert_eq!(job.status().state, State::Done, "at {at}");
        if let Some(found) = job.found() {
            let after = board(&found.drawing);
            assert!(before.routes[1..].iter().all(|r| r.intact(&after)));
        }
    }
}

/// [`asked`], thoroughly.
fn asked_thoroughly() -> ImproveJob {
    ImproveJob::new(Asked {
        effort: Effort::Thorough,
        steps: 200,
        ..asked()
    })
}

#[test]
fn a_thorough_job_says_what_it_is_at_and_carries_on_from_there() {
    let whole = asked_thoroughly();
    assert_eq!((whole.doing(), whole.stage_part()), (None, 0.0));
    let (mut steps, watch, mut seen) = (0, whole.clone(), Vec::new());
    whole.start().unwrap().go_with(&mut |n| {
        steps = n;
        seen.push((watch.doing().unwrap(), watch.stage_part()));
    });
    // Each stage fills from its own start.
    assert!(seen.iter().all(|(_, part)| (0.0..=1.0).contains(part)));
    for pair in seen.windows(2) {
        assert!(pair[0].0 != pair[1].0 || pair[0].1 <= pair[1].1, "{pair:?}");
    }
    assert_eq!(whole.doing(), Some(Doing::Breeding));
    let best = whole.found().expect("a better board");
    assert_eq!((best.after.broken, best.after.open), (0, 0));

    // Stopped in the last stage, then in it again: it ends just the same,
    // and what was done isn't done again.
    let job = asked_thoroughly();
    let mut done = 0;
    for more in [steps * 3 / 4, 9, usize::MAX] {
        let watch = job.clone();
        job.start().unwrap().go_with(&mut |n| {
            if n == more {
                watch.stop();
            }
        });
        let status = job.status();
        assert!(status.done >= done, "it carries on from {done}");
        done = status.done;
        assert_eq!(job.doing(), Some(Doing::Breeding));
    }
    assert_eq!(job.status().state, State::Done);
    let found = job.found().unwrap();
    assert_eq!((found.after, &found.steps), (best.after, &best.steps));
}

/// `asked` run through on `drawing`: the job.
fn run_on(drawing: &Drawing, asked: Asked) -> ImproveJob {
    let job = ImproveJob::new(Asked {
        drawing: Arc::new(drawing.clone()),
        ..asked
    });
    job.start().unwrap().go();
    assert_eq!(job.status().state, State::Done);
    job
}

#[test]
fn with_nothing_better_a_neater_board_is_offered_once_and_not_by_shorten() {
    let asked = || asked_of("kicad10");
    let mut given = (*asked().drawing).clone();
    let footprints = asked().footprints;
    clear_tracks_and_vias(&mut given);
    let open = Connections::new(&BoardCopper::new(&given, &footprints)).list;
    let wanted: Vec<_> = open.into_iter().map(|c| (c.from, c.to)).collect();
    let ways = suggest(&given, &footprints, &wanted);
    assert_eq!(lay(&mut given, &ways), wanted.len());

    let job = run_on(&given, asked());
    let found = job.found().expect("a neater board");
    assert!(!found.better());
    let (was, now) = (found.before, found.after);
    assert_eq!((now.broken, now.open), (was.broken, was.open));
    assert_eq!((now.vias, now.bends), (was.vias, was.bends));
    assert!(now.length <= was.length + 1e-3);
    let neat = |d: &Drawing| neatness(&BoardCopper::new(d, &footprints)).sum();
    assert!(neat(&found.drawing) < neat(&given));
    assert!(job.course().betters.is_empty(), "it never got better");

    // Kept, there's nothing more to offer.
    assert!(run_on(&found.drawing, asked()).found().is_none());

    // Too few steps to find anything better: Shorten doesn't offer looks.
    let hurried = |shorten| Asked {
        steps: 0,
        shorten,
        ..asked()
    };
    assert!(run_on(&given, hurried(None)).found().is_some());
    let shorten = Some(Shorten::default());
    assert!(run_on(&given, hurried(shorten)).found().is_none());
}

#[test]
fn asked_for_neater_it_ends_by_laying_the_board_in_bundles() {
    let bare = || {
        let mut asked = asked_of("bga");
        clear_tracks_and_vias(Arc::make_mut(&mut asked.drawing));
        asked
    };
    let plain = ImproveJob::new(bare());
    plain.start().unwrap().go();
    assert_eq!(plain.bundling(), None);
    let plain = plain.found().expect("a better board");
    let ask = || {
        ImproveJob::new(Asked {
            neater: true,
            ..bare()
        })
    };
    let job = ask();
    let (watch, mut steps, mut began) = (job.clone(), 0, None);
    job.start().unwrap().go_with(&mut |n| {
        steps = n;
        if began.is_none() && watch.bundling().is_some() {
            began = Some(n);
        }
    });
    assert_eq!(job.status().state, State::Done);
    let found = job.found().expect("a neater board");
    let footprints = &job.asked().footprints;
    let neat = |d: &Drawing| neatness(&BoardCopper::new(d, footprints)).sum();
    assert!(neat(&found.drawing) < neat(&plain.drawing));
    let (a, b) = (plain.after, found.after);
    assert_eq!((a.broken, a.open), (b.broken, b.open));
    assert!(b.vias <= a.vias && b.length <= a.length * 1.01 + 1e-3);

    // Stopped in that, there's the board it had; carried on, it does only that,
    // and ends the same.
    let began = began.expect("it got to bundles");
    assert!(began < steps);
    let job = ask();
    let watch = job.clone();
    job.start().unwrap().go_with(&mut |n| {
        if n == (began + steps) / 2 {
            watch.stop();
        }
    });
    assert_eq!(job.status().state, State::Stopped);
    let done = job.status().done;
    assert_eq!(job.found().unwrap().after, plain.after);
    let mut more = 0;
    job.start().unwrap().go_with(&mut |n| more = n);
    assert_eq!(more, steps - began + 1);
    assert!(job.status().done >= done);
    assert_eq!(job.found().unwrap().after, found.after);
}
