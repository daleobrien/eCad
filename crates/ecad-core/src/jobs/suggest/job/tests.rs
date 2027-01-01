//! Route jobs on the test's own thread, so nothing depends on timing: run
//! through, stopped partway and carried on, stopped at the edges, and
//! dropped; each compared with `candidates_every` called directly.

use std::path::Path;

use super::*;
use crate::connections::Connections;
use crate::footprints;
use crate::suggest::{candidates_every, lay, put, Suggestion};
use crate::BoardCopper;

/// A board from the KiCad fixtures, what it needs routed, and every engine.
fn asked(name: &str) -> Asked {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kicad")
        .join(name);
    let imported = crate::kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    of(drawing)
}

/// Everything unrouted in `drawing`, by every engine.
fn of(drawing: Drawing) -> Asked {
    let footprints = footprints::for_board(&drawing, None);
    let wanted = Connections::new(&BoardCopper::new(&drawing, &footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    Asked {
        drawing: Arc::new(drawing),
        footprints,
        wanted,
        engines: engines().to_vec(),
        push: false,
    }
}

/// The crossed board with its outline drawn round R1 alone: nothing can
/// reach R2.
fn walled_in() -> Asked {
    let mut drawing = (*asked("crossed.kicad_pcb").drawing).clone();
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    let least = board.placements.iter().map(|p| p.offset.x);
    let edge = least.fold(f64::MAX, f64::min) + 3.0;
    for p in &mut board.outline {
        p.x = p.x.min(edge);
    }
    of(drawing)
}

/// The ways `candidates_every` finds for `asked`.
fn direct(asked: &Asked) -> Vec<Candidate> {
    candidates_every(
        &asked.drawing,
        &asked.footprints,
        &asked.wanted,
        &asked.engines,
        None,
        &mut || true,
        &mut |_| {},
    )
}

/// Points to the nearest micrometre.
fn round(points: &[crate::Pt]) -> Vec<(i64, i64)> {
    let um = |v: f64| (v * 1000.0).round() as i64;
    points.iter().map(|p| (um(p.x), um(p.y))).collect()
}

/// A suggestion's ends and copper, without its ids (new every run).
fn copper(s: &Suggestion) -> String {
    let what = match &s.result {
        Err(why) => why.reason.clone(),
        Ok(laying) => {
            let tracks = laying.tracks.iter();
            let tracks: Vec<_> = tracks
                .map(|t| {
                    (
                        t.layer,
                        round(&[crate::Pt::new(t.width, 0.0)]),
                        round(&t.points),
                    )
                })
                .collect();
            let vias: Vec<_> = laying.vias.iter().map(|v| round(&[v.at])).collect();
            format!("{tracks:?} {vias:?}")
        }
    };
    format!("{} to {}: {what}", s.from.label(), s.to.label())
}

/// The ways by name, each with its copper.
fn told(ways: &[Candidate]) -> Vec<(String, Vec<String>)> {
    ways.iter()
        .map(|c| (c.name.clone(), c.suggestions.iter().map(copper).collect()))
        .collect()
}

#[test]
fn the_fixtures_have_the_connections_the_tests_count_on() {
    assert_eq!(asked("crossed.kicad_pcb").wanted.len(), 2);
    assert_eq!(asked("ladder.kicad_pcb").wanted.len(), 24);
}

#[test]
fn a_job_run_through_finds_what_a_direct_call_does() {
    let asked = asked("crossed.kicad_pcb");
    let whole = told(&direct(&asked));
    assert!(whole.len() >= 2, "{whole:?}");
    let job = Job::new(asked);
    let before = job.status();
    assert_eq!((before.state, before.done), (State::Stopped, 0));
    job.start().unwrap().go();
    assert_eq!(told(&job.found()), whole);
    let after = job.status();
    assert_eq!(after.state, State::Done);
    assert_eq!((after.done, after.ways), (after.total, whole.len()));
    assert_eq!(after.percent(), 100);
    let best = |ways: &[Candidate]| ways[crate::suggest::best_first(ways)[0]].cost();
    let course = job.course();
    assert_eq!(course.betters.last().unwrap().cost, best(&job.found()));
}

/// Stop at step `at` of the first run, then carry on to the end.
fn stopped_at(asked: Asked, at: usize) -> Job {
    let job = Job::new(asked);
    let watch = job.clone();
    job.start().unwrap().go_with(&mut |n| {
        if n == at {
            watch.stop();
        }
    });
    assert_eq!(job.status().state, State::Stopped, "at step {at}");
    job.start().unwrap().go();
    assert_eq!(job.status().state, State::Done);
    job
}

#[test]
fn stopped_anywhere_and_carried_on_is_the_same_as_one_run() {
    let whole = told(&direct(&asked("crossed.kicad_pcb")));
    let total = Job::new(asked("crossed.kicad_pcb")).status().total;
    // Every step, the last one too, where the work was all but done.
    for at in 1..=total {
        let job = stopped_at(asked("crossed.kicad_pcb"), at);
        assert_eq!(told(&job.found()), whole, "stopped at {at} of {total}");
    }
}

#[test]
fn ways_that_route_nothing_are_not_listed_twice_after_a_stop() {
    let whole = told(&direct(&walled_in()));
    assert!(!whole.is_empty());
    let job = Job::new(walled_in());
    job.start().unwrap().go();
    let nothing = |c: &Candidate| c.routed == 0;
    assert!(job.found().iter().all(nothing), "R2 can't be reached");
    for at in 1..=job.status().total {
        let found = told(&stopped_at(walled_in(), at).found());
        assert_eq!(found, whole, "stopped at {at}");
    }
}

#[test]
fn a_job_stopped_before_its_thread_begins_does_nothing() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    let run = job.start().unwrap();
    job.stop();
    run.go();
    let status = job.status();
    assert_eq!((status.state, status.done), (State::Stopped, 0));
    assert_eq!(status.ways, 0);
}

#[test]
fn a_run_from_before_a_stop_changes_nothing_once_another_starts() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    let old = job.start().unwrap();
    job.stop();
    let new = job.start().unwrap();
    old.go();
    let status = job.status();
    assert_eq!((status.state, status.done), (State::Running, 0));
    assert_eq!(status.ways, 0);
    new.go();
    assert_eq!(job.status().state, State::Done);
}

