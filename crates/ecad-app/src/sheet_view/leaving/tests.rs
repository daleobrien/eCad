//! Leaving a drawing on GPUI's test platform: what's saved, what's asked,
//! and what each answer does.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use ecad_core::document::{load_drawing, save_drawing};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::*;

/// A folder of a test's own.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ecad_leaving_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A drawing with a file at `path`, or with none.
fn open(path: Option<&Path>, cx: &mut VisualTestContext) -> Entity<SheetView> {
    let drawing = Drawing::new_drawing();
    if let Some(path) = path {
        save_drawing(&drawing, path).unwrap();
    }
    let path = path.map(Path::to_path_buf);
    cx.new(|cx| SheetView::new(drawing, "board".into(), path, cx))
}

fn change(view: &mut SheetView, to: f64) {
    view.push_undo();
    Arc::make_mut(&mut view.drawing).sheet_size.0 = to;
}

fn width(path: &Path) -> f64 {
    load_drawing(path).unwrap().sheet_size.0
}

fn start_new(view: &Entity<SheetView>, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| {
        view.once_saved(window, cx, |view, cx| view.new_drawing(cx));
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_drawing_with_a_file_is_saved_without_asking(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let path = folder("saved").join("board.ecad");
    let view = open(Some(&path), cx);
    view.update(cx, |view, _| change(view, 555.0));
    start_new(&view, cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(width(&path), 555.0);
    view.update(cx, |view, _| {
        assert!(view.file.path().is_none() && !view.file.is_dirty())
    });
}

#[gpui::test]
fn an_edit_made_while_a_file_is_picked_is_saved(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let dir = folder("picking");
    let (path, other) = (dir.join("a.ecad"), dir.join("b.ecad"));
    save_drawing(&Drawing::new_drawing(), &other).unwrap();
    let view = open(Some(&path), cx);
    view.update(cx, |view, cx| {
        change(view, 555.0);
        view.load_path(&other, cx);
    });
    assert_eq!(width(&path), 555.0);
}

#[gpui::test]
fn a_new_drawing_is_asked_about(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let view = open(None, cx);
    view.update(cx, |view, _| change(view, 555.0));
    let kept =
        |cx: &mut VisualTestContext| view.update(cx, |view, _| view.drawing.sheet_size.0 == 555.0);

    start_new(&view, cx);
    assert!(cx.has_pending_prompt() && kept(cx));
    // Asked again meanwhile, there's still the one question.
    start_new(&view, cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt() && kept(cx));

    // Save…, then no place for it: it stays.
    start_new(&view, cx);
    cx.simulate_prompt_answer("Save…");
    cx.run_until_parked();
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert!(kept(cx));

    let path = folder("asked").join("mine.ecad");
    start_new(&view, cx);
    cx.simulate_prompt_answer("Save…");
    cx.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert!(!kept(cx));
    assert_eq!(width(&path), 555.0);

    view.update(cx, |view, _| change(view, 555.0));
    start_new(&view, cx);
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert!(!kept(cx));
}

#[gpui::test]
fn a_file_changed_outside_is_asked_about(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let path = folder("outside").join("board.ecad");
    let view = open(Some(&path), cx);
    let mut theirs = Drawing::new_drawing();
    theirs.sheet_size.0 = 700.0;
    save_drawing(&theirs, &path).unwrap();
    view.update(cx, |view, _| change(view, 555.0));
    start_new(&view, cx);
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert_eq!(width(&path), 700.0);
}

#[gpui::test]
fn a_window_closes_only_when_its_drawing_can_go(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let view = open(None, cx);
    view.update_in(cx, |view, window, cx| {
        assert!(view.may_close(window, cx));
        change(view, 555.0);
        assert!(!view.may_close(window, cx));
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    view.update_in(cx, |view, window, cx| {
        assert!(!view.may_close(window, cx));
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Don't Save");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
}
