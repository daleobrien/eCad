//! What the window's edits do to the drawing, on GPUI's test platform:
//! moving, turning, flipping and deleting on the board, a part's fields,
//! drawing a track and the rules' numbers. Each is called as its key, field
//! or button calls it, and checked against the drawing it should give, the
//! undo steps it takes, and undo putting everything back.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;

use ecad_core::connections::{Connections, End};
use ecad_core::draft::{BoardDraft, DraftItem, PadKind};
use ecad_core::keepout::Keepout;
use ecad_core::laid::reflow_routes;
use ecad_core::net_props::BaseClass;
use ecad_core::{suggest, Board, BoardCopper, BoardPlacement, Track, Via};
use gpui::{Entity, TestAppContext};

use super::click_through::BoardPick;
use super::net_edit::ClassPick;
use super::*;

pub(super) const R1: usize = 0;
pub(super) const R2: usize = 1;

/// Pads of R1 and R2 on the crossed board: GND's, and /A's at R2.
pub(super) const G1: Pt = Pt::new(5.0, 5.8);
pub(super) const G2: Pt = Pt::new(15.0, 4.2);
pub(super) const A2: Pt = Pt::new(15.0, 5.8);

/// Two parts, two connections that cross, neither routed.
pub(super) fn crossed() -> Drawing {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ecad-core/tests/fixtures/kicad/crossed.kicad_pcb");
    let imported = ecad_core::kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    drawing
}

/// [`crossed`] with both connections laid by the new router.
pub(super) fn routed() -> Drawing {
    let mut drawing = crossed();
    let footprints: HashMap<String, Footprint> = drawing.footprints.clone().into_iter().collect();
    let open = Connections::new(&BoardCopper::new(&drawing, &footprints));
    let wanted: Vec<(End, End)> = open
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let found = suggest::suggest(&drawing, &footprints, &wanted);
    assert_eq!(suggest::lay(&mut drawing, &found), 2);
    drawing
}

/// A window on `drawing`, showing its board.
fn view(drawing: Drawing, cx: &mut TestAppContext) -> Entity<SheetView> {
    let page = drawing.board_page_index().unwrap();
    let view = cx.new(|cx| SheetView::new(drawing, "crossed".into(), None, cx));
    view.update(cx, |view, _| {
        view.page_index = page;
        view.routing.test_push_aside(false);
        view.viewport.zoom = 10.0;
        view.ensure_board_footprints();
    });
    view
}

fn drawing_of(view: &Entity<SheetView>, cx: &mut TestAppContext) -> Drawing {
    view.update(cx, |view, _| (*view.drawing).clone())
}

fn steps(view: &Entity<SheetView>, cx: &mut TestAppContext) -> usize {
    view.update(cx, |view, _| view.history.undo.len())
}

pub(super) fn board_of(drawing: &Drawing) -> &Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_ref().unwrap()
}

pub(super) fn board_in(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// The board's copper as drawn: laid again, tracks and vias get new ids.
fn copper(drawing: &Drawing) -> Vec<String> {
    let board = board_of(drawing);
    let at = |p: &Pt| format!("{:.6},{:.6}", p.x, p.y);
    let mut out: Vec<String> = board
        .tracks
        .iter()
        .map(|t| {
            let points: Vec<String> = t.points.iter().map(at).collect();
            format!("{:?} {:.6} {}", t.layer, t.width, points.join(" "))
        })
        .chain(board.vias.iter().map(|v| format!("via {}", at(&v.at))))
        .collect();
    out.sort();
    out
}

/// `before` with `change` made to its board, and the routes that carries
/// laid again, by core alone.
fn expected(
    view: &Entity<SheetView>,
    cx: &mut TestAppContext,
    before: &Drawing,
    moved: &HashSet<Uuid>,
    change: impl FnOnce(&mut Board),
) -> Drawing {
    let footprints = view.update(cx, |view, _| view.derived().footprints.clone());
    let mut drawing = before.clone();
    change(board_in(&mut drawing));
    let reflowed = reflow_routes(&drawing, &footprints, moved);
    board_in(&mut drawing).apply_reflows(&reflowed);
    drawing
}

/// The edit just made left the board as `expected` once its routes settled,
/// took one undo step, and undoing puts `before` back.
fn check(
    view: &Entity<SheetView>,
    cx: &mut TestAppContext,
    before: &Drawing,
    expected: &Drawing,
    routes_follow: bool,
) {
    cx.run_until_parked();
    let after = drawing_of(view, cx);
    assert_eq!(board_of(&after).placements, board_of(expected).placements);
    assert_eq!(board_of(&after).drafts, board_of(expected).drafts);
    assert_eq!(copper(&after), copper(expected));
    assert_eq!(copper(&after) != copper(before), routes_follow);
    assert_eq!(steps(view, cx), 1);
    view.update(cx, |view, _| view.undo());
    assert_eq!(&drawing_of(view, cx), before);
}

/// Pick placements `picked` (and `more`) of the board shown.
fn pick(
    view: &Entity<SheetView>,
    cx: &mut TestAppContext,
    picked: &[usize],
    more: &[Uuid],
) -> HashSet<Uuid> {
    view.update(cx, |view, _| {
        let board = view.board_ref().unwrap();
        let ids = picked.iter().map(|&i| board.placements[i].id);
        view.pcb.select(ids.chain(more.iter().copied()).collect());
        view.pcb.selection().clone()
    })
}

/// [`routed`] with R1 locked and a loose pad, and the pad's id.
fn locked_and_draft() -> (Drawing, Uuid) {
    let mut drawing = routed();
    let draft = BoardDraft {
        id: Uuid::new_v4(),
        item: DraftItem::Pad(PadKind::Smd.pad(Pt::new(3.0, 8.0), 1)),
    };
    let id = draft.id;
    let board = board_in(&mut drawing);
    board.placements[R1].locked = true;
    board.drafts.push(draft);
    (drawing, id)
}

#[gpui::test]
fn a_nudge_moves_what_is_free_and_its_routes_follow(cx: &mut TestAppContext) {
    let (before, draft) = locked_and_draft();
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R1, R2], &[draft]);
    let d = Pt::new(0.5, -0.5);
    view.update(cx, |view, cx| view.nudge_board_selection(d, cx));
    let expected = expected(&view, cx, &before, &ids, |board| {
        board.placements[R2].offset += d;
        board.drafts[0].move_by(d);
    });
    check(&view, cx, &before, &expected, true);
}

#[gpui::test]
fn a_nudge_of_only_locked_parts_still_takes_a_step(cx: &mut TestAppContext) {
    let (before, _) = locked_and_draft();
    let view = view(before.clone(), cx);
    pick(&view, cx, &[R1], &[]);
    view.update(cx, |view, cx| {
        view.nudge_board_selection(Pt::new(1.0, 0.0), cx)
    });
    cx.run_until_parked();
    assert_eq!(steps(&view, cx), 1);
    assert_eq!(
        board_of(&drawing_of(&view, cx)).placements,
        board_of(&before).placements
    );
}

#[gpui::test]
fn a_view_comes_back_on_its_layer_with_the_others_in_grey(cx: &mut TestAppContext) {
    use ecad_core::{BoardLayer, CopperLayer, FootprintLayer, LayerMode};
    let (drawing, _) = locked_and_draft();
    let view = view(drawing, cx);
    view.update(cx, |view, _cx| {
        view.pcb.show_others(LayerMode::Grey);
        for layer in [
            BoardLayer::Copper(CopperLayer::Bottom),
            BoardLayer::Back(FootprintLayer::Silk),
        ] {
            view.set_active_layer(layer);
            let saved = view.capture_view();
            view.pcb.show_others(LayerMode::Show);
            view.set_active_layer(BoardLayer::Front(FootprintLayer::Fab));
            view.set_active_layer(BoardLayer::Copper(CopperLayer::Top));
            view.apply_view_state(&saved);
            assert_eq!(view.active_layer(), layer);
            assert_eq!(view.pcb.layers().mode, LayerMode::Grey);
        }
    });
}

#[gpui::test]
fn a_drawing_opens_fitted_to_the_window(cx: &mut TestAppContext) {
    let (mut drawing, _) = locked_and_draft();
    let page = drawing.board_page_index().unwrap();
    let zoomed = ecad_core::model::PageView {
        centre: [40.0, 50.0],
        zoom: 9.0,
    };
    let saved = ViewState {
        page,
        pages: vec![zoomed; drawing.pages.len()],
        show_inspector: true,
        ..Default::default()
    };
    drawing.view = Some(saved.clone());

    // In a new window.
    let view = cx.new(|cx| SheetView::new(drawing, "crossed".into(), None, cx));
    view.update(cx, |view, _| {
        let fitted = |view: &SheetView| {
            assert!(view.viewport.fits && view.viewport.restore_centre.is_none());
            assert!(view.capture_view().pages.iter().all(|p| p.zoom == 0.0));
            // The rest is as it was left.
            assert!(view.page_index == page && view.panels.properties_shown());
        };
        fitted(view);
        // Going back to a view, as after a library edit, keeps its zoom.
        view.apply_view_state(&saved);
        assert!(!view.viewport.fits && view.viewport.zoom == 9.0);
        // In the same window.
        view.open_view_state(&saved);
        fitted(view);
    });
}

