//! The routing and history commands end to end, on their real threads: a
//! board routed, its ways listed, one laid, undone and redone, compared with
//! core's own calls; and what's refused.

mod common;

use common::{copper, Board};
use ecad_api::reply::*;
use ecad_api::ErrorCode;
use ecad_core::connections::Connections;
use ecad_core::suggest::{best_first, candidates_every, improve, improve_steps, Improve};
use ecad_core::{document, engine, footprints, BoardCopper};
use serde_json::json;

#[test]
fn a_board_is_routed_and_the_best_way_laid_as_core_would() {
    let mut board = Board::new("lay", "crossed.kicad_pcb");
    // The same, by core alone.
    let mut drawing = document::load_drawing(board.root.join("board.ecad")).unwrap();
    let found = footprints::for_board(&drawing, None);
    let wanted: Vec<_> = Connections::new(&BoardCopper::new(&drawing, &found))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let ways = candidates_every(
        &drawing,
        &found,
        &wanted,
        engine::engines(),
        None,
        &mut || true,
        &mut |_| {},
    );
    let best = best_first(&ways)[0];
    ecad_core::suggest::lay(&mut drawing, &ways[best].suggestions);

    let job = board.routed(json!({}));
    assert_eq!((job.connections, job.ways), (2, ways.len()));
    let list: CandidateList = board.ok("candidates", json!({"job": job.job}));
    assert!(list.current);
    assert_eq!((list.best, list.missed_of), (Some(best), Some(best)));
    assert!(list.missed.is_empty());
    let order: Vec<usize> = list.ways.iter().map(|w| w.way).collect();
    assert_eq!(order, best_first(&ways));
    for row in &list.ways {
        let way = &ways[row.way];
        assert_eq!(row.name, way.name);
        assert_eq!(row.summary, way.summary());
        assert_eq!((row.routed, row.vias), (way.routed, way.vias));
    }

    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert_eq!((laid.way, laid.laid, laid.missed), (best, 2, 0));
    assert_eq!(laid.session.revision, job.revision + 1);
    assert!(laid.session.dirty);
    let after: ConnectionList = board.on("connections", json!({}));
    assert_eq!(after.unrouted, 0);
    let steps: HistoryInfo = board.on("history", json!({}));
    assert_eq!((steps.undo, steps.redo), (1, 0));
    assert_eq!(copper(&board.drawing("laid.ecad")), copper(&drawing));
}

#[test]
fn undo_and_redo_step_through_a_lay_and_the_revision_only_goes_up() {
    let mut board = Board::new("undo", "crossed.kicad_pcb");
    let before = board.text();
    let job = board.routed(json!({}));
    let laid: Laid = board.ok(
        "lay",
        json!({"job": job.job, "base_revision": job.revision}),
    );
    let with_way = board.text();
    assert_ne!(with_way, before);

    let back: HistoryInfo = board.on("undo", json!({}));
    assert_eq!((back.undo, back.redo), (0, 1));
    assert_eq!(back.session.revision, laid.session.revision + 1);
    assert_eq!(board.text(), before);
    let open: ConnectionList = board.on("connections", json!({}));
    assert_eq!(open.unrouted, 2);
    // The board is as the job began on, but it's another revision.
    let list: CandidateList = board.ok("candidates", json!({"job": job.job}));
    assert!(!list.current && !list.ways.is_empty());
    let again = json!({"job": job.job});
    assert_eq!(board.refused("lay", again), ErrorCode::Conflict);

    let forward: HistoryInfo = board.on("redo", json!({}));
    assert_eq!((forward.undo, forward.redo), (1, 0));
    assert_eq!(forward.session.revision, back.session.revision + 1);
    assert_eq!(board.text(), with_way);
    let nothing = board.with_session(json!({}));
    assert_eq!(board.refused("redo", nothing), ErrorCode::Conflict);
    // A revision seen before the undo is stale now.
    let stale = board.with_session(json!({"base_revision": laid.session.revision}));
    assert_eq!(board.refused("undo", stale.clone()), ErrorCode::Conflict);
    assert_eq!(board.refused("redo", stale.clone()), ErrorCode::Conflict);
    assert_eq!(board.refused("route", stale), ErrorCode::Conflict);
}

#[test]
fn a_chosen_way_is_the_one_laid() {
    let mut board = Board::new("chosen", "crossed.kicad_pcb");
    let job = board.routed(json!({}));
    let list: CandidateList = board.ok("candidates", json!({"job": job.job}));
    let last = list.ways.last().unwrap();
    assert_ne!(Some(last.way), list.best);
    let stale = json!({"job": job.job, "way": last.way, "base_revision": 99});
    assert_eq!(board.refused("lay", stale), ErrorCode::Conflict);
    let none = json!({"job": job.job, "way": 99});
    assert_eq!(board.refused("lay", none.clone()), ErrorCode::NotFound);
    assert_eq!(board.refused("candidates", none), ErrorCode::NotFound);
    let laid: Laid = board.ok("lay", json!({"job": job.job, "way": last.way}));
    assert_eq!((laid.way, &laid.name), (last.way, &last.name));
}

