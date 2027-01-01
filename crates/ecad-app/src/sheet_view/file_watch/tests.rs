//! Two on one file, on GPUI's test platform: a window, and something else
//! that saves the same drawing.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use ecad_core::document::{load_drawing, save_drawing_as};
use gpui::{Entity, TestAppContext};

use super::*;

/// A window on a file of its own.
fn open(name: &str, cx: &mut TestAppContext) -> (PathBuf, Entity<SheetView>) {
    let dir = std::env::temp_dir().join(format!("ecad_watch_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("board.ecad");
    save_drawing_as(&Drawing::new_drawing(), &path, false).unwrap();
    let drawing = load_drawing(&path).unwrap();
    let opened = path.clone();
    let view = cx.new(|cx| SheetView::new(drawing, "board".into(), Some(opened), cx));
    (path, view)
}

/// The sheet's width in the file at `path`, which tells the drawings here
/// apart.
fn width(path: &Path) -> f64 {
    load_drawing(path).unwrap().sheet_size.0
}

/// Something else opens the file, makes the sheet `to` wide, and saves it.
fn change_outside(path: &Path, to: f64) {
    let mut drawing = load_drawing(path).unwrap();
    drawing.sheet_size.0 = to;
    save_drawing_as(&drawing, path, false).unwrap();
}

/// The same, in the window.
fn change_here(view: &mut SheetView, to: f64) {
    view.push_undo();
    Arc::make_mut(&mut view.drawing).sheet_size.0 = to;
}

#[gpui::test]
fn autosave_never_writes_over_changes_made_outside(cx: &mut TestAppContext) {
    let (path, view) = open("autosave", cx);
    view.update(cx, |view, cx| {
        // Its own saves aren't changes to it.
        change_here(view, 500.0);
        view.autosave();
        assert_eq!((view.file.is_dirty(), width(&path)), (false, 500.0));
        change_here(view, 501.0);
        view.autosave();
        assert_eq!((view.file.is_dirty(), width(&path)), (false, 501.0));
        assert!(view.file_changed_bar(cx).is_none());

        change_outside(&path, 700.0);
        change_here(view, 502.0);
        view.autosave();
        assert_eq!((view.file.is_dirty(), width(&path)), (true, 700.0));
        assert!(view.file_changed_bar(cx).is_some());
        // Nor does a save asked for, until it's said which to keep.
        assert!(!view.write_to(&path));
        assert_eq!(width(&path), 700.0);
    });
}

#[gpui::test]
fn reload_shows_the_file_and_undo_goes_back(cx: &mut TestAppContext) {
    let (path, view) = open("reload", cx);
    change_outside(&path, 700.0);
    view.update(cx, |view, cx| {
        change_here(view, 500.0);
        view.autosave();
        view.reload_file(cx);
        assert_eq!(view.drawing.sheet_size.0, 700.0);
        assert!(!view.file.is_dirty() && !view.file.changed_outside());

        view.undo();
        assert_eq!(view.drawing.sheet_size.0, 500.0);
        // Gone back to on purpose, so it's saved.
        view.autosave();
        assert_eq!((view.file.is_dirty(), width(&path)), (false, 500.0));
    });
}

#[gpui::test]
fn keep_mine_writes_over_the_file(cx: &mut TestAppContext) {
    let (path, view) = open("keep", cx);
    change_outside(&path, 700.0);
    view.update(cx, |view, cx| {
        change_here(view, 500.0);
        view.autosave();
        view.keep_mine(cx);
        assert_eq!(
            (view.file.is_dirty(), view.file.changed_outside()),
            (false, false)
        );
        assert_eq!(width(&path), 500.0);
        change_here(view, 501.0);
        view.autosave();
        assert_eq!(width(&path), 501.0);
    });
}

#[gpui::test]
fn a_file_that_will_not_open_leaves_yours_as_it_is(cx: &mut TestAppContext) {
    let (path, view) = open("broken", cx);
    std::fs::write(&path, b"not a drawing").unwrap();
    view.update(cx, |view, cx| {
        change_here(view, 500.0);
        view.autosave();
        view.reload_file(cx);
        assert_eq!(view.drawing.sheet_size.0, 500.0);
        assert!(view.file.is_dirty() && view.file.changed_outside());
    });
}

#[gpui::test]
fn the_window_notices_with_nothing_to_save(cx: &mut TestAppContext) {
    let (path, view) = open("notice", cx);
    let look = |cx: &mut TestAppContext| {
        cx.executor().advance_clock(LOOK_EVERY);
        cx.run_until_parked();
        view.update(cx, |view, _| view.file.changed_outside())
    };
    view.update(cx, |view, cx| view.watch_file(cx));
    cx.run_until_parked();
    assert!(!look(cx));
    let before = std::fs::read(&path).unwrap();
    change_outside(&path, 700.0);
    assert!(look(cx));
    // Put back as it was: there's nothing to ask any more.
    std::fs::write(&path, before).unwrap();
    assert!(!look(cx));
}

#[gpui::test]
fn a_look_from_before_a_save_is_not_a_change(cx: &mut TestAppContext) {
    let (path, view) = open("late", cx);
    view.update(cx, |view, cx| {
        let (_, known) = view.file.to_watch().unwrap();
        change_here(view, 500.0);
        view.autosave();
        view.file_looked_at(&path, known, true, cx);
        assert!(!view.file.changed_outside());
    });
}

#[gpui::test]
fn a_file_in_the_text_form_is_saved_as_text_again(cx: &mut TestAppContext) {
    for text in [true, false] {
        let (path, _) = open("text", cx);
        let drawing = Drawing::new_drawing();
        save_drawing_as(&drawing, &path, text).unwrap();
        // As a window opens at launch, or from Finder.
        let opened = path.clone();
        let view = cx.new(|cx| SheetView::new(drawing, "board".into(), Some(opened), cx));
        view.update(cx, |view, _| {
            change_here(view, 500.0);
            view.autosave();
        });
        assert_eq!(width(&path), 500.0);
        assert_eq!(ecad_core::document::is_text_file(&path), text);
    }
}

#[gpui::test]
fn an_autosave_got_ready_aside_never_loses_a_later_change(cx: &mut TestAppContext) {
    let (path, view) = open("aside", cx);
    let aside = |cx: &mut TestAppContext, to: f64| {
        view.update(cx, |view, cx| {
            change_here(view, to);
            view.autosave_aside(cx);
        })
    };
    aside(cx, 500.0);
    cx.run_until_parked();
    assert_eq!(width(&path), 500.0);
    view.update(cx, |view, _| {
        assert!(!view.file.is_dirty() && !view.file.autosave_going())
    });

    // Changed while it was got ready: there's more to save.
    aside(cx, 501.0);
    view.update(cx, |view, _| change_here(view, 502.0));
    cx.run_until_parked();
    assert_eq!(width(&path), 501.0);
    view.update(cx, |view, _| {
        assert!(view.file.is_dirty() && !view.file.autosave_going())
    });

    // Saved outright meanwhile, which is what's kept.
    aside(cx, 503.0);
    view.update(cx, |view, _| {
        change_here(view, 504.0);
        assert!(view.write_to(&path));
    });
    cx.run_until_parked();
    assert_eq!(width(&path), 504.0);
    view.update(cx, |view, _| {
        assert!(!view.file.is_dirty() && !view.file.autosave_going())
    });

    // Another drawing shown meanwhile: this one was saved as it was left.
    aside(cx, 505.0);
    view.update(cx, |view, cx| view.new_drawing(cx));
    cx.run_until_parked();
    assert_eq!(width(&path), 505.0);

    // And nor does it write over what something else saved.
    let (path, view) = open("aside_outside", cx);
    view.update(cx, |view, cx| {
        change_here(view, 500.0);
        view.autosave_aside(cx);
    });
    change_outside(&path, 700.0);
    cx.run_until_parked();
    assert_eq!(width(&path), 700.0);
    view.update(cx, |view, _| {
        assert!(view.file.is_dirty() && view.file.changed_outside())
    });
}
