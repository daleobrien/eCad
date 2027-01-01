//! Copy and paste on GPUI's test platform, between two drawings.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use gpui::{Entity, TestAppContext};

use super::*;

/// A drawing with one resistor at `at`, all of it in view.
fn view(at: Pt, cx: &mut TestAppContext) -> Entity<SheetView> {
    let pin = Primitive::new(PrimitiveKind::Pin, vec![at, at]);
    let info = PartInfo {
        prefix: "R".into(),
        index: Some(1),
        ..PartInfo::default()
    };
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![Part::new(vec![pin], Some(info))];
    let view = cx.new(|cx| SheetView::new(drawing, "board".into(), None, cx));
    view.update(cx, |view, _| {
        (view.viewport.width, view.viewport.height) = (2000.0, 1500.0);
        view.viewport.sheet_h = view.drawing.sheet_size.1 as f32;
        (view.viewport.ox, view.viewport.oy) = (400.0, 200.0);
        view.viewport.zoom = 2.0;
    });
    view
}

fn copy_all(view: &Entity<SheetView>, cx: &mut TestAppContext) {
    view.update(cx, |view, cx| {
        view.schematic
            .select(view.drawing.pages[0].parts.iter().map(|p| p.id).collect());
        assert!(view.copy(cx));
    });
}

/// Each part's number and place.
fn parts(view: &Entity<SheetView>, cx: &mut TestAppContext) -> Vec<(i32, Pt)> {
    view.update(cx, |view, _| {
        let parts = view.drawing.pages[0].parts.iter();
        parts
            .map(|p| {
                (
                    p.info.as_ref().unwrap().index.unwrap(),
                    p.items[0].points[0],
                )
            })
            .collect()
    })
}

fn paste(view: &Entity<SheetView>, cx: &mut TestAppContext) {
    view.update(cx, |view, cx| view.paste(cx));
}

#[gpui::test]
fn parts_copied_in_one_drawing_paste_in_another(cx: &mut TestAppContext) {
    let at = Pt::new(20.0 * GRID_PITCH, 20.0 * GRID_PITCH);
    let (from, to) = (view(at, cx), view(at, cx));
    copy_all(&from, cx);
    paste(&to, cx);
    paste(&to, cx);
    let near = |n: f64| Pt::new(at.x + n * GRID_PITCH, at.y - n * GRID_PITCH);
    let found = parts(&to, cx);
    let numbers: Vec<i32> = found.iter().map(|(n, _)| *n).collect();
    assert_eq!(numbers, [1, 2, 3]);
    for (n, (_, p)) in found.iter().enumerate() {
        assert!(p.distance(near(n as f64)) < 1e-6);
    }
    to.update(cx, |view, _| {
        assert_eq!(view.schematic.selection().len(), 1);
        assert!(view.file.is_dirty() && view.message_bar.message().is_some());
        view.undo();
        view.undo();
    });
    assert_eq!(parts(&to, cx).len(), 1);
    assert_eq!(parts(&from, cx).len(), 1);
}

#[gpui::test]
fn in_its_own_drawing_a_copy_keeps_its_reference(cx: &mut TestAppContext) {
    let own = view(Pt::new(100.0, 100.0), cx);
    copy_all(&own, cx);
    paste(&own, cx);
    let numbers: Vec<i32> = parts(&own, cx).iter().map(|(n, _)| *n).collect();
    assert_eq!(numbers, [1, 1]);
}

#[gpui::test]
fn what_would_be_out_of_sight_comes_into_view(cx: &mut TestAppContext) {
    let from = view(Pt::new(5000.0, 5000.0), cx);
    let to = view(Pt::new(100.0, 100.0), cx);
    copy_all(&from, cx);
    paste(&to, cx);
    let (_, at) = parts(&to, cx)[1];
    to.update(cx, |view, _| {
        let ecad_core::Size(w, h) = view.drawing.sheet_size;
        assert!(Rect::new(0.0, 0.0, w, h).contains(at), "{at:?}");
    });
}