#[gpui::test]
fn fitting_shows_whats_drawn_not_the_title_block(cx: &mut TestAppContext) {
    let view = view(crossed(), cx);
    view.update(cx, |view, _| {
        view.viewport.sheet_h = view.drawing.sheet_size.1 as f32;
        let drawn = view.content_area();
        let sheet = view.drawing.sheet_size;
        assert!(drawn.w < sheet.0 && drawn.h < sheet.1, "{drawn:?}");
        let frame = view.board_ref().unwrap().frame();
        assert!(drawn.union(frame) == drawn);
        view.fit_content();
        let centre = view.centre_model();
        assert!((centre[0] - drawn.center().x).abs() < 0.01);
        assert!((centre[1] - drawn.center().y).abs() < 0.01);

        // What's drawn changing doesn't move the view, until Fit is pressed.
        let page = view.page_index;
        let drawing = Arc::make_mut(&mut view.drawing);
        drawing.pages[page].board = None;
        drawing.pages[page].parts.clear();
        view.fit_content();
        assert_eq!(view.centre_model(), centre);
        view.zoom_to_fit();
        view.fit_content();
        // An empty sheet shows whole.
        assert_eq!(view.content_area(), Rect::new(0.0, 0.0, sheet.0, sheet.1));
        assert!((view.centre_model()[0] - sheet.0 / 2.0).abs() < 0.01);
    });
}

/// The board point `bp` on the sheet.
pub(super) fn on_sheet(view: &SheetView, bp: Pt) -> Pt {
    let board = view.board_ref().unwrap();
    Pt::new(
        board.origin.x + bp.x * board.scale,
        board.origin.y + bp.y * board.scale,
    )
}

fn drag_to(view: &Entity<SheetView>, cx: &mut TestAppContext, bp: Pt) {
    view.update(cx, |view, cx| {
        let position = view.view().sp(on_sheet(view, bp));
        let moved = MouseMoveEvent {
            position,
            ..Default::default()
        };
        view.board_mouse_move(&moved, cx);
    });
}

#[gpui::test]
fn a_drag_takes_its_step_at_the_first_real_move(cx: &mut TestAppContext) {
    let (before, draft) = locked_and_draft();
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R1, R2], &[draft]);
    view.update(cx, |view, cx| {
        let sheet = on_sheet(view, G2);
        view.board_mouse_down(sheet, &MouseDownEvent::default(), cx);
        assert!(matches!(view.pcb.drag(), BoardDrag::Move { .. }));
        assert_eq!(*view.pcb.selection(), ids);
    });
    // Less than the grid: nothing moves yet.
    drag_to(&view, cx, G2 + Pt::new(0.1, 0.1));
    assert_eq!(steps(&view, cx), 0);
    drag_to(&view, cx, G2 + Pt::new(1.0, 0.0));
    drag_to(&view, cx, G2 + Pt::new(1.0, -1.0));
    assert_eq!(steps(&view, cx), 1);
    // Its routes wait for the drag to end.
    assert_eq!(copper(&drawing_of(&view, cx)), copper(&before));
    view.update(cx, |view, cx| view.board_mouse_up(cx));
    let expected = expected(&view, cx, &before, &ids, |board| {
        board.placements[R2].offset += Pt::new(1.0, -1.0);
        board.drafts[0].move_by(Pt::new(1.0, -1.0));
    });
    check(&view, cx, &before, &expected, true);
}

#[gpui::test]
fn turning_leaves_locked_parts_and_takes_drafts_round(cx: &mut TestAppContext) {
    let (before, draft) = locked_and_draft();
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R1, R2], &[draft]);
    view.update(cx, |view, cx| view.rotate_board_selection(cx));
    let expected = expected(&view, cx, &before, &ids, |board| {
        let r2 = &mut board.placements[R2];
        r2.rotation = (r2.rotation + FRAC_PI_2).rem_euclid(TAU);
        board.rotate_drafts(&ids);
    });
    assert_ne!(board_of(&expected).drafts, board_of(&before).drafts);
    check(&view, cx, &before, &expected, true);
}

/// Drag R2's turning handle `degrees` round, and let go.
fn turn_by_handle(view: &Entity<SheetView>, cx: &mut TestAppContext, degrees: f64) {
    let (about, handle) = view.update(cx, |view, cx| {
        let handle = view.turn_handle().unwrap().at;
        let sheet = on_sheet(view, handle);
        assert!(view.on_turn_handle(sheet));
        view.board_mouse_down(sheet, &MouseDownEvent::default(), cx);
        (view.board_ref().unwrap().placements[R2].offset, handle)
    });
    let to = handle.rotated(degrees.to_radians(), about);
    drag_to(view, cx, handle.rotated(degrees.to_radians() / 2.0, about));
    drag_to(view, cx, to);
    view.update(cx, |view, cx| view.board_mouse_up(cx));
}

#[gpui::test]
fn the_handle_turns_a_part_between_quarters_and_its_routes_follow(cx: &mut TestAppContext) {
    let (before, _) = locked_and_draft();
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R2], &[]);
    let from = board_of(&before).placements[R2].rotation;
    turn_by_handle(&view, cx, 43.0);
    let to = (from.to_degrees() + 45.0).rem_euclid(360.0).to_radians();
    let expected = expected(&view, cx, &before, &ids, |board| {
        board.placements[R2].rotation = to;
    });
    check(&view, cx, &before, &expected, true);
}

#[gpui::test]
fn a_click_on_the_handle_changes_nothing(cx: &mut TestAppContext) {
    let (mut before, _) = locked_and_draft();
    // Between two stops, where a turn would go to one.
    board_in(&mut before).placements[R2].rotation = 0.4;
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R2], &[]);
    turn_by_handle(&view, cx, 0.0);
    assert_eq!(steps(&view, cx), 0);
    assert_eq!(drawing_of(&view, cx), before);
    view.update(cx, |view, _| assert_eq!(*view.pcb.selection(), ids));
}

#[gpui::test]
fn only_a_free_part_on_its_own_has_a_handle(cx: &mut TestAppContext) {
    let (before, draft) = locked_and_draft();
    let view = view(before, cx);
    for (picked, more) in [(&[R1][..], &[][..]), (&[R1, R2], &[]), (&[], &[draft])] {
        pick(&view, cx, picked, more);
        view.update(cx, |view, _| assert!(view.turn_handle().is_none()));
    }
}

fn turn_over(placement: &mut BoardPlacement) {
    placement.side = match placement.side {
        Some(CopperLayer::Bottom) => None,
        _ => Some(CopperLayer::Bottom),
    };
}

/// As today: a flipped part's routes stay on the layer they were laid on.
#[gpui::test]
fn hiding_labels_on_the_board_is_one_undo_for_all(cx: &mut TestAppContext) {
    use super::board_multi::BoardLabel;
    let before = routed();
    let view = view(before.clone(), cx);
    let ids: Vec<Uuid> = pick(&view, cx, &[R1, R2], &[]).into_iter().collect();
    view.update(cx, |view, cx| {
        view.set_placements_label(&ids, BoardLabel::Reference, false, cx);
    });
    let mut expected = before.clone();
    for p in [R1, R2] {
        board_in(&mut expected).placements[p].hide_reference = true;
    }
    check(&view, cx, &before, &expected, false);
}

#[gpui::test]
fn flipping_turns_locked_parts_over_too(cx: &mut TestAppContext) {
    let (before, draft) = locked_and_draft();
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R1, R2], &[draft]);
    view.update(cx, |view, cx| view.flip_board_selection(cx));
    let expected = expected(&view, cx, &before, &ids, |board| {
        board.placements.iter_mut().for_each(turn_over);
    });
    check(&view, cx, &before, &expected, true);
}

#[gpui::test]
fn choosing_a_side_flips_one_part_or_several(cx: &mut TestAppContext) {
    // R1 flipped already, its routes left as they were laid.
    let mut before = routed();
    turn_over(&mut board_in(&mut before).placements[R1]);
    let view = view(before.clone(), cx);
    let ids = pick(&view, cx, &[R2], &[]);
    let r2 = *ids.iter().next().unwrap();
    let flipped = expected(&view, cx, &before, &ids, |board| {
        turn_over(&mut board.placements[R2]);
    });
    view.update(cx, |view, cx| view.set_placement_side(r2, true, cx));
    check(&view, cx, &before, &flipped, true);
    view.update(cx, |view, cx| view.set_placements_side(&[r2], true, cx));
    check(&view, cx, &before, &flipped, true);

    // The side it's on: a step for one part's chooser, none for several's.
    view.update(cx, |view, cx| view.set_placements_side(&[r2], false, cx));
    assert_eq!(steps(&view, cx), 0);
    view.update(cx, |view, cx| view.set_placement_side(r2, false, cx));
    cx.run_until_parked();
    assert_eq!(steps(&view, cx), 1);
    assert_eq!(copper(&drawing_of(&view, cx)), copper(&before));
}

