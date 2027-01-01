//! A DXF brought in and its questions answered, on GPUI's test platform.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use gpui::{TestAppContext, VisualTestContext};

use super::super::edit_tests::{board_of, routed};
use super::*;

/// A rectangle from the corner of the sheet on `layer`.
fn rectangle(layer: &str, w: f64, h: f64) -> String {
    format!(
        "0\nLWPOLYLINE\n8\n{layer}\n70\n1\n10\n0\n20\n0\n10\n{w}\n20\n0\n10\n{w}\n20\n{h}\n10\n0\n20\n{h}\n"
    )
}

/// Bring `entities` in on a board, answering each question with the next of
/// `answers`. How big its edge was and is, and what was said.
fn bring(entities: &str, answers: &[&str], cx: &mut TestAppContext) -> ([Pt; 2], String) {
    let drawing = routed();
    let page = drawing.board_page_index().unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| SheetView::new(drawing, "dxf".into(), None, cx));
    let cx: &mut VisualTestContext = cx;
    let size = |view: &SheetView| {
        let r = board_of(&view.drawing).outline_bounds();
        Pt::new(r.w, r.h)
    };
    let was = view.update(cx, |view, _| {
        view.page_index = page;
        size(view)
    });
    let path = std::env::temp_dir().join(format!("ecad_{}.dxf", uuid::Uuid::new_v4()));
    std::fs::write(
        &path,
        format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"),
    )
    .unwrap();
    let (weak, file) = (view.downgrade(), path.clone());
    let done =
        cx.update(|window, cx| window.spawn(cx, async move |cx| bring_in(&weak, &file, cx).await));
    for answer in answers {
        cx.run_until_parked();
        assert!(cx.has_pending_prompt(), "nothing asked before {answer}");
        cx.simulate_prompt_answer(answer);
    }
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    cx.foreground_executor().block_test(done);
    std::fs::remove_file(&path).unwrap();
    let (now, said) = view.update(cx, |view, _| {
        let said = view
            .message_bar
            .message()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        let now = size(view);
        if now != was {
            assert_eq!(view.pcb.edge(), Some(EdgeId::Outline));
            assert!(view.in_pcb, "the board's cards are shown");
            view.undo();
            assert_eq!(size(view), was, "one undo brings the old edge back");
        }
        (now, said)
    });
    ([was, now], said)
}

#[gpui::test]
fn a_file_with_no_units_asks_which(cx: &mut TestAppContext) {
    let ([_, now], said) = bring(&rectangle("0", 3.0, 2.0), &["Inches (76.2 × 50.8 mm)"], cx);
    assert_eq!(now, Pt::new(76.2, 50.8));
    assert!(
        said.contains("is the board's edge, 76.2 × 50.8 mm"),
        "{said}"
    );
}

#[gpui::test]
fn several_layers_ask_which(cx: &mut TestAppContext) {
    let two = rectangle("Case", 90.0, 70.0) + &rectangle("PCB", 60.0, 40.0);
    let answers = ["PCB (60 × 40)", "Millimetres (60 × 40 mm)"];
    let ([_, now], said) = bring(&two, &answers, cx);
    assert_eq!(now, Pt::new(60.0, 40.0));
    assert!(said.contains("1 on other layers"), "{said}");
}

#[gpui::test]
fn cancelling_or_a_bad_file_changes_nothing(cx: &mut TestAppContext) {
    let two = rectangle("Case", 90.0, 70.0) + &rectangle("PCB", 60.0, 40.0);
    let ([was, now], _) = bring(&two, &["Cancel"], cx);
    assert_eq!(was, now);
    let ([was, now], said) = bring("0\nTEXT\n1\nHi\n", &[], cx);
    assert_eq!(was, now);
    assert!(said.contains("Could not import"), "{said}");
}