#[test]
fn only_the_nets_parts_and_engines_named_are_routed() {
    let mut board = Board::new("some", "crossed.kicad_pcb");
    let one = board.routed(json!({"nets": ["GND"], "engines": ["maze"]}));
    assert_eq!(one.connections, 1);
    let list: CandidateList = board.ok("candidates", json!({"job": one.job}));
    // One engine: its ways are named by their order alone.
    assert!(list.ways.iter().all(|w| !w.name.contains("Topological")));
    let part = board.routed(json!({"parts": ["R1"], "push_aside": true}));
    assert_eq!(part.connections, 2);
    // Either will do; and the last job has gone.
    let both = board.routed(json!({"nets": ["GND"], "parts": ["R2"]}));
    assert_eq!(both.connections, 2);
    let old = json!({"job": one.job});
    assert_eq!(board.refused("job_status", old), ErrorCode::NotFound);

    // Half laid: the rest is still to route, and then nothing.
    let one = board.routed(json!({"nets": ["GND"]}));
    let _: Laid = board.ok("lay", json!({"job": one.job}));
    let gone = board.with_session(json!({"nets": ["GND"]}));
    assert_eq!(board.refused("route", gone), ErrorCode::BadArgument);
    assert_eq!(board.routed(json!({})).connections, 1);
}

#[test]
fn what_cannot_be_routed_is_refused_by_name() {
    let mut board = Board::new("bad", "crossed.kicad_pcb");
    let cases = [
        (json!({"nets": ["NOPE"]}), ErrorCode::NotFound),
        (json!({"parts": ["R9"]}), ErrorCode::NotFound),
        (json!({"engines": ["best"]}), ErrorCode::BadArgument),
        (json!({"engines": []}), ErrorCode::BadArgument),
        (json!({"engines": ["maze", "maze"]}), ErrorCode::BadArgument),
        (json!({"nets": []}), ErrorCode::BadArgument),
        (json!({"net": "GND"}), ErrorCode::BadArgument),
        (json!({"base_revision": 99}), ErrorCode::Conflict),
    ];
    for (args, code) in cases {
        let args = board.with_session(args);
        assert_eq!(board.refused("route", args.clone()), code, "{args}");
    }
    for name in ["job_status", "job_wait", "job_stop", "job_resume"] {
        let nope = json!({"job": "nope"});
        assert_eq!(board.refused(name, nope), ErrorCode::NotFound, "{name}");
    }
    let new: Opened = board.ok("new", json!({}));
    let empty = json!({"session": new.session.id});
    assert_eq!(board.refused("route", empty.clone()), ErrorCode::NotFound);
    assert_eq!(board.refused("undo", empty), ErrorCode::Conflict);
}

#[test]
fn a_stopped_job_keeps_its_ways_and_resumes_only_on_the_same_drawing() {
    let mut board = Board::new("ladder", "ladder.kicad_pcb");
    // One net laid, for a step to undo.
    let one = board.routed(json!({"nets": ["/N1"], "engines": ["topo"]}));
    let _: Laid = board.ok("lay", json!({"job": one.job}));
    // The rest take far longer than it takes to say stop.
    let job: JobStatus = board.on("route", json!({}));
    assert_eq!(job.connections, 23);
    let stopped: JobStatus = board.ok("job_stop", json!({"job": job.job}));
    assert_eq!(stopped.state, JobState::Stopped);
    let waited: JobStatus = board.ok("job_wait", json!({"job": job.job}));
    assert_eq!(waited, stopped);
    let resumed: JobStatus = board.ok("job_resume", json!({"job": job.job}));
    assert_eq!(resumed.state, JobState::Running);
    let busy = board.with_session(json!({}));
    assert_eq!(board.refused("undo", busy), ErrorCode::Conflict);
    let _: JobStatus = board.ok("job_stop", json!({"job": job.job}));
    // Stopped, the drawing can change; the job can't then carry on.
    let _: HistoryInfo = board.on("undo", json!({}));
    let resume = json!({"job": job.job});
    assert_eq!(board.refused("job_resume", resume), ErrorCode::Conflict);
}

#[test]
fn a_board_that_can_only_be_neater_is_offered_and_said_to_be() {
    let bare = Board::new("improve-neater-bare", "kicad10.kicad_pcb");
    let mut drawing = document::load_drawing(bare.root.join("board.ecad")).unwrap();
    // Routed as well as it can be, but not laid neatly.
    ecad_core::trim::clear_tracks_and_vias(&mut drawing);
    let found = footprints::for_board(&drawing, None);
    let open = Connections::new(&BoardCopper::new(&drawing, &found)).list;
    let wanted: Vec<_> = open.into_iter().map(|c| (c.from, c.to)).collect();
    let ways = ecad_core::suggest::suggest(&drawing, &found, &wanted);
    ecad_core::suggest::lay(&mut drawing, &ways);
    let mut board = Board::of("improve-neater-routed", &drawing);
    let began: JobStatus = board.on("improve", json!({}));
    let wait = json!({"job": began.job, "timeout_s": 600});
    let job: JobStatus = board.ok("job_wait", wait);
    assert_eq!((job.state, job.ways), (JobState::Done, 1));
    let improved = job.improved.expect("a neater board");
    assert!(improved.only_neater);
    let (was, now) = (improved.before, improved.after);
    assert_eq!((was.vias, was.bends), (now.vias, now.bends));
    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert_eq!(laid.session.revision, job.revision + 1);
}