/// The app's quick Stop then Resume: the old thread is still in the middle
/// of a way when the new run starts, and must not hand over what it finds.
#[test]
fn a_run_overtaken_partway_hands_nothing_more_over() {
    let whole = told(&direct(&asked("crossed.kicad_pcb")));
    let job = Job::new(asked("crossed.kicad_pcb"));
    let watch = job.clone();
    let mut next = None;
    job.start().unwrap().go_with(&mut |n| {
        if n == 1 {
            watch.stop();
            next = watch.start();
        }
    });
    let status = job.status();
    assert_eq!((status.state, status.done), (State::Running, 0));
    assert_eq!(status.ways, 0);
    next.unwrap().go();
    assert_eq!(told(&job.found()), whole);
}

#[test]
fn a_stop_goes_back_to_the_last_stage_finished() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    let watch = job.clone();
    // A stage is each connection routed, then as many steps for its twin.
    let stage = 2 * job.asked().wanted.len();
    let mut seen = 0;
    job.start().unwrap().go_with(&mut |n| {
        seen = watch.status().done;
        if n == stage + 1 {
            watch.stop();
        }
    });
    assert_eq!(seen, stage + 1, "each step counts as it's done");
    assert_eq!(job.status().done, stage);
}

#[test]
fn only_a_job_not_running_and_not_done_starts() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    let run = job.start().unwrap();
    assert!(job.start().is_none(), "running");
    run.go();
    assert!(job.start().is_none(), "done");
    job.stop();
    assert_eq!(job.status().state, State::Done, "nothing to stop");
}

#[test]
fn a_run_dropped_fails_the_job_which_can_start_again() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    drop(job.start().unwrap());
    assert_eq!(job.status().state, State::Failed);
    job.start().unwrap().go();
    assert_eq!(job.status().state, State::Done);
}