/// Type `text` into `target` and press Enter.
fn type_in(view: &Entity<SheetView>, cx: &mut TestAppContext, target: EditTarget, text: &str) {
    view.update(cx, |view, cx| {
        view.typing.begin(target, TextEdit::new(text.to_string()));
        view.commit_edit(cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_typed_place_moves_locked_parts_and_leaves_their_routes(cx: &mut TestAppContext) {
    let (before, _) = locked_and_draft();
    let view = view(before.clone(), cx);
    let id = board_of(&before).placements[R1].id;
    let at = |field| EditTarget::PlacementField { id, field };
    let typed = [
        (PlacementField::X, "7", Pt::new(7.0, 5.0), FRAC_PI_2),
        (PlacementField::Y, "6.25", Pt::new(5.0, 6.25), FRAC_PI_2),
        (PlacementField::Rotation, "-90", Pt::new(5.0, 5.0), PI * 1.5),
    ];
    for (field, text, offset, rotation) in typed {
        type_in(&view, cx, at(field), text);
        let mut wanted = before.clone();
        let r1 = &mut board_in(&mut wanted).placements[R1];
        (r1.offset, r1.rotation) = (offset, rotation);
        check(&view, cx, &before, &wanted, false);
    }
    // The number it has takes a step; one that can't be read doesn't.
    type_in(&view, cx, at(PlacementField::X), "5");
    assert_eq!(steps(&view, cx), 1);
    assert_eq!(drawing_of(&view, cx), before);
    type_in(&view, cx, at(PlacementField::X), "five");
    assert_eq!(steps(&view, cx), 1);
}

#[gpui::test]
fn a_typed_rotation_for_several_leaves_their_routes(cx: &mut TestAppContext) {
    let (before, _) = locked_and_draft();
    let view = view(before.clone(), cx);
    pick(&view, cx, &[R1, R2], &[]);
    let rotation = EditTarget::PlacementsField(PlacementField::Rotation);
    type_in(&view, cx, rotation, "90");
    assert_eq!(steps(&view, cx), 0);
    type_in(&view, cx, rotation, "180");
    let mut wanted = before.clone();
    for placement in &mut board_in(&mut wanted).placements {
        placement.rotation = PI;
    }
    check(&view, cx, &before, &wanted, false);
}

/// [`crossed`] with R1 in two units (the second beside R2), both showing
/// their value.
fn in_units() -> Drawing {
    let mut drawing = crossed();
    let page = 1;
    let parts = &mut drawing.pages[page].parts;
    let at = |parts: &[Part], reference: &str| {
        let named = |p: &Part| p.info.as_ref().is_some_and(|i| i.reference() == reference);
        parts.iter().position(named).unwrap()
    };
    let r1 = at(parts, "R1");
    let group = parts[r1].id;
    let mut second = parts[r1].clone();
    second.id = Uuid::new_v4();
    for (number, part) in [(1, &mut parts[r1]), (2, &mut second)] {
        part.unit = Some(ecad_core::model::Unit {
            group,
            number,
            count: 2,
            name: String::new(),
        });
        part.sync_labels();
    }
    parts.push(second);
    drawing
}

/// Every part's reference and value, and the value it shows.
fn values(drawing: &Drawing) -> Vec<(String, String, String)> {
    let parts = drawing.pages.iter().flat_map(|page| page.parts.iter());
    parts
        .filter_map(|part| {
            let info = part.info.as_ref()?;
            let label = part
                .items
                .iter()
                .find(|item| item.field == Some(LabelField::Value));
            let label = label.map(|item| item.text.clone()).unwrap_or_default();
            Some((info.reference(), info.value.clone(), label))
        })
        .collect()
}

fn valued(list: &[(&str, &str)]) -> Vec<(String, String, String)> {
    let entry = |&(r, v): &(&str, &str)| (r.to_string(), v.to_string(), v.to_string());
    list.iter().map(entry).collect()
}

#[gpui::test]
fn a_field_is_set_on_every_unit_and_its_labels(cx: &mut TestAppContext) {
    let before = in_units();
    let view = view(before.clone(), cx);
    view.update(cx, |view, _| view.page_index = 1);
    let part = before.pages[1].parts.last().unwrap().id;
    let field = |field| EditTarget::Field { part, field };
    type_in(&view, cx, field(InspectorField::Value), " 4k7 ");
    let after = drawing_of(&view, cx);
    let wanted = valued(&[("R1", "4k7"), ("R2", "1k"), ("R1", "4k7")]);
    assert_eq!(values(&after), wanted);
    assert_eq!(steps(&view, cx), 1);

    // What it is already, and a reference that isn't one: no step.
    type_in(&view, cx, field(InspectorField::Value), "4k7");
    type_in(&view, cx, field(InspectorField::Reference), "12");
    assert_eq!(steps(&view, cx), 1);
    assert_eq!(drawing_of(&view, cx), after);

    type_in(&view, cx, field(InspectorField::Reference), "R7");
    let wanted = valued(&[("R7", "4k7"), ("R2", "1k"), ("R7", "4k7")]);
    assert_eq!(values(&drawing_of(&view, cx)), wanted);
    view.update(cx, |view, _| {
        view.undo();
        view.undo();
    });
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn a_field_of_several_parts_is_set_on_all(cx: &mut TestAppContext) {
    let before = in_units();
    let view = view(before.clone(), cx);
    // One unit of R1, and R2.
    let parts = &before.pages[1].parts;
    let r2 = parts
        .iter()
        .find(|p| p.info.as_ref().is_some_and(|i| i.reference() == "R2"));
    let picked = HashSet::from([parts.last().unwrap().id, r2.unwrap().id]);
    let set = |view: &Entity<SheetView>, cx: &mut TestAppContext, text: Option<&str>| {
        view.update(cx, |view, cx| {
            view.page_index = 1;
            view.schematic.select(picked.clone());
            view.start_parts_field_edit(InspectorField::Value, cx);
            if let (Some(text), Some(typed)) = (text, view.typing.text_mut()) {
                *typed = TextEdit::new(text.to_string());
            }
            view.commit_edit(cx);
        });
    };
    // Mixed, and left alone.
    set(&view, cx, None);
    assert_eq!(steps(&view, cx), 0);
    assert_eq!(drawing_of(&view, cx), before);

    set(&view, cx, Some("22k"));
    let wanted = valued(&[("R1", "22k"), ("R2", "22k"), ("R1", "22k")]);
    assert_eq!(values(&drawing_of(&view, cx)), wanted);
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, _| view.undo());
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn deleting_takes_tracks_vias_and_drafts_but_not_parts(cx: &mut TestAppContext) {
    let (mut before, draft) = locked_and_draft();
    let via = Via {
        id: Uuid::new_v4(),
        at: Pt::new(2.0, 2.0),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    let via_id = via.id;
    let board = board_in(&mut before);
    board.vias.push(via);
    let track = board.tracks[0].id;
    let view = view(before.clone(), cx);

    // A footprint goes with its part, not from the board.
    let only = pick(&view, cx, &[R2], &[]);
    view.update(cx, |view, cx| view.delete_board_selection(cx));
    assert_eq!(steps(&view, cx), 0);
    view.update(cx, |view, _| assert_eq!(*view.pcb.selection(), only));
    assert_eq!(drawing_of(&view, cx), before);

    pick(&view, cx, &[R2], &[draft, via_id, track]);
    view.update(cx, |view, cx| view.delete_board_selection(cx));
    assert_eq!(steps(&view, cx), 1);
    let mut wanted = before.clone();
    let board = board_in(&mut wanted);
    board.tracks.remove(0);
    board.vias.clear();
    board.drafts.clear();
    assert_eq!(drawing_of(&view, cx), wanted);
    view.update(cx, |view, _| {
        assert!(view.pcb.selection().is_empty());
        view.undo();
    });
    assert_eq!(drawing_of(&view, cx), before);
}

/// A press and release at `bp`, and what it left selected.
fn click(view: &Entity<SheetView>, cx: &mut TestAppContext, bp: Pt) -> HashSet<Uuid> {
    view.update(cx, |view, cx| {
        let sheet = on_sheet(view, bp);
        view.board_mouse_down(sheet, &MouseDownEvent::default(), cx);
        view.board_mouse_up(cx);
        view.pcb.selection().clone()
    })
}

/// [`crossed`] with a via at `at`, and a track from there to `end`.
pub(super) fn with_via(at: Pt, end: Pt) -> (Drawing, Uuid, Uuid) {
    let mut drawing = crossed();
    let via = Via {
        id: Uuid::new_v4(),
        at,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    let track = Track::new(CopperLayer::Top, 0.25, vec![at, end]);
    let ids = (via.id, track.id);
    let board = board_in(&mut drawing);
    board.vias.push(via);
    board.tracks.push(track);
    (drawing, ids.0, ids.1)
}

#[gpui::test]
fn a_via_is_picked_and_deleted_with_its_track_selected(cx: &mut TestAppContext) {
    let at = Pt::new(8.0, 2.0);
    let (before, via, track) = with_via(at, Pt::new(12.0, 2.0));
    let view = view(before.clone(), cx);
    assert_eq!(click(&view, cx, Pt::new(10.0, 2.0)), HashSet::from([track]));
    assert_eq!(click(&view, cx, at), HashSet::from([via]));
    view.update(cx, |view, cx| view.delete_board_selection(cx));
    let after = drawing_of(&view, cx);
    assert!(board_of(&after).vias.is_empty());
    assert_eq!(board_of(&after).tracks, board_of(&before).tracks);
    assert_eq!(steps(&view, cx), 1);
}

#[gpui::test]
fn a_second_click_picks_the_via_in_a_pad(cx: &mut TestAppContext) {
    let (before, via, track) = with_via(G2, Pt::new(12.0, 2.0));
    let r2 = board_of(&before).placements[R2].id;
    let view = view(before.clone(), cx);
    assert_eq!(click(&view, cx, G2), HashSet::from([r2]));
    // Dragged, it's still the footprint that moves.
    view.update(cx, |view, cx| {
        let sheet = on_sheet(view, G2);
        view.board_mouse_down(sheet, &MouseDownEvent::default(), cx);
    });
    drag_to(&view, cx, G2 + Pt::new(1.0, 0.0));
    view.update(cx, |view, cx| {
        view.board_mouse_up(cx);
        assert_eq!(*view.pcb.selection(), HashSet::from([r2]));
        view.undo();
        view.pcb.select(HashSet::from([r2]));
    });
    assert_eq!(click(&view, cx, G2), HashSet::from([via]));
    view.update(cx, |view, cx| view.delete_board_selection(cx));
    let after = drawing_of(&view, cx);
    assert!(board_of(&after).vias.is_empty());
    assert_eq!(board_of(&after).placements, board_of(&before).placements);
    // With no via there, clicking again goes on to the track.
    assert_eq!(click(&view, cx, G2), HashSet::from([r2]));
    assert_eq!(click(&view, cx, G2), HashSet::from([track]));
}

/// Clicking at one place goes through what's there, in order, and round.
#[gpui::test]
fn clicking_again_goes_through_everything_there(cx: &mut TestAppContext) {
    let (mut before, r1, r2) = stacked();
    let board = board_in(&mut before);
    let at = board.placements[R1].offset;
    let around = |by: f64| {
        let corners = [(-by, -by), (by, -by), (by, by), (-by, by)];
        corners.map(|(x, y)| at + Pt::new(x, y)).to_vec()
    };
    let track = Track::new(CopperLayer::Top, 0.25, vec![at, at + Pt::new(6.0, 0.0)]);
    let crossing = Track::new(CopperLayer::Bottom, 0.25, vec![at, at + Pt::new(5.0, 0.0)]);
    let (large, small) = (Keepout::new(around(3.0)), Keepout::new(around(2.0)));
    let here = at + Pt::new(0.2, 0.0);
    let through = [
        BoardPick::Item(track.id),
        BoardPick::Item(crossing.id),
        BoardPick::Item(r1),
        BoardPick::Item(r2),
        BoardPick::Keepout(small.id),
        BoardPick::Keepout(large.id),
    ];
    board.tracks = vec![track, crossing];
    board.keepouts = vec![large, small];
    let view = view(before.clone(), cx);
    view.update(cx, |view, _| {
        assert_eq!(view.board_stack_at(here), through);
        // Close in, so the tracks' corners are out of reach.
        view.viewport.zoom = 100.0;
    });
    let picked = |cx: &mut TestAppContext| {
        click(&view, cx, here);
        view.update(cx, |view, _| view.pcb.picked())
    };
    for _ in 0..2 {
        for (i, &pick) in through.iter().enumerate() {
            assert_eq!(picked(cx), Some(pick));
            // A track's piece is picked before going on from it.
            if i < 2 {
                view.update(cx, |view, _| assert!(view.picked_piece().is_none()));
                assert_eq!(picked(cx), Some(pick));
                view.update(cx, |view, _| assert!(view.picked_piece().is_some()));
            }
        }
    }
    // A click elsewhere starts again from the top.
    let aside = here + Pt::new(0.5, 0.0);
    click(&view, cx, aside);
    view.update(cx, |view, _| {
        assert_eq!(view.pcb.picked(), Some(through[0]))
    });
    assert_eq!(&drawing_of(&view, cx), &before);
}

/// A part clicked through to is what a drag from there moves, not the track
/// over it, and dragging doesn't go on to the next thing.
#[gpui::test]
fn a_part_clicked_through_to_is_dragged(cx: &mut TestAppContext) {
    let (mut before, r1, _) = stacked();
    let board = board_in(&mut before);
    let at = board.placements[R1].offset;
    let track = Track::new(CopperLayer::Top, 0.25, vec![at, at + Pt::new(6.0, 0.0)]);
    let tracks = vec![track];
    board.tracks = tracks.clone();
    let view = view(before, cx);
    let here = at + Pt::new(0.2, 0.0);
    click(&view, cx, here);
    view.update(cx, |view, _| view.pcb.select(HashSet::from([r1])));
    view.update(cx, |view, cx| {
        let sheet = on_sheet(view, here);
        view.board_mouse_down(sheet, &MouseDownEvent::default(), cx);
    });
    drag_to(&view, cx, here + Pt::new(2.0, 0.0));
    view.update(cx, |view, cx| {
        view.board_mouse_up(cx);
        assert_eq!(*view.pcb.selection(), HashSet::from([r1]));
        let board = view.board_ref().unwrap();
        assert!(board.placements[R1].offset.x > at.x);
        assert_eq!(board.tracks, tracks);
    });
}

/// Route from `points[0]` on the top, its corners as given.
/// [`crossed`] with R2 moved onto R1, on the bottom, and their ids.
fn stacked() -> (Drawing, Uuid, Uuid) {
    let mut drawing = crossed();
    let board = board_in(&mut drawing);
    board.placements[R2].offset = board.placements[R1].offset;
    board.placements[R2].side = Some(CopperLayer::Bottom);
    let ids = (board.placements[R1].id, board.placements[R2].id);
    (drawing, ids.0, ids.1)
}

#[gpui::test]
fn clicking_again_picks_the_part_on_the_other_side(cx: &mut TestAppContext) {
    let (before, top, bottom) = stacked();
    let view = view(before.clone(), cx);
    let at = board_of(&before).placements[R1].offset;
    drag_to(&view, cx, at);
    view.update(cx, |view, _| assert_eq!(view.pcb.hover(), Some(top)));
    assert_eq!(click(&view, cx, at), HashSet::from([top]));
    // The next click's is outlined.
    view.update(cx, |view, _| assert_eq!(view.pcb.hover(), Some(bottom)));
    assert_eq!(click(&view, cx, at), HashSet::from([bottom]));
    // Dragged, it's the one selected that moves, though it's underneath.
    view.update(cx, |view, cx| {
        let sheet = on_sheet(view, at);
        view.board_mouse_down(sheet, &MouseDownEvent::default(), cx);
    });
    drag_to(&view, cx, at + Pt::new(2.0, 0.0));
    view.update(cx, |view, cx| {
        view.board_mouse_up(cx);
        assert_eq!(*view.pcb.selection(), HashSet::from([bottom]));
        let placements = &view.board_ref().unwrap().placements;
        assert_eq!(placements[R1].offset, at);
        assert!(placements[R2].offset.x > at.x);
        view.undo();
        view.pcb.select(HashSet::from([bottom]));
    });
    assert_eq!(click(&view, cx, at), HashSet::from([top]));
    // A click elsewhere on the one selected keeps it.
    let aside = at + Pt::new(0.0, 0.6);
    assert_eq!(click(&view, cx, aside), HashSet::from([top]));
    assert_eq!(click(&view, cx, aside), HashSet::from([bottom]));
    assert_eq!(click(&view, cx, at), HashSet::from([bottom]));
    // Shift adds the one on top to the one underneath.
    view.update(cx, |view, cx| {
        view.pcb.select(HashSet::from([bottom]));
        let shift = MouseDownEvent {
            modifiers: gpui::Modifiers::shift(),
            ..Default::default()
        };
        view.board_mouse_down(on_sheet(view, at), &shift, cx);
        view.board_mouse_up(cx);
        assert_eq!(*view.pcb.selection(), HashSet::from([top, bottom]));
    });
}

#[gpui::test]
fn the_side_that_stands_out_is_picked_first(cx: &mut TestAppContext) {
    use ecad_core::{BoardLayer, LayerMode};
    let (before, top, bottom) = stacked();
    let view = view(before.clone(), cx);
    let at = board_of(&before).placements[R1].offset;
    view.update(cx, |view, _| {
        let order = |view: &SheetView| view.board_placements_at(at);
        assert_eq!(order(view), [top, bottom]);
        // The face worked on is in front.
        view.set_active_layer(BoardLayer::Copper(CopperLayer::Bottom));
        assert_eq!(order(view), [bottom, top]);
        for mode in [LayerMode::Dim, LayerMode::Grey, LayerMode::Hide] {
            view.pcb.show_others(mode);
            assert_eq!(order(view), [bottom, top]);
        }
        view.pcb.show_others(LayerMode::Show);
        view.pcb.turn_over();
        assert_eq!(order(view), [bottom, top]);
        view.set_active_layer(BoardLayer::Copper(CopperLayer::Top));
        assert_eq!(order(view), [top, bottom]);
    });
}

#[gpui::test]
fn turning_the_board_over_works_on_the_face_looked_at(cx: &mut TestAppContext) {
    use ecad_core::{BoardLayer, FootprintLayer};
    let view = view(crossed(), cx);
    let top = BoardLayer::Copper(CopperLayer::Top);
    let bottom = BoardLayer::Copper(CopperLayer::Bottom);
    view.update(cx, |view, cx| {
        view.set_active_layer(top);
        view.toggle_view_from_below();
        assert_eq!(view.active_layer(), bottom);
        assert!(view.ink.on_back());
        view.toggle_view_from_below();
        assert_eq!(view.active_layer(), top);
        // Drawing goes to the same layer of the other face.
        view.set_active_layer(BoardLayer::Front(FootprintLayer::Fab));
        view.toggle_view_from_below();
        assert_eq!(view.active_layer(), BoardLayer::Back(FootprintLayer::Fab));
        assert_eq!(view.routing.layer(), CopperLayer::Bottom);
        view.toggle_view_from_below();
        // A route going stays on its layer.
        begin(view, &gnd_way()[..2]);
        view.toggle_view_from_below();
        assert_eq!(view.active_layer(), top);
        view.hand.put_down();
        view.toggle_view_from_below();
        // So does a layer inside the board.
        view.set_layer_count(4, cx);
        let inner = BoardLayer::Copper(CopperLayer::Inner(1));
        view.set_active_layer(inner);
        view.toggle_view_from_below();
        assert_eq!(view.active_layer(), inner);
    });
}

#[gpui::test]
fn the_layer_button_switches_two_layers_and_lists_more(cx: &mut TestAppContext) {
    use super::text_menu::HOLD;
    let view = view(crossed(), cx);
    let menu = Some(super::toolbar::ToolbarPopup::Layer);
    view.update(cx, |view, cx| {
        view.press_layer_button(cx);
        // Nothing till it's let go, as it may be held.
        assert_eq!(view.routing.layer(), CopperLayer::Top);
        view.release_layer_button(cx);
        assert_eq!(view.routing.layer(), CopperLayer::Bottom);
        assert_eq!(view.menus.popup(), None);
        view.press_layer_button(cx);
    });
    cx.executor().advance_clock(HOLD * 2);
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert_eq!(view.menus.popup(), menu);
        // Letting go leaves the menu up, and the layer as it was.
        view.release_layer_button(cx);
        assert_eq!(view.menus.popup(), menu);
        assert_eq!(view.routing.layer(), CopperLayer::Bottom);
        view.choose_layer(CopperLayer::Top, cx);
        assert_eq!(view.menus.popup(), None);
        assert_eq!(view.routing.layer(), CopperLayer::Top);
        view.set_layer_count(4, cx);
        view.press_layer_button(cx);
        view.release_layer_button(cx);
        assert_eq!(view.menus.popup(), menu);
        assert_eq!(view.routing.layer(), CopperLayer::Top);
        view.choose_layer(CopperLayer::Inner(2), cx);
        assert_eq!(view.routing.layer(), CopperLayer::Inner(2));
    });
}

#[gpui::test]
fn the_layer_button_takes_the_mouse(cx: &mut TestAppContext) {
    use crate::settings::ui::{TOOLBAR_BUTTON_W, TOOLBAR_HEIGHT};
    let drawing = crossed();
    let page = drawing.board_page_index().unwrap();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = SheetView::new(drawing, "crossed".into(), None, cx);
        view.page_index = page;
        view.in_pcb = true;
        view
    });
    // Where there's a menu button (`menu_button.rs`), it and the gap after it
    // come first.
    let menu_button = if cfg!(target_os = "macos") {
        0.0
    } else {
        TOOLBAR_BUTTON_W + 8.0
    };
    let at = gpui::point(px(110.0 + menu_button), px(TOOLBAR_HEIGHT / 2.0));
    let layer =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.routing.layer());
    cx.run_until_parked();
    assert_eq!(layer(cx), CopperLayer::Top);
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(layer(cx), CopperLayer::Bottom);
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(layer(cx), CopperLayer::Top);
    // With more layers the menu comes up, and a row in it can be clicked.
    view.update(cx, |view, cx| view.set_layer_count(4, cx));
    cx.simulate_click(at, Modifiers::default());
    let open = view.read_with(cx, |view, _| view.menus.popup().is_some());
    assert!(open);
    let second = at + gpui::point(px(0.0), px(71.0));
    cx.simulate_click(second, Modifiers::default());
    assert_eq!(layer(cx), CopperLayer::Inner(1));
}

#[gpui::test]
fn a_layer_picked_while_routing_is_reached_by_one_via(cx: &mut TestAppContext) {
    use ecad_core::BoardLayer;
    let view = view(crossed(), cx);
    let at = Pt::new(5.0, 8.0);
    view.update(cx, |view, cx| {
        let pick = |view: &mut SheetView, layer, cx: &mut Context<SheetView>| {
            view.pick_layer(BoardLayer::Copper(layer), cx);
        };
        // With no route going it's only a choice.
        pick(view, CopperLayer::Bottom, cx);
        assert_eq!(view.routing.layer(), CopperLayer::Bottom);
        assert!(board_of(&view.drawing).vias.is_empty());
        begin(view, &[G1, at]);
        // The layer it's on already.
        pick(view, CopperLayer::Top, cx);
        assert_eq!(view.hand.tool().route_points(), [G1, at]);
        let before = board_of(&view.drawing).tracks.len();
        pick(view, CopperLayer::Bottom, cx);
        let board = board_of(&view.drawing);
        assert_eq!(board.tracks.len(), before + 1);
        assert_eq!(board.tracks.last().unwrap().layer, CopperLayer::Top);
        assert_eq!(board.vias.len(), 1);
        assert_eq!(board.vias[0].at, at);
        assert_eq!(view.active_layer(), BoardLayer::Copper(CopperLayer::Bottom));
        assert_eq!(view.hand.tool().route_points(), [at]);
        // Back again at the same corner needs no other.
        pick(view, CopperLayer::Top, cx);
        assert_eq!(board_of(&view.drawing).vias.len(), 1);
        assert_eq!(view.hand.tool().route_points(), [at]);
    });
}

fn begin(view: &mut SheetView, points: &[Pt]) {
    view.hand.take_up(Tool::Route(Stroke::default()));
    view.routing.route_on(CopperLayer::Top);
    view.begin_route(points[0]);
    view.hand.route_mut().unwrap().points = points.to_vec();
}

/// GND's way round the outside on the top.
fn gnd_way() -> Vec<Pt> {
    let corners = [(5.0, 8.0), (18.0, 8.0), (18.0, 4.2)];
    let between = corners.map(|(x, y)| Pt::new(x, y));
    [&[G1][..], &between[..], &[G2][..]].concat()
}

#[gpui::test]
fn a_route_drawn_is_a_track_with_its_record(cx: &mut TestAppContext) {
    let before = crossed();
    let view = view(before.clone(), cx);
    let (track, width) = view.update(cx, |view, cx| {
        let mut points = gnd_way();
        // A corner on top of the last says nothing.
        points.insert(1, G1 + Pt::new(0.0005, 0.0));
        begin(view, &points);
        let session = view.routing.session().unwrap();
        let made = (session.track, session.width);
        view.finish_route(cx);
        assert!(
            view.hand.tool().route_points().is_empty() && view.hand.tool().route_cursor().is_none()
        );
        made
    });
    let after = drawing_of(&view, cx);
    let board = board_of(&after);
    assert_eq!(board.tracks.len(), 1);
    let drawn = &board.tracks[0];
    assert_eq!((drawn.id, drawn.width), (track, width));
    assert_eq!((drawn.layer, &drawn.points), (CopperLayer::Top, &gnd_way()));
    // A supply net's own width, not the board's.
    assert!(width > board.track_width);
    assert_eq!(board.routes.len(), 1);
    let route = &board.routes[0];
    assert!(route.intact(board));
    assert_eq!((route.from, route.to), (G1, G2));
    assert!(route.from_pad.is_some() && route.to_pad.is_some());
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, cx| {
        view.undo();
        // One corner is no track.
        begin(view, &[G1]);
        view.finish_route(cx);
    });
    assert_eq!(steps(&view, cx), 0);
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn a_route_between_two_points_on_a_track_replaces_the_stretch(cx: &mut TestAppContext) {
    let mut before = crossed();
    let old = Track::new(CopperLayer::Top, 0.5, gnd_way());
    board_in(&mut before).tracks.push(old);
    let view = view(before.clone(), cx);
    let (from, to) = (Pt::new(8.0, 8.0), Pt::new(14.0, 8.0));
    let way = vec![from, Pt::new(9.0, 9.0), Pt::new(13.0, 9.0), to];
    view.update(cx, |view, cx| {
        begin(view, &way);
        view.finish_route(cx);
    });
    let after = drawing_of(&view, cx);
    let mut wanted = before.clone();
    let board = board_in(&mut wanted);
    let [g1, a, b, c, g2] = <[Pt; 5]>::try_from(gnd_way()).unwrap();
    board.tracks[0].points = vec![g1, a, from];
    let end = vec![to, b, c, g2];
    let like = |points| Track::new(CopperLayer::Top, 0.5, points);
    board.tracks.extend([like(end), like(way)]);
    assert_eq!(copper(&after), copper(&wanted));
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, _| view.undo());
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn a_route_with_no_session_is_a_plain_track_and_joins(cx: &mut TestAppContext) {
    let mut before = crossed();
    let [g1, a, b, c, g2] = <[Pt; 5]>::try_from(gnd_way()).unwrap();
    board_in(&mut before).tracks.push(Track::new(
        CopperLayer::Top,
        0.5,
        vec![Pt::new(10.0, 8.0), b, c, g2],
    ));
    let view = view(before.clone(), cx);
    view.update(cx, |view, cx| {
        begin(view, &[g1, a, Pt::new(10.0, 8.0)]);
        view.routing.begin_session(None);
        view.finish_route(cx);
    });
    let after = drawing_of(&view, cx);
    let mut wanted = before.clone();
    board_in(&mut wanted).tracks = vec![Track::new(CopperLayer::Top, 0.5, gnd_way())];
    let backwards = {
        let mut other = wanted.clone();
        board_in(&mut other).tracks[0].points.reverse();
        other
    };
    assert!(
        [copper(&wanted), copper(&backwards)].contains(&copper(&after)),
        "{:?}",
        copper(&after)
    );
    assert!(board_of(&after).routes.is_empty());
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, _| view.undo());
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn a_route_that_pushed_copper_aside_moves_it_as_one_step(cx: &mut TestAppContext) {
    let mut before = crossed();
    let corners = [(15.0, 8.2), (2.0, 8.2), (2.0, 6.0)];
    let corners = corners.map(|(x, y)| Pt::new(x, y));
    let stub = [&[A2][..], &corners[..]].concat();
    let stub = Track::new(CopperLayer::Top, 0.25, stub);
    let stub_id = stub.id;
    board_in(&mut before).tracks.push(stub);
    let view = view(before.clone(), cx);
    let (track, points) = view.update(cx, |view, cx| {
        view.routing.test_push_aside(true);
        begin(view, &[G1, Pt::new(5.0, 7.0)]);
        assert!(view.try_shove(Pt::new(9.0, 7.8)));
        let session = view.routing.session().unwrap();
        assert_eq!(session.pushed.len(), 1);
        let made = (session.track, view.hand.tool().route_points().to_vec());
        view.finish_route(cx);
        made
    });
    let after = drawing_of(&view, cx);
    let board = board_of(&after);
    assert_eq!(board.tracks.len(), 2);
    let find = |id| board.tracks.iter().find(|t| t.id == id).unwrap();
    assert_eq!(find(track).points, points);
    assert_ne!(find(stub_id).points, board_of(&before).tracks[0].points);
    // The record's wraps are of the copper where it was pushed to.
    assert_eq!(board.routes.len(), 1);
    assert!(board.routes[0].intact(board));
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, _| view.undo());
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn a_via_finishes_the_route_and_starts_the_next_layer(cx: &mut TestAppContext) {
    let before = crossed();
    let view = view(before.clone(), cx);
    let at = Pt::new(5.0, 8.0);
    let mut went = None;
    view.update(cx, |view, cx| {
        begin(view, &[G1, at]);
        view.add_via(cx);
        assert_eq!(view.routing.layer(), CopperLayer::Bottom);
        assert_eq!(view.hand.tool().route_points(), [at]);
        assert!(view.routing.session().is_some());
        went = Some((*view.drawing).clone());
    });
    let after = went.unwrap();
    let board = board_of(&after);
    assert_eq!((board.tracks.len(), board.routes.len()), (1, 1));
    assert_eq!(board.vias.len(), 1);
    let via = &board.vias[0];
    assert_eq!((via.at, via.diameter, via.drill), (at, 0.6, 0.3));
    // The track is one step, its via another.
    assert_eq!(steps(&view, cx), 2);
    view.update(cx, |view, _| view.undo());
    let track_only = drawing_of(&view, cx);
    assert_eq!(board_of(&track_only).vias.len(), 0);
    assert_eq!(board_of(&track_only).tracks, board.tracks);
    view.update(cx, |view, _| view.undo());
    assert_eq!(drawing_of(&view, cx), before);
}

#[gpui::test]
fn a_classes_width_and_gap_are_set_by_row(cx: &mut TestAppContext) {
    let mut before = crossed();
    before.add_net_class(BaseClass::Power);
    let view = view(before.clone(), cx);
    let own = BaseClass::ALL.len();
    let power = BaseClass::ALL
        .iter()
        .position(|&b| b == BaseClass::Power)
        .unwrap();
    let cell = |row, field| EditTarget::RuleClass { row, field };
    type_in(&view, cx, cell(power, ClassField::Track), "0.8 mm");
    type_in(&view, cx, cell(power, ClassField::Gap), "0.3");
    type_in(&view, cx, cell(own, ClassField::Track), "1.2");
    type_in(&view, cx, cell(own, ClassField::Gap), "0.4");
    assert_eq!(steps(&view, cx), 4);
    let after = drawing_of(&view, cx);
    let rules = after.class_rules[&BaseClass::Power];
    assert_eq!((rules.track_width, rules.clearance), (Some(0.8), Some(0.3)));
    let class = &after.net_classes[0];
    assert_eq!((class.track_width, class.clearance), (Some(1.2), Some(0.4)));
    // The same again, unreadable, or no such row: no step.
    type_in(&view, cx, cell(power, ClassField::Track), "0.8");
    type_in(&view, cx, cell(own, ClassField::Gap), "0.4");
    type_in(&view, cx, cell(own, ClassField::Gap), "wide");
    type_in(&view, cx, cell(own + 1, ClassField::Gap), "1");
    assert_eq!(steps(&view, cx), 4);
    // Emptied, a class goes back to following the board or its base.
    for (row, field) in [
        (power, ClassField::Track),
        (power, ClassField::Gap),
        (own, ClassField::Track),
        (own, ClassField::Gap),
    ] {
        type_in(&view, cx, cell(row, field), "");
    }
    assert_eq!(drawing_of(&view, cx), before);
    assert_eq!(steps(&view, cx), 8);
}

#[gpui::test]
fn a_nets_guessed_class_is_stored_as_none(cx: &mut TestAppContext) {
    let mut before = crossed();
    let own = before.add_net_class(BaseClass::Power);
    let view = view(before.clone(), cx);
    let parts = &before.pages[1].parts;
    let label = |p: &&Part| p.items[0].kind == PrimitiveKind::NetLabel && p.items[0].text == "GND";
    let part = parts.iter().find(label).unwrap().id;
    let class = |view: &Entity<SheetView>, cx: &mut TestAppContext, pick| {
        view.update(cx, |view, _| {
            view.page_index = 1;
            let guess = view.net_view(part).unwrap().guess;
            assert_eq!(guess, BaseClass::Ground);
            view.set_net_class(part, pick, guess);
            view.drawing.net_props("GND").class
        })
    };
    let clock = class(&view, cx, ClassPick::Base(BaseClass::Clock));
    assert_eq!(clock.as_deref(), Some("Clock"));
    assert_eq!(class(&view, cx, ClassPick::Own(0)), Some(own));
    assert_eq!(steps(&view, cx), 2);
    let guessed = class(&view, cx, ClassPick::Base(BaseClass::Ground));
    assert_eq!(guessed, None);
    assert!(drawing_of(&view, cx).nets.is_empty());
    // Guessed already: nothing to do.
    class(&view, cx, ClassPick::Base(BaseClass::Ground));
    assert_eq!(steps(&view, cx), 3);
}

#[gpui::test]
fn an_edit_that_changes_nothing_leaves_redo_and_the_saved_mark(cx: &mut TestAppContext) {
    let before = crossed();
    let view = view(before.clone(), cx);
    view.update(cx, |view, _| {
        let turn = |view: &mut SheetView| {
            view.edit(|this| {
                this.board_mut()
                    .is_some_and(|board| !std::mem::replace(&mut board.teardrops, true))
            })
        };
        assert!(turn(view) && view.file.is_dirty());
        view.undo();
        assert_eq!(*view.drawing, before);
        view.file.mark_clean();
        // Changed, but said not to be: put back as it was.
        assert!(!view.edit(|this| {
            this.board_mut().unwrap().teardrops = true;
            false
        }));
        assert_eq!(*view.drawing, before);
        assert!(!view.file.is_dirty());
        view.redo();
        assert!(view.board_ref().unwrap().teardrops);
    });
    assert_eq!(steps(&view, cx), 1);
}

#[gpui::test]
fn taking_up_a_tool_puts_the_last_away(cx: &mut TestAppContext) {
    let view = view(crossed(), cx);
    view.update(cx, |view, cx| {
        view.toggle_via_tool(cx);
        view.set_wire_mode(true, cx);
        assert!(view.hand.tool().is_wire());
        view.toggle_keepout_tool(cx);
        assert!(matches!(
            view.hand.tool(),
            Tool::Outline { keepout: true, .. }
        ));
        // Pan moves the view part way through an outline.
        view.perform(crate::toolbar::ToolbarItem::Pan, cx);
        assert!(view.hand.pans() && view.hand.tool().is_outline());
        view.toggle_routing(cx);
        assert!(!view.hand.pans() && view.hand.tool().is_route());
        // Only the wire tool goes when typing starts.
        view.hand.put_down_wire();
        assert!(view.hand.tool().is_route());
        view.toggle_routing(cx);
        assert_eq!(*view.hand.tool(), Tool::Select);
    });
}

#[gpui::test]
fn deleting_all_copper_is_one_step(cx: &mut TestAppContext) {
    let (before, _, _) = with_via(G1, A2);
    let view = view(before.clone(), cx);
    view.update(cx, |view, cx| {
        view.delete_all_copper(cx);
        let board = view.board_ref().unwrap();
        assert!(board.tracks.is_empty() && board.vias.is_empty());
        assert!(view.file.is_dirty() && view.routing.note().is_some());
    });
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, _| view.undo());
    assert_eq!(drawing_of(&view, cx), before);
}

/// Two pads joined by vias to a pour on the other side stay joined while
/// the pour refills after an edit.
#[gpui::test]
fn a_refill_leaves_pads_joined_through_a_pour(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let board = board_in(&mut drawing);
    for at in [G1, G2] {
        board.vias.push(Via {
            id: Uuid::new_v4(),
            at,
            drill: 0.3,
            diameter: 0.6,
            span: None,
            net: None,
        });
    }
    let pour = ecad_core::board::Zone::new("GND", ecad_core::CopperLayer::Bottom);
    board.zones.push(pour);
    let view = view(drawing, cx);
    let open = |view: &mut SheetView| view.derived().connections.list.len();
    let unrouted = |view: &mut SheetView| {
        let report = view.check_report();
        let text = |i: &ecad_core::checks::Issue| format!("{i:?}");
        let mut issues: Vec<String> = report.open.iter().map(text).collect();
        issues.sort();
        issues
    };
    view.update(cx, |view, cx| {
        assert!(view.pour_fills(cx).1, "a refill is under way");
    });
    cx.run_until_parked();
    let before = view.update(cx, |view, cx| {
        assert!(!view.pour_fills(cx).1);
        assert_eq!(open(view), 1, "only /A is left");
        unrouted(view)
    });
    view.update(cx, |view, cx| {
        view.edit(|this| {
            board_in(Arc::make_mut(&mut this.drawing)).teardrops = true;
            true
        });
        assert!(view.pour_fills(cx).1, "behind the drawing");
        assert_eq!(open(view), 1);
        assert_eq!(unrouted(view), before);
    });
    cx.run_until_parked();
    // A pour whose net changes doesn't stand in with its old fill.
    view.update(cx, |view, cx| {
        view.pour_fills(cx);
        view.edit(|this| {
            board_in(Arc::make_mut(&mut this.drawing)).zones[0].net = "/A".into();
            true
        });
        assert!(view.standing_fills().is_empty());
        assert_eq!(open(view), 2);
    });
}

/// Tracks expanded are worked out as pours are, away from the screen, on a
/// board with no pour too; turned off, or undone, they're gone at once.
#[gpui::test]
fn expanded_tracks_are_worked_out_without_a_pour(cx: &mut TestAppContext) {
    let mut drawing = routed();
    let board = board_in(&mut drawing);
    board.zones.clear();
    assert!(!board.tracks.is_empty());
    let view = view(drawing, cx);
    view.update(cx, |view, cx| {
        assert!(!view.pour_fills(cx).1, "nothing to work out");
        view.set_expand_tracks(ecad_core::expand::WIDE, cx);
        assert!(view.pour_fills(cx).1, "being worked out");
        assert!(view.expanded_shown().is_empty());
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert!(!view.pour_fills(cx).1);
        assert!(!view.expanded_shown().is_empty());
        view.undo();
        assert!(view.expanded_shown().is_empty());
    });
}

/// A pour added is picked with the Pours activity open, vias suggested for it
/// go when the pours change, and taking it away lets go of it.
#[gpui::test]
fn a_new_pour_is_picked_and_its_suggestion_goes_with_its_fill(cx: &mut TestAppContext) {
    let view = view(crossed(), cx);
    let refill = |cx: &mut TestAppContext| {
        view.update(cx, |view, cx| view.pour_fills(cx));
        cx.run_until_parked();
    };
    let id = view.update(cx, |view, cx| {
        view.add_pour(cx);
        let id = view.board_ref().unwrap().zones[0].id;
        assert_eq!(view.pcb.picked_pour(), Some(id));
        assert!(view.panels.activity() == crate::activity::Activity::Pours && view.panels.left().0);
        id
    });
    refill(cx);
    view.update(cx, |view, cx| {
        view.suggest_stitching(id, cx);
        assert!(view.stitch_shown().is_some());
        view.set_pour_islands(id, true, cx);
    });
    refill(cx);
    // A click on its copper picks it, whatever activity is open.
    view.update(cx, |view, cx| {
        let fills = view.pour_fills_shown();
        let board = view.board_ref().unwrap().outline_bounds();
        let steps = |from: f64, size: f64| (1..20).map(move |i| from + size * i as f64 / 20.0);
        let at = steps(board.x, board.w)
            .flat_map(|x| steps(board.y, board.h).map(move |y| Pt { x, y }))
            .find(|&at| fills[0].contains(at))
            .expect("some copper");
        view.pcb.unpick_areas();
        view.open_activity(crate::activity::Activity::Layers);
        view.pcb.begin_drag(BoardDrag::Band {
            origin: at,
            current: at,
        });
        view.board_mouse_up(cx);
        assert_eq!(view.pcb.picked_pour(), Some(id));
        assert!(view.panels.activity() == crate::activity::Activity::Pours);
    });
    view.update(cx, |view, cx| {
        assert!(view.stitch_shown().is_none(), "from the last fill");
        view.remove_pour(id, cx);
        assert_eq!(view.pcb.picked_pour(), None);
    });
}

/// Swap all makes its swaps as one undo step.
#[gpui::test]
fn swap_all_is_one_step(cx: &mut TestAppContext) {
    let view = view(crossed(), cx);
    let before = view.update(cx, |view, cx| {
        assert_eq!(view.routability().crossings, 1);
        view.start_swap_all(cx);
        view.drawing.clone()
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(steps(&view, cx), 1);
    view.update(cx, |view, _| {
        assert_eq!(view.routability().crossings, 0);
        assert!(view.routing.note().unwrap().starts_with("Made "));
        assert!(view.file.is_dirty() && !view.drawing.swapped.is_empty());
        view.undo();
        assert!(*view.drawing == *before);
    });
}

/// The Swaps list has only swaps checked against the whole board, a change
/// starts the check again, and one is made and routed again as one undo.
#[gpui::test]
fn swaps_are_checked_then_made_as_one_undo(cx: &mut TestAppContext) {
    let view = view(routed(), cx);
    let look = |view: &Entity<SheetView>, cx: &mut TestAppContext| {
        view.update(cx, |view, cx| {
            let list = view.swap_suggestions();
            view.worthy_swaps(&list, cx)
        })
    };
    let (kept, checking) = look(&view, cx);
    assert_eq!((kept.len(), checking), (0, Some(0)), "not checked yet");
    let wait = |cx: &mut TestAppContext| {
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_millis(500));
            cx.run_until_parked();
        }
    };
    wait(cx);
    let (kept, checking) = look(&view, cx);
    // R1's ends, or J1's pins.
    assert_eq!((kept.len(), checking), (2, None));
    view.update(cx, |view, cx| {
        view.make_swap(&kept[0], true, cx);
        assert_eq!(view.history.undo.len(), 1);
        assert!(view.derived().connections.list.is_empty());
        assert!(!view.drawing.swapped.is_empty());
        view.undo();
        assert!(view.drawing.swapped.is_empty());
    });
    let (kept, checking) = look(&view, cx);
    assert_eq!((kept.len(), checking), (0, Some(0)), "the board changed");
}

#[gpui::test]
fn keeping_vias_out_of_pads_is_one_undo(cx: &mut TestAppContext) {
    let view = view(crossed(), cx);
    let in_pads = |view: &SheetView| view.board_ref().unwrap().vias_in_pads;
    view.update(cx, |view, cx| {
        assert!(in_pads(view));
        view.set_vias_in_pads(true, cx);
        assert_eq!(view.history.undo.len(), 0, "already so");
        view.set_vias_in_pads(false, cx);
        assert!(!in_pads(view));
        assert_eq!(view.history.undo.len(), 1);
        view.toggle_vias_in_pads(cx);
        assert!(in_pads(view));
        view.undo();
        assert!(!in_pads(view));
    });
}

/// Routes laid at any angle are offered to lay again once only 45° will do,
/// and done as one undo; those an option loosened might shorten are offered
/// once.
#[gpui::test]
fn routes_are_laid_again_to_match_the_options_as_one_undo(cx: &mut TestAppContext) {
    use ecad_core::band::Style;
    let view = view(routed(), cx);
    let counts = |view: &SheetView| {
        let found = view.rematch();
        (found.against(), found.shorter())
    };
    let run = |cx: &mut TestAppContext| {
        view.update(cx, |view, cx| view.reroute_to_match(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    };
    view.update(cx, |view, cx| {
        assert_eq!(counts(view), (0, 0));
        assert!(view.rematch_button(cx).is_none());
        view.choose_board_style(Style::AnyAngle, cx);
        assert!(counts(view).1 > 0);
        assert!(view.rematch_button(cx).is_some());
        view.start_improve(cx);
        assert!(view.routing.improving().is_some());
        assert!(view.rematch_button(cx).is_some(), "still there, dimmed");
        view.routing.dismiss_improve();
    });
    run(cx);
    let any = view.update(cx, |view, cx| {
        assert!(view.routing.note().unwrap().starts_with("Re-routed "));
        assert_eq!(counts(view), (0, 0), "offered once");
        view.choose_board_style(Style::Diagonal, cx);
        assert!(counts(view).0 > 0);
        view.drawing.clone()
    });
    let before = steps(&view, cx);
    run(cx);
    assert_eq!(steps(&view, cx), before + 1);
    view.update(cx, |view, _| {
        assert_eq!(counts(view), (0, 0));
        assert!(view.derived().connections.list.is_empty());
        view.undo();
        assert!(*view.drawing == *any);
        assert!(counts(view).0 > 0);
    });
}

/// Kept to 90°, the slanting routes are offered to lay again square; with
/// 45° allowed after that, those it might shorten are.
#[gpui::test]
fn routes_are_laid_again_square_and_back(cx: &mut TestAppContext) {
    use ecad_core::band::Style;
    let view = view(routed(), cx);
    let slanting = |view: &SheetView| {
        let tracks = &view.board_ref().unwrap().tracks;
        tracks.iter().any(|t| !Style::Square.allows(&t.points))
    };
    view.update(cx, |view, cx| {
        assert!(slanting(view));
        view.choose_board_style(Style::Square, cx);
        assert!(view.rematch().against() > 0);
        view.reroute_to_match(cx);
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert!(!slanting(view));
        assert!(view.derived().connections.list.is_empty());
        view.choose_board_style(Style::Diagonal, cx);
        let found = view.rematch();
        assert_eq!(found.against(), 0);
        assert!(found.shorter() > 0);
    });
}

#[gpui::test]
fn the_route_panel_opens_as_it_was_left(cx: &mut TestAppContext) {
    let first = view(crossed(), cx);
    let saved = first.update(cx, |view, _| {
        assert!(view.open.routing_options, "open to begin with");
        view.open.routing_options = false;
        let shown = view.panels.left().0;
        view.panels
            .put_left_back(shown, crate::activity::Activity::Route);
        (*view.drawing_to_save()).clone()
    });
    let again = view(saved, cx);
    again.update(cx, |view, _| {
        assert!(!view.open.routing_options);
        assert_eq!(view.panels.activity(), crate::activity::Activity::Route);
    });
}

#[gpui::test]
fn swap_all_shows_its_list_and_a_tab_change_drops_the_nudge(cx: &mut TestAppContext) {
    use super::connections_panel::Tab;
    let view = view(crossed(), cx);
    view.update(cx, |view, cx| {
        assert_eq!(view.connections_card.tab(), Tab::Open);
        view.pcb.toggle_nudge(Uuid::new_v4());
        view.show_connections_tab(Tab::Open, cx);
        assert!(view.pcb.nudge_shown().is_some(), "the same tab");
        view.start_swap_all(cx);
        assert_eq!(view.connections_card.tab(), Tab::Swaps);
        assert_eq!(view.swaps_count(cx), "…");
        assert!(view.pcb.nudge_shown().is_none());
        view.routing.stop();
    });
}

/// A sheet with a dog-legged wire on it.
fn dog_leg() -> Drawing {
    let corners = [(0.0, 0.0), (0.0, 30.0), (50.0, 30.0), (50.0, 0.0)];
    let points = corners.iter().map(|&(x, y)| Pt::new(x, y)).collect();
    let page = Page {
        name: "1".into(),
        parts: vec![Part::new(
            vec![Primitive::new(PrimitiveKind::Wire, points)],
            None,
        )],
        ..Page::default()
    };
    Drawing {
        pages: vec![page],
        ..Drawing::default()
    }
}

#[gpui::test]
fn the_tidy_activity_shows_its_changes_only_while_open(cx: &mut TestAppContext) {
    let view = cx.new(|cx| SheetView::new(dog_leg(), "tidy".into(), None, cx));
    view.update(cx, |view, cx| {
        view.panels.dock_all();
        view.open_activity(Activity::Layers);
        assert!(view.tidy_ghosts().is_none());
        // Opened from the bar, with nothing else asked for.
        view.open_activity(Activity::Tidy);
        assert_eq!(view.tidy_ghosts().map(|g| g.len()), Some(1));
        // The numbering preview takes the card's place.
        view.start_annotate(cx);
        assert!(view.tidy_ghosts().is_none());
        view.start_tidy(cx);
        view.apply_tidy(cx);
        // One undo step, and the list is worked out again: nothing left.
        assert_eq!(view.history.undo.len(), 1);
        assert_eq!(view.tidy_ghosts().map(|g| g.len()), Some(0));
        view.undo();
        assert_eq!(view.tidy_ghosts().map(|g| g.len()), Some(1));
    });
}

#[gpui::test]
fn the_history_activity_has_a_card_without_the_menu(cx: &mut TestAppContext) {
    let view = cx.new(|cx| SheetView::new(dog_leg(), "history".into(), None, cx));
    view.update(cx, |view, cx| {
        assert!(view.activity_card(Activity::History, cx).is_some());
        view.start_tidy(cx);
        view.apply_tidy(cx);
        assert!(view.activity_card(Activity::History, cx).is_some());
    });
}

#[gpui::test]
fn an_import_leaves_nothing_of_the_drawing_before_it(cx: &mut TestAppContext) {
    let view = view(crossed(), cx);
    view.update(cx, |view, cx| {
        view.file.save_as_text(true);
        view.file.pretend_changed();
        view.hand.take_up(Tool::Via { cursor: None });
        view.push_undo();
        view.undo();
        view.push_undo();
        assert!(view.timeline.has_branches());
        view.show_unsaved(crossed(), "imported".into(), cx);
        assert!(!view.timeline.has_branches());
        assert!(!view.file.as_text() && !view.file.changed_outside() && view.file.is_dirty());
        assert!(view.history.undo.is_empty() && matches!(view.hand.tool(), Tool::Select));
        assert_eq!(view.display_name, "imported");
    });
}

#[gpui::test]
fn the_board_moves_to_another_sheet_in_one_step(cx: &mut TestAppContext) {
    let view = view(routed(), cx);
    view.update(cx, |view, cx| view.insert_sheet(view.page_index, cx));
    let (before, taken) = (drawing_of(&view, cx), steps(&view, cx));
    let from = before.board_page_index().unwrap();
    let to = from + 1;

    // Already there: nothing to do, and no step.
    view.update(cx, |view, cx| view.move_board_to_sheet(from, cx));
    assert_eq!(steps(&view, cx), taken);

    view.update(cx, |view, cx| view.move_board_to_sheet(to, cx));
    let after = drawing_of(&view, cx);
    assert_eq!(after.board_page_index(), Some(to));
    assert_eq!(board_of(&after), board_of(&before));
    assert_eq!(after.pages[from].parts, before.pages[from].parts);
    assert_eq!(steps(&view, cx), taken + 1);
    view.update(cx, |view, _| {
        assert_eq!(view.page_index, to);
        assert!(view.viewport.fits && view.board_ref().is_some());
        view.undo();
    });
    assert!(drawing_of(&view, cx) == before);
}

#[gpui::test]
fn copper_is_picked_in_one_step(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    board_in(&mut drawing).copper_weight = "35 µm".into();
    let view = view(drawing, cx);
    let (before, taken) = (drawing_of(&view, cx), steps(&view, cx));

    // The same thickness, whatever its unit: nothing to do.
    view.update(cx, |view, cx| view.set_copper(1.0, cx));
    assert_eq!(steps(&view, cx), taken);

    view.update(cx, |view, cx| view.set_copper(2.0, cx));
    assert_eq!(board_of(&drawing_of(&view, cx)).copper_weight, "2 oz");
    assert_eq!(steps(&view, cx), taken + 1);
    view.update(cx, |view, _| view.undo());
    assert!(drawing_of(&view, cx) == before);
}
