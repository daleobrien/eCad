//! Opening files in windows on GPUI's test platform: which window each goes
//! to, and where a new one is put.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use ecad_core::document::save_drawing;
use gpui::TestAppContext;

use super::*;

/// Drawings with these names in a folder of a test's own.
fn drawings(test: &str, names: &[&str]) -> Vec<PathBuf> {
    let dir = std::env::temp_dir().join(format!("ecad_windows_{}_{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &&str| {
        let path = dir.join(name);
        save_drawing(&Drawing::new_drawing(), &path).unwrap();
        path
    };
    names.iter().map(save).collect()
}

fn open(path: &Path, from: Option<WindowHandle<SheetView>>, cx: &mut TestAppContext) {
    cx.update(|cx| open_path(path, from, cx)).detach();
    cx.run_until_parked();
}

fn untitled(cx: &mut TestAppContext) -> WindowHandle<SheetView> {
    cx.update(|cx| open_window(cx, Drawing::new_drawing(), "Untitled".into(), None))
        .detach();
    cx.run_until_parked();
    cx.update(|cx| sheets(cx).last()).unwrap()
}

fn showing(path: &Path, cx: &mut TestAppContext) -> Vec<WindowHandle<SheetView>> {
    cx.update(|cx| {
        sheets(cx)
            .filter(|window| window.read(cx).unwrap().shows_file(path))
            .collect()
    })
}

#[gpui::test]
fn a_file_takes_an_empty_window_and_the_next_gets_its_own(cx: &mut TestAppContext) {
    let paths = drawings("own", &["a.ecad", "b.ecad"]);
    let first = untitled(cx);
    open(&paths[0], Some(first), cx);
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(showing(&paths[0], cx), [first]);

    open(&paths[1], Some(first), cx);
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(showing(&paths[0], cx), [first]);
    assert_eq!(showing(&paths[1], cx).len(), 1);
}

#[gpui::test]
fn a_file_open_already_brings_its_window_forward(cx: &mut TestAppContext) {
    let paths = drawings("again", &["a.ecad", "b.ecad"]);
    let first = untitled(cx);
    open(&paths[0], Some(first), cx);
    open(&paths[1], Some(first), cx);
    let second = showing(&paths[1], cx)[0];

    // By another name for the same file, too.
    let folder = paths[0].parent().unwrap();
    let round = folder.join("..").join(folder.file_name().unwrap());
    open(&round.join("a.ecad"), Some(second), cx);
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(cx.update(|cx| front(cx)), Some(first));

    // Not into an empty window either.
    let empty = untitled(cx);
    open(&paths[1], Some(empty), cx);
    assert_eq!(showing(&paths[1], cx), [second]);
    assert_eq!(cx.update(|cx| front(cx)), Some(second));
}

#[gpui::test]
fn a_drawing_begun_is_left_alone(cx: &mut TestAppContext) {
    let paths = drawings("begun", &["a.ecad"]);
    let begun = untitled(cx);
    begun.update(cx, |view, _, _| view.push_undo()).unwrap();
    open(&paths[0], Some(begun), cx);
    assert_eq!(cx.windows().len(), 2);
    assert_ne!(showing(&paths[0], cx), [begun]);
}

#[gpui::test]
fn a_file_that_cannot_be_read_opens_no_window(cx: &mut TestAppContext) {
    let paths = drawings("gone", &["a.ecad"]);
    open(&paths[0], None, cx);
    let from = cx.update(|cx| front(cx));
    open(&paths[0].with_file_name("gone.ecad"), from, cx);
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn new_windows_do_not_cover_each_other(cx: &mut TestAppContext) {
    for _ in 0..3 {
        untitled(cx);
    }
    let places: Vec<_> = cx
        .windows()
        .into_iter()
        .map(|window| {
            window
                .update(cx, |_, window, _| window.bounds().origin)
                .unwrap()
        })
        .collect();
    assert_eq!(places.len(), 3);
    assert!(places[0] != places[1] && places[1] != places[2] && places[0] != places[2]);
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

#[test]
fn a_new_window_is_set_off_within_the_screen() {
    let screen = at(0.0, 30.0, 1500.0, 900.0);
    let ahead = at(100.0, 100.0, 1000.0, 700.0);
    let moved = set_off(ahead, &[ahead.origin], screen);
    assert_eq!(moved, at(125.0, 125.0, 1000.0, 700.0));
    // Past one already there.
    let moved = set_off(ahead, &[ahead.origin, moved.origin], screen);
    assert_eq!(moved, at(150.0, 150.0, 1000.0, 700.0));

    // From the top left again at the edge.
    let low = at(490.0, 220.0, 1000.0, 700.0);
    let moved = set_off(low, &[low.origin], screen);
    assert_eq!(moved, at(0.0, 30.0, 1000.0, 700.0));

    // One that fills the screen has nowhere to go but smaller.
    let moved = set_off(screen, &[screen.origin], screen);
    assert_eq!(moved, at(25.0, 55.0, 1475.0, 875.0));
}
