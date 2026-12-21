//! Saving never loses what something else saved in the same file: the app
//! with the drawing open, or another session.

mod common;

use common::Board;
use ecad_api::reply::*;
use ecad_api::ErrorCode;
use ecad_core::document::{load_drawing, save_drawing_as};
use ecad_core::Drawing;
use serde_json::json;

/// What the app does: read the board's file, change it, save it.
fn save_outside(board: &Board, change: impl FnOnce(&mut Drawing)) {
    let path = board.root.join("board.ecad");
    let mut drawing = load_drawing(&path).unwrap();
    change(&mut drawing);
    save_drawing_as(&drawing, &path, false).unwrap();
}

fn move_r1(board: &mut Board) {
    let args = json!({"parts": [{"part": "R1", "by": [0.5, 0.0]}]});
    let moved: Edited = board.on("move_part", args);
    assert!(moved.changed);
}

#[test]
fn a_file_changed_outside_is_not_saved_over() {
    let mut board = Board::new("outside-edit", "crossed.kicad_pcb");
    // Its own saves aren't changes to it.
    move_r1(&mut board);
    let _: SessionInfo = board.on("save", json!({}));
    move_r1(&mut board);
    let _: SessionInfo = board.on("save", json!({}));

    save_outside(&board, |drawing| drawing.sheet_size.0 = 700.0);
    move_r1(&mut board);
    for (name, args) in [
        ("save", json!({})),
        ("save_as", json!({"path": "board.ecad"})),
    ] {
        let args = board.with_session(args);
        assert_eq!(board.refused(name, args), ErrorCode::Conflict, "{name}");
        assert_eq!(board.saved().sheet_size.0, 700.0);
    }
    // Still unsaved, and saved over only when asked.
    assert!(board.history().session.dirty);
    let saved: SessionInfo = board.on("save", json!({"overwrite": true}));
    assert!(!saved.dirty);
    assert_ne!(board.saved().sheet_size.0, 700.0);
    move_r1(&mut board);
    let _: SessionInfo = board.on("save", json!({}));
}

#[test]
fn the_view_saved_by_the_app_is_kept_and_no_conflict() {
    let mut board = Board::new("outside-view", "crossed.kicad_pcb");
    move_r1(&mut board);
    let _: SessionInfo = board.on("save", json!({}));
    let path = board.root.join("board.ecad");
    let opened: Opened = board.ok("open", json!({"path": "board.ecad"}));
    board.session = opened.session.id;

    let view = ecad_core::model::ViewState {
        page: 1,
        ..Default::default()
    };
    save_outside(&board, |drawing| drawing.view = Some(view.clone()));
    move_r1(&mut board);
    let _: SessionInfo = board.on("save", json!({}));
    assert_eq!(load_drawing(&path).unwrap().view, Some(view));
}

#[test]
fn two_sessions_on_one_file_do_not_save_over_each_other() {
    let mut board = Board::new("two-sessions", "crossed.kicad_pcb");
    let first = board.session.clone();
    let opened: Opened = board.ok("open", json!({"path": "board.ecad"}));
    board.session = opened.session.id;
    move_r1(&mut board);
    let _: SessionInfo = board.on("save", json!({}));
    board.session = first;
    move_r1(&mut board);
    let args = board.with_session(json!({}));
    assert_eq!(board.refused("save", args), ErrorCode::Conflict);
}

#[test]
fn save_as_replaces_another_file_only_when_asked() {
    let mut board = Board::new("save-as-over", "crossed.kicad_pcb");
    let other = board.root.join("notes.txt");
    std::fs::write(&other, "mine").unwrap();
    let args = board.with_session(json!({"path": "notes.txt"}));
    assert_eq!(board.refused("save_as", args), ErrorCode::Conflict);
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "mine");
    let args = json!({"path": "notes.txt", "overwrite": true});
    let _: SessionInfo = board.on("save_as", args);
    assert!(load_drawing(&other).is_ok());
}

#[test]
fn a_file_that_has_gone_is_written_again() {
    let mut board = Board::new("gone", "crossed.kicad_pcb");
    std::fs::remove_file(board.root.join("board.ecad")).unwrap();
    let _: SessionInfo = board.on("save", json!({}));
    board.saved();
}
