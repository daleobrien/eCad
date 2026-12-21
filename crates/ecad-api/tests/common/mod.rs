//! What the API tests share: a board imported or built, in a session over a
//! folder of its own, and the calls on it.

// Each test binary uses some of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use ecad_api::reply::*;
use ecad_api::{Api, ApiError, Config, ErrorCode};
use ecad_core::{document, Drawing};
use serde_json::{json, Value};

pub struct Board {
    pub api: Api,
    pub root: PathBuf,
    pub session: String,
}

impl Board {
    /// KiCad fixture `file`, imported and saved as `board.ecad`.
    pub fn new(name: &str, file: &str) -> Board {
        let mut board = Board::empty(name);
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures/kicad");
        std::fs::copy(fixtures.join(file), board.root.join(file)).unwrap();
        let opened: Opened = board.ok("import_kicad_board", json!({"path": file}));
        board.session = opened.session.id;
        let _: SessionInfo = board.on("save_as", json!({"path": "board.ecad"}));
        board
    }

    /// `drawing`, saved as `board.ecad` and opened.
    pub fn of(name: &str, drawing: &Drawing) -> Board {
        let mut board = Board::empty(name);
        let bytes = document::write_drawing_text(drawing).unwrap();
        std::fs::write(board.root.join("board.ecad"), bytes).unwrap();
        let opened: Opened = board.ok("open", json!({"path": "board.ecad"}));
        board.session = opened.session.id;
        board
    }

    /// An API over a fresh folder, with no session.
    fn empty(name: &str) -> Board {
        let root = std::env::temp_dir().join(format!("ecad-api-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let api = Api::new(Config {
            roots: vec![root.clone()],
            library: None,
        })
        .unwrap();
        Board {
            api,
            root,
            session: String::new(),
        }
    }

    pub fn call(&mut self, name: &str, mut args: Value) -> Result<Value, ApiError> {
        args["command"] = name.into();
        self.api.call_json(args)
    }

    pub fn ok<T: serde::de::DeserializeOwned>(&mut self, name: &str, args: Value) -> T {
        let reply = self.call(name, args.clone());
        let reply = reply.unwrap_or_else(|e| panic!("{name} {args}: {e}"));
        serde_json::from_value(reply).unwrap()
    }

    pub fn refused(&mut self, name: &str, args: Value) -> ErrorCode {
        match self.call(name, args.clone()) {
            Ok(reply) => panic!("{name} {args} gave {reply}"),
            Err(error) => error.code,
        }
    }

    /// `args` with the session.
    pub fn with_session(&self, mut args: Value) -> Value {
        args["session"] = self.session.clone().into();
        args
    }

    /// A command on the session.
    pub fn on<T: serde::de::DeserializeOwned>(&mut self, name: &str, args: Value) -> T {
        let args = self.with_session(args);
        self.ok(name, args)
    }

    /// Route with `args`, and wait for the end.
    pub fn routed(&mut self, args: Value) -> JobStatus {
        let began: JobStatus = self.on("route", args);
        let done: JobStatus = self.ok("job_wait", json!({"job": began.job, "timeout_s": 600}));
        assert_eq!(done.state, JobState::Done);
        assert_eq!(done.percent, 100);
        assert_eq!(done.job, began.job);
        done
    }

    pub fn text(&mut self) -> String {
        self.on::<TextForm>("text_form", json!({})).text
    }

    /// The session's drawing, written out and read back.
    pub fn drawing(&mut self, file: &str) -> Drawing {
        let _: SessionInfo = self.on("save_as", json!({"path": file}));
        document::load_drawing(self.root.join(file)).unwrap()
    }

    /// The drawing as `board.ecad` has it.
    pub fn saved(&self) -> Drawing {
        document::load_drawing(self.root.join("board.ecad")).unwrap()
    }

    pub fn history(&mut self) -> HistoryInfo {
        self.on("history", json!({}))
    }

    /// Edit with `name`: it must be one undo step that undo takes back
    /// exactly. The reply, with the edit made (again, by redo).
    pub fn edit<T: serde::de::DeserializeOwned>(&mut self, name: &str, args: Value) -> T {
        let (before, was) = (self.text(), self.history());
        let reply: Value = self.on(name, args.clone());
        let edit = reply.get("edit").unwrap_or(&reply);
        assert_eq!(edit["changed"], true, "{name} {args}: {reply}");
        assert_eq!(edit["session"]["revision"], was.session.revision + 1);
        assert_eq!(edit["session"]["dirty"], true);
        let after = self.text();
        assert_ne!(after, before, "{name} {args}");
        assert_eq!(self.history().undo, was.undo + 1);
        let _: HistoryInfo = self.on("undo", json!({}));
        assert_eq!(self.text(), before, "{name} {args} undone");
        let _: HistoryInfo = self.on("redo", json!({}));
        assert_eq!(self.text(), after, "{name} {args} redone");
        serde_json::from_value(reply).unwrap()
    }

    /// Edit with `name`, which must find nothing to change: no undo step, the
    /// same revision, and no more to save than before.
    pub fn no_op(&mut self, name: &str, args: Value) -> Value {
        let (before, was) = (self.text(), self.history());
        let reply: Value = self.on(name, args.clone());
        let edit = reply.get("edit").unwrap_or(&reply);
        assert_eq!(edit["changed"], false, "{name} {args}: {reply}");
        assert_eq!(self.history(), was, "{name} {args}");
        assert_eq!(self.text(), before, "{name} {args}");
        reply
    }

    /// Edit with `name`, which must be refused with `code`, leaving the
    /// session as it was. The message.
    pub fn no_edit(&mut self, name: &str, args: Value, code: ErrorCode) -> String {
        let (before, was) = (self.text(), self.history());
        let error = self
            .call(name, self.with_session(args.clone()))
            .expect_err(&format!("{name} {args}"));
        assert_eq!(error.code, code, "{name} {args}: {error}");
        assert_eq!(self.history(), was, "{name} {args}");
        assert_eq!(self.text(), before, "{name} {args}");
        error.message
    }
}

/// The board's copper with no ids: tracks and vias to the micrometre, in
/// order.
pub fn copper(drawing: &Drawing) -> Vec<String> {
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
