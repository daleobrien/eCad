//! The routing and history commands end to end, on their real threads: a
//! board routed, its ways listed, one laid, undone and redone, compared with
//! core's own calls; and what's refused.

use std::path::{Path, PathBuf};

use ecad_api::reply::*;
use ecad_api::{Api, ApiError, Config, ErrorCode};
use ecad_core::connections::Connections;
use ecad_core::suggest::{best_first, candidates_every};
use ecad_core::{document, engine, footprints, BoardCopper, Drawing};
use serde_json::{json, Value};

struct Board {
    api: Api,
    root: PathBuf,
    session: String,
}

impl Board {
    /// KiCad fixture `file`, imported and saved as `board.ecad`.
    fn new(name: &str, file: &str) -> Board {
        let root = std::env::temp_dir().join(format!("ecad-route-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures/kicad");
        std::fs::copy(fixtures.join(file), root.join(file)).unwrap();
        let api = Api::new(Config {
            roots: vec![root.clone()],
            library: None,
        })
        .unwrap();
        let mut board = Board {
            api,
            root,
            session: String::new(),
        };
        let opened: Opened = board.ok("import_kicad_board", json!({"path": file}));
        board.session = opened.session.id;
        let _: SessionInfo = board.on("save_as", json!({"path": "board.ecad"}));
        board
    }

    fn call(&mut self, name: &str, mut args: Value) -> Result<Value, ApiError> {
        args["command"] = name.into();
        self.api.call_json(args)
    }

    fn ok<T: serde::de::DeserializeOwned>(&mut self, name: &str, args: Value) -> T {
        let reply = self.call(name, args.clone());
        let reply = reply.unwrap_or_else(|e| panic!("{name} {args}: {e}"));
        serde_json::from_value(reply).unwrap()
    }

    fn refused(&mut self, name: &str, args: Value) -> ErrorCode {
        match self.call(name, args.clone()) {
            Ok(reply) => panic!("{name} {args} gave {reply}"),
            Err(error) => error.code,
        }
    }

    /// `args` with the session.
    fn with_session(&self, mut args: Value) -> Value {
        args["session"] = self.session.clone().into();
        args
    }

    /// A command on the session.
    fn on<T: serde::de::DeserializeOwned>(&mut self, name: &str, args: Value) -> T {
        let args = self.with_session(args);
        self.ok(name, args)
    }

    /// Route with `args`, and wait for the end.
    fn routed(&mut self, args: Value) -> JobStatus {
        let began: JobStatus = self.on("route", args);
        let done: JobStatus = self.ok("job_wait", json!({"job": began.job, "timeout_s": 600}));
        assert_eq!(done.state, JobState::Done);
        assert_eq!(done.percent, 100);
        assert_eq!(done.job, began.job);
        done
    }

    fn text(&mut self) -> String {
        self.on::<TextForm>("text_form", json!({})).text
    }

    /// The session's drawing, written out and read back.
    fn drawing(&mut self, file: &str) -> Drawing {
        let _: SessionInfo = self.on("save_as", json!({"path": file}));
        document::load_drawing(self.root.join(file)).unwrap()
    }
}

/// The board's copper with no ids: tracks and vias to the micrometre, in
/// order.
fn copper(drawing: &Drawing) -> Vec<String> {
    let um = |v: f64| (v * 1000.0).round() as i64;
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_ref().unwrap();
    let tracks = board.tracks.iter().map(|t| {
        let points: Vec<_> = t.points.iter().map(|p| (um(p.x), um(p.y))).collect();
        format!("{:?} {} {points:?}", t.layer, um(t.width))
    });
    let vias = board
        .vias
        .iter()
        .map(|v| format!("via {} {}", um(v.at.x), um(v.at.y)));
    tracks.chain(vias).collect()
}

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