#[test]
fn a_board_is_improved_as_core_would_and_laid_as_one_step() {
    let mut board = Board::new("improve", "crossed.kicad_pcb");
    let before = board.text();
    let drawing = document::load_drawing(board.root.join("board.ecad")).unwrap();
    let found = footprints::for_board(&drawing, None);
    let engines = engine::engines();
    let ask = Improve {
        drawing: &drawing,
        footprints: &found,
        engines,
        budget: improve_steps(&drawing, &found, engines),
        finish: false,
        from: None,
        shorten: None,
        clear: false,
        scope: None,
    };
    let best = improve(ask, &mut || true, &mut |_| {}).unwrap();

    let began: JobStatus = board.on("improve", json!({}));
    let job: JobStatus = board.ok("job_wait", json!({"job": began.job, "timeout_s": 600}));
    assert_eq!((job.kind, job.state), (JobKind::Improve, JobState::Done));
    let improved = job.improved.expect("a better board");
    assert_eq!((improved.before.unrouted, improved.after.unrouted), (2, 0));
    assert_eq!(improved.after.length, best.after.length);
    assert_eq!(improved.swaps.len(), best.swaps.len());
    assert!(!improved.only_neater);
    assert!(improved.after.score < improved.before.score || improved.before.unrouted > 0);
    // It has no ways to list or choose from.
    let ways = json!({"job": job.job});
    assert_eq!(board.refused("candidates", ways), ErrorCode::BadArgument);
    let way = json!({"job": job.job, "way": 0});
    assert_eq!(board.refused("lay", way), ErrorCode::BadArgument);

    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert_eq!(
        (laid.name.as_str(), laid.laid, laid.missed),
        ("Improve", 2, 0)
    );
    assert_eq!(laid.session.revision, job.revision + 1);
    let after: ConnectionList = board.on("connections", json!({}));
    assert_eq!(after.unrouted, 0);
    assert_eq!(
        copper(&board.drawing("improved.ecad")),
        copper(&best.drawing)
    );
    // Laid once: the drawing has moved on.
    let again = json!({"job": job.job});
    assert_eq!(board.refused("lay", again), ErrorCode::Conflict);
    let _: HistoryInfo = board.on("undo", json!({}));
    assert_eq!(board.text(), before);
}

#[test]
fn improving_thoroughly_takes_more_steps_and_routes_it_all() {
    let mut board = Board::new("improve-thorough", "crossed.kicad_pcb");
    let mut totals = Vec::new();
    for effort in ["quick", "thorough"] {
        let began: JobStatus = board.on("improve", json!({"effort": effort}));
        let job: JobStatus = board.ok("job_wait", json!({"job": began.job, "timeout_s": 600}));
        assert_eq!((job.kind, job.state), (JobKind::Improve, JobState::Done));
        assert_eq!(job.improved.expect("a better board").after.unrouted, 0);
        totals.push(job.total);
    }
    assert_eq!(totals[1], totals[0] * 5);
}

#[test]
fn asked_for_neater_it_still_routes_it_all() {
    let mut board = Board::new("improve-neater", "crossed.kicad_pcb");
    let began: JobStatus = board.on("improve", json!({"neater": true}));
    let job: JobStatus = board.ok("job_wait", json!({"job": began.job, "timeout_s": 600}));
    assert_eq!((job.kind, job.state), (JobKind::Improve, JobState::Done));
    let improved = job.improved.expect("a better board");
    assert_eq!((improved.after.unrouted, improved.after.broken), (0, 0));
    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert_eq!(laid.laid, 2);
}

#[test]
fn what_cannot_be_improved_is_refused() {
    let mut board = Board::new("improve-bad", "crossed.kicad_pcb");
    let cases = [
        (json!({"engines": ["best"]}), ErrorCode::BadArgument),
        (json!({"steps": 0}), ErrorCode::BadArgument),
        (json!({"effort": "most"}), ErrorCode::BadArgument),
        (json!({"nets": ["GND"]}), ErrorCode::BadArgument),
        (json!({"base_revision": 99}), ErrorCode::Conflict),
    ];
    for (args, code) in cases {
        let args = board.with_session(args);
        assert_eq!(board.refused("improve", args.clone()), code, "{args}");
    }
    let new: Opened = board.ok("new", json!({}));
    let empty = json!({"session": new.session.id});
    assert_eq!(board.refused("improve", empty), ErrorCode::NotFound);
}