#[gpui::test]
fn the_clipboard_is_left_alone_unless_parts_are_copied(cx: &mut TestAppContext) {
    let own = view(Pt::new(100.0, 100.0), cx);
    cx.write_to_clipboard(ClipboardItem::new_string("1\tVCC".into()));
    // Not parts: nothing to paste, and no step to undo.
    paste(&own, cx);
    own.update(cx, |view, cx| {
        assert!(view.history.undo.is_empty());
        view.schematic.deselect();
        assert!(!view.copy(cx));
    });
    let text = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(text.as_deref(), Some("1\tVCC"));
}

#[gpui::test]
fn parts_are_not_pasted_into_a_text_box(cx: &mut TestAppContext) {
    let own = view(Pt::new(100.0, 100.0), cx);
    copy_all(&own, cx);
    let mut edit = TextEdit::new("10k");
    cx.update(|cx| assert!(clipboard_key("v", true, &mut edit, cx)));
    assert_eq!(edit.text(), "10k");
}

/// The keys themselves, in two of the app's windows, on two real drawings.
#[gpui::test]
fn the_keys_copy_from_one_window_to_another(cx: &mut TestAppContext) {
    let open = |bytes: &[u8], name: &str, cx: &mut TestAppContext| {
        let drawing = ecad_core::document::read_drawing(bytes).unwrap();
        let name = name.to_string();
        cx.update(|cx| crate::windows::open_window(cx, drawing, name.clone(), None))
            .detach();
        cx.run_until_parked();
        let mut windows = cx.windows().into_iter();
        let window = windows.find_map(|window| {
            let window = window.downcast::<SheetView>()?;
            let named = cx.update(|cx| window.read(cx).unwrap().display_name == name);
            named.then_some(window)
        });
        window.unwrap()
    };
    let sample = |name: &str| ecad_core::disk::read(format!("../../Samples/{name}.ecad")).unwrap();
    let weather = open(&sample("xiao-weather/xiao-weather"), "weather", cx);
    let pad = open(&sample("macro-pad/macro-pad"), "pad", cx);
    let command = if cx.update(|cx| cx.platform_info().is_mac()) {
        "cmd"
    } else {
        "ctrl"
    };
    let press = |window: WindowHandle<SheetView>, key: &str, cx: &mut TestAppContext| {
        window
            .update(cx, |view, window, cx| {
                window.activate_window();
                window.focus(&view.focus, cx);
            })
            .unwrap();
        cx.simulate_keystrokes(window.into(), &format!("{command}-{key}"));
        cx.run_until_parked();
    };
    let look = |window: WindowHandle<SheetView>, cx: &mut TestAppContext| {
        window
            .update(cx, |view, _, _| (*view.drawing).clone())
            .unwrap()
    };

    let (from, before) = (look(weather, cx), look(pad, cx));
    press(weather, "a", cx);
    press(weather, "c", cx);
    press(pad, "v", cx);
    let after = look(pad, cx);
    let copied = from.pages[0].parts.len();
    assert_eq!(
        after.pages[0].parts.len(),
        before.pages[0].parts.len() + copied
    );
    for name in from.footprints.keys() {
        assert!(after.footprints.contains_key(name), "{name}");
    }
    // Wired as it was: every net of two pins or more is still there, and no
    // two components have one reference.
    let joined = |drawing: &Drawing| {
        let netlist = Netlist::new(drawing);
        netlist.nets.iter().filter(|net| net.pins.len() > 1).count()
    };
    assert!(joined(&after) >= joined(&before));
    let mut seen = HashSet::new();
    for part in after.board_components() {
        let info = part.info.as_ref().unwrap();
        assert!(seen.insert((info.prefix.clone(), info.index)), "{info:?}");
    }

    // ⌘Z is the menu's, which a test doesn't have.
    pad.update(cx, |view, _, _| view.undo()).unwrap();
    assert!(look(pad, cx).pages[0].parts == before.pages[0].parts);
    assert!(look(weather, cx).pages == from.pages);
}