#[test]
fn a_panic_on_the_thread_fails_the_job() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    let run = job.start().unwrap();
    let thread = std::thread::spawn(move || run.go_with(&mut |_| panic!("on purpose")));
    let status = job.wait(Duration::from_secs(60));
    assert_eq!(status.state, State::Failed);
    assert!(thread.join().is_err());
}

#[test]
fn waiting_gives_up_in_time_and_returns_at_once_when_not_running() {
    let job = Job::new(asked("crossed.kicad_pcb"));
    let long = Duration::from_secs(3600);
    assert_eq!(job.wait(long).state, State::Stopped);
    let run = job.start().unwrap();
    assert_eq!(job.wait(Duration::ZERO).state, State::Running);
    let watch = job.clone();
    let waiting = std::thread::spawn(move || watch.wait(long).state);
    run.go();
    assert_eq!(waiting.join().unwrap(), State::Done);
}

#[test]
fn a_run_counts_every_connection() {
    // 30 connections, 18 ways: six connections in shows 1%, long
    // before the first way (30 of them) ends.
    assert_eq!(percent(0, 540), 0);
    assert_eq!(percent(6, 540), 1);
    assert_eq!(percent(270, 540), 50);
    // Not 100 until it's done; nothing to count is 0.
    assert_eq!(percent(540, 540), 99);
    assert_eq!(percent(3, 0), 0);
    let status = |state| Status {
        state,
        done: 540,
        total: 540,
        ways: 0,
    };
    assert_eq!(status(State::Running).percent(), 99);
    assert_eq!(status(State::Done).percent(), 100);
}

#[test]
fn the_engine_chosen_goes_first() {
    let ids = |first| -> Vec<&str> { engine_order(first).iter().map(|e| e.id()).collect() };
    let all: Vec<&str> = engines().iter().map(|e| e.id()).collect();
    let last = engines()[all.len() - 1];
    assert_eq!(ids(last)[0], last.id());
    assert_eq!(ids(last).len(), all.len());
    assert_eq!(ids(crate::engine::by_id("best")), all);
}

#[test]
fn laying_a_way_puts_each_route_found_in_turn() {
    let asked = asked("crossed.kicad_pcb");
    let mut way = direct(&asked)[0].suggestions.clone();
    assert!(way.iter().all(|s| s.result.is_ok()));
    // One that found no way is passed over.
    way.push(Suggestion {
        result: Err(crate::suggest::Why::plain("no way")),
        ..way[0].clone()
    });
    let mut laid = (*asked.drawing).clone();
    assert_eq!(lay(&mut laid, &way), 2);
    let mut by_hand = (*asked.drawing).clone();
    for laying in way.iter().filter_map(|s| s.result.as_ref().ok()) {
        put(&mut by_hand, laying);
    }
    assert!(laid == by_hand);
    let after = Connections::new(&BoardCopper::new(&laid, &asked.footprints));
    assert!(after.list.is_empty());
}

#[test]
fn the_first_way_can_be_seen_growing() {
    let job = Job::new(asked("ladder.kicad_pcb"));
    let watch = job.clone();
    let mut seen = Vec::new();
    job.start().unwrap().go_with(&mut |_| {
        seen.push((watch.status().ways, watch.laying()));
    });
    let growing: Vec<_> = seen.iter().filter(|(ways, _)| *ways == 0).collect();
    assert!(growing.len() > 1);
    for (i, pair) in growing.windows(2).enumerate() {
        let (a, b) = (&pair[0].1, &pair[1].1);
        assert!(b.starts_with(a), "it only grows, step {i}");
    }
    let last = &growing.last().unwrap().1;
    assert!(last.len() > 1 && last.iter().all(|s| s.result.is_ok()));
    let rest = seen.iter().filter(|(ways, _)| *ways > 0);
    assert!(rest.map(|(_, laying)| laying.len()).all(|n| n == 0));
    // Nor is anything left of it once it's stopped.
    let job = Job::new(asked("ladder.kicad_pcb"));
    let watch = job.clone();
    job.start().unwrap().go_with(&mut |n| {
        if n == 3 {
            assert!(!watch.laying().is_empty());
            watch.stop();
        }
    });
    assert!(job.laying().is_empty());
}
