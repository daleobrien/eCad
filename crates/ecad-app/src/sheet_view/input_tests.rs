//! Who takes an event, on GPUI's test platform: Esc and Return through
//! `on_key`, and a press or a move over the things it can land on. The
//! order these are tried in is what the app does, so each test sets up two
//! things that want the event and checks that the first took it and the
//! other was left as it was.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use std::time::Duration;

use ecad_core::board_text::BoardText;
use ecad_core::checks::Fix;
use ecad_core::draft::{BoardDraft, DraftItem, PadKind};
use ecad_core::model::LabelField;
use ecad_core::{blocks, Track, Via, Zone};
use gpui::{Entity, Keystroke, TestAppContext, VisualTestContext};

use super::draft::DraftTool;
use super::edit_tests::{board_in, board_of, crossed, on_sheet, routed, G1, R1, R2};
use super::*;
use crate::route_choice::{RouteChoice, Until};

type Cx = VisualTestContext;

// ---- Setting up ----

/// A window on `drawing`, with nothing over the canvas but its bars.
fn window(drawing: Drawing, cx: &mut TestAppContext) -> (Entity<SheetView>, &mut Cx) {
    let (view, cx) = cx.add_window_view(|_, cx| SheetView::new(drawing, "input".into(), None, cx));
    view.update(cx, |view, _| {
        view.panels.show_as_saved(false, Activity::Library, false);
        view.panels.dock_all();
        view.mini_toolbar.hide();
        // A library already read, so nothing goes looking for one.
        view.library.entries = Some(Vec::new());
        view.routing.test_engine("topo");
        view.routing.test_push_aside(false);
        view.routing.test_lay_when_done(false);
        view.viewport.fits = false;
        view.viewport.restore_centre = None;
        view.viewport.zoom = 10.0;
    });
    (view, cx)
}

/// A window on the board of `drawing`.
fn board(drawing: Drawing, cx: &mut TestAppContext) -> (Entity<SheetView>, &mut Cx) {
    let page = drawing.board_page_index().unwrap();
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| {
        view.page_index = page;
        view.in_pcb = true;
        view.ensure_board_footprints();
    });
    (view, cx)
}

fn settle(cx: &mut Cx) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
}

fn key(view: &Entity<SheetView>, cx: &mut Cx, name: &'static str) {
    key_then(view, cx, name, |_| {});
}

/// Press `name`, and look at what it left before the window is drawn again.
fn key_then(
    view: &Entity<SheetView>,
    cx: &mut Cx,
    name: &'static str,
    look: impl FnOnce(&mut SheetView),
) {
    let event = KeyDownEvent {
        keystroke: Keystroke::parse(name).unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    view.update_in(cx, |view, window, cx| {
        view.on_key(&event, window, cx);
        look(view);
    });
}

/// The window point showing sheet point `sheet`, scrolled to the middle.
fn screen(view: &mut SheetView, sheet: Pt) -> Point<Pixels> {
    view.viewport.width = 1200.0;
    view.viewport.height = 800.0;
    view.viewport.sheet_h = view.drawing.sheet_size.1 as f32;
    view.viewport.zoom = 10.0;
    view.viewport.ox = 600.0 - sheet.x as f32 * 10.0;
    view.viewport.oy = 400.0 - (view.viewport.sheet_h - sheet.y as f32) * 10.0;
    let at = point(px(600.0), px(400.0));
    assert!(!view.in_chrome(at));
    at
}

fn down(at: Point<Pixels>) -> MouseDownEvent {
    MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    }
}

/// Press at sheet point `sheet`, as `change` says.
fn press(
    view: &Entity<SheetView>,
    cx: &mut Cx,
    sheet: Pt,
    change: impl FnOnce(&mut MouseDownEvent),
) {
    view.update_in(cx, |view, window, cx| {
        let mut event = down(screen(view, sheet));
        change(&mut event);
        view.on_mouse_down(&event, window, cx);
    });
}

fn left(view: &Entity<SheetView>, cx: &mut Cx, sheet: Pt) {
    press(view, cx, sheet, |_| {});
}

/// Press at board point `bp`.
fn on_board(view: &Entity<SheetView>, cx: &mut Cx, bp: Pt) {
    board_press(view, cx, bp, Modifiers::default());
}

fn board_press(view: &Entity<SheetView>, cx: &mut Cx, bp: Pt, modifiers: Modifiers) {
    view.update(cx, |view, cx| {
        view.viewport.zoom = 10.0;
        let sheet = on_sheet(view, bp);
        let event = MouseDownEvent {
            modifiers,
            ..down(Point::default())
        };
        view.board_mouse_down(sheet, &event, cx);
    });
}

/// The placement, track or via ids of the board shown.
fn placement(view: &SheetView, index: usize) -> Uuid {
    view.board_ref().unwrap().placements[index].id
}

fn only(id: Uuid) -> HashSet<Uuid> {
    HashSet::from([id])
}

/// [`crossed`] with a plain track through `points`, and its id.
fn with_track(points: &[Pt]) -> (Drawing, Uuid) {
    let mut drawing = crossed();
    let track = Track::new(CopperLayer::Top, 0.25, points.to_vec());
    let id = track.id;
    board_in(&mut drawing).tracks.push(track);
    (drawing, id)
}

/// Between R1's pads, where a press is on the footprint and on no pad.
const BODY: Pt = Pt::new(5.0, 5.0);

fn across_body() -> [Pt; 2] {
    [Pt::new(2.0, 5.0), Pt::new(8.0, 5.0)]
}

fn suggest(view: &Entity<SheetView>, cx: &mut Cx) {
    view.update(cx, |view, cx| view.start_suggest(cx));
    settle(cx);
    view.update(cx, |view, _| assert!(view.routing.suggesting().is_some()));
}

fn candidates(view: &Entity<SheetView>, cx: &mut Cx) {
    view.update(cx, |view, cx| {
        view.start_candidates_of(view.wanted_connections(), cx);
    });
    settle(cx);
    view.update(cx, |view, _| assert!(view.candidates_listed()));
}

/// An Improve run come to its end, with a better board to keep.
fn improved(view: &Entity<SheetView>, cx: &mut Cx) {
    view.update(cx, |view, cx| {
        *view.routing.test_choice() = RouteChoice {
            until: Until::Improve,
            pins: true,
            ..RouteChoice::default()
        };
        view.start_route(cx);
    });
    settle(cx);
    view.update(cx, |view, _| assert!(view.improve_ready()));
}

/// A stroke being typed into the title.
fn editing(view: &Entity<SheetView>, cx: &mut Cx) {
    view.update(cx, |view, cx| {
        view.start_title_edit(TitleField::Title, cx);
        *view.typing.text_mut().unwrap() = TextEdit::new("typed");
    });
}

fn title(view: &SheetView) -> String {
    let block = view.drawing.title_block.as_ref();
    block.map_or(String::new(), |b| TitleField::Title.value(b).to_string())
}

/// A part with details, for choosing its footprint or part.
fn a_part(view: &SheetView) -> Uuid {
    let mut parts = view.drawing.pages.iter().flat_map(|page| &page.parts);
    parts.find(|p| p.info.is_some()).unwrap().id
}

fn widen(view: &mut SheetView, track: Uuid) {
    let fix = Fix::WidenTrack { track, width: 0.7 };
    view.design_check.test_offer("widen", fix);
}

fn track_width(view: &SheetView) -> f64 {
    view.board_ref().unwrap().tracks[0].width
}

// ---- Esc and Return ----

#[gpui::test]
fn escape_puts_the_menu_away_before_the_command_palette(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    view.update_in(cx, |view, window, cx| {
        view.toggle_command_palette(window, cx);
        view.menus.open_button();
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.menus.button_rows().is_none() && view.command_palette.is_some());
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| assert!(view.command_palette.is_none()));
}

#[gpui::test]
fn the_command_palette_takes_keys_before_the_examples_and_typing(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    view.update_in(cx, |view, window, cx| {
        view.toggle_command_palette(window, cx);
        view.start_title_edit(TitleField::Title, cx);
        view.examples = Some(examples_picker::ExamplesPicker::new());
        // Nothing matches, so Return runs nothing.
        view.command_palette.as_mut().unwrap().edit = TextEdit::new("zzzzqqq");
    });
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert!(view.typing.is_on() && view.examples.is_some());
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.command_palette.is_none());
        assert!(view.typing.is_on() && view.examples.is_some());
    });
}

#[gpui::test]
fn the_examples_take_keys_before_typing(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    editing(&view, cx);
    view.update(cx, |view, _| {
        let mut picker = examples_picker::ExamplesPicker::new();
        picker.edit = TextEdit::new("zzzzqqq");
        view.examples = Some(picker);
    });
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert!(view.typing.is_on() && view.examples.is_some());
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.examples.is_none() && view.typing.is_on());
    });
}

#[gpui::test]
fn a_footprint_or_part_choice_takes_keys_before_placing_and_typing(cx: &mut TestAppContext) {
    for part_choice in [false, true] {
        let (view, cx) = window(crossed(), cx);
        view.update_in(cx, |view, window, cx| {
            let part = a_part(view);
            if part_choice {
                view.start_part_choice(part, cx);
            } else {
                view.start_footprint_choice(vec![part], None, window, cx);
            }
            view.hand.take_up(Tool::Place {
                kind: PrimitiveKind::Rectangle,
                shown: false,
            });
        });
        let chosen = |view: &SheetView| {
            view.library.footprint_choice.is_some() || view.library.part_choice.is_some()
        };
        view.update(cx, |view, _| assert!(chosen(view)));
        key(&view, cx, "escape");
        view.update(cx, |view, _| {
            assert!(!chosen(view) && view.hand.tool().placing().is_some());
        });
        // Return saves a choice ahead of the typing.
        editing(&view, cx);
        view.update_in(cx, |view, window, cx| {
            let typed = view.typing.take_edit().unwrap();
            let part = a_part(view);
            if part_choice {
                view.start_part_choice(part, cx);
            } else {
                view.start_footprint_choice(vec![part], None, window, cx);
            }
            view.typing.begin(typed.target, typed.buffer);
        });
        key_then(&view, cx, "enter", |view| {
            if part_choice {
                // With nothing picked Return saves nothing, and goes no further.
                assert!(chosen(view) && view.typing.is_on());
                assert_eq!(title(view), "");
            } else {
                assert!(!chosen(view));
            }
        });
    }
}

#[gpui::test]
fn the_library_search_takes_keys_before_a_choice_placing_and_typing(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    view.update_in(cx, |view, window, cx| {
        let part = a_part(view);
        view.start_footprint_choice(vec![part], None, window, cx);
        view.library.search = None;
        view.toggle_library_search(window, cx);
        view.hand.take_up(Tool::Place {
            kind: PrimitiveKind::Rectangle,
            shown: false,
        });
    });
    view.update(cx, |view, _| assert!(view.library_search_focused()));
    // Return leaves the box, and nothing else.
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert!(!view.library_search_focused() && view.library.search.is_some());
        assert!(view.library.footprint_choice.is_some() && view.hand.tool().placing().is_some());
        view.library.search.as_mut().unwrap().focused = true;
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.library.search.is_none());
        assert!(view.library.footprint_choice.is_some() && view.hand.tool().placing().is_some());
    });
}

#[gpui::test]
fn escape_puts_away_the_shape_being_placed_before_the_typing(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    editing(&view, cx);
    view.update(cx, |view, _| {
        view.hand.take_up(Tool::Place {
            kind: PrimitiveKind::Rectangle,
            shown: false,
        });
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.hand.tool().placing().is_none() && view.typing.is_on());
    });
}

#[gpui::test]
fn typing_takes_escape_and_return_before_a_fix_offered(cx: &mut TestAppContext) {
    let (drawing, track) = with_track(&across_body());
    let (view, cx) = board(drawing, cx);
    for name in ["escape", "enter"] {
        editing(&view, cx);
        view.update(cx, |view, _| widen(view, track));
        key_then(&view, cx, name, |view| {
            assert!(!view.typing.is_on());
            // Return's own edit is a change, which drops the fix unmade.
            assert_eq!(view.design_check.offers_fix(), name == "escape");
            assert_eq!(track_width(view), 0.25);
            assert_eq!(title(view), if name == "enter" { "typed" } else { "" });
        });
    }
}

#[gpui::test]
fn a_fix_offered_takes_escape_and_return_before_a_tool(cx: &mut TestAppContext) {
    let (drawing, track) = with_track(&across_body());
    let (view, cx) = board(drawing, cx);
    view.update(cx, |view, _| {
        view.hand.take_up(Tool::BoardText { cursor: None });
        view.pcb.select(only(track));
        widen(view, track);
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(!view.design_check.offers_fix() && view.hand.tool().is_board_text());
        assert_eq!(*view.pcb.selection(), only(track));
        widen(view, track);
    });
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert!(!view.design_check.offers_fix());
        assert_eq!(track_width(view), 0.7);
    });
}

#[gpui::test]
fn escape_leaves_the_text_tool_before_the_selection(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let id = view.update(cx, |view, cx| {
        view.toggle_board_text_tool(cx);
        let id = placement(view, R1);
        view.pcb.select(only(id));
        view.routing.arm_sketch();
        id
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(!view.hand.tool().is_board_text() && view.routing.sketch().is_some());
        assert_eq!(*view.pcb.selection(), only(id));
    });
}

#[gpui::test]
fn escape_works_a_drawing_tool_before_a_stroke_armed(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    // An outline: first its corners, then the tool.
    view.update(cx, |view, cx| {
        view.toggle_keepout_tool(cx);
        view.hand.outline_mut().unwrap().points = vec![BODY, G1];
        view.routing.arm_sketch();
    });
    key(&view, cx, "backspace");
    view.update(cx, |view, _| {
        assert_eq!(view.hand.outline_mut().unwrap().points, [BODY]);
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.hand.outline_mut().unwrap().points.is_empty());
        assert!(view.routing.sketch().is_some());
    });
    key(&view, cx, "escape");
    view.update(cx, |view, cx| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert!(view.routing.sketch().is_some());
        view.set_draft_tool(Some(DraftTool::Shape(PrimitiveKind::Line)), cx);
        view.hand.draft_mut().unwrap().points = vec![BODY];
        view.routing.arm_sketch();
    });
    // A footprint's shape: the same.
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.hand.tool().draft().is_some() && view.routing.sketch().is_some());
        assert!(view.hand.draft_mut().unwrap().points.is_empty());
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.hand.tool().draft().is_none() && view.routing.sketch().is_some());
    });
}

#[gpui::test]
fn escape_puts_a_stroke_away_before_the_candidates(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    candidates(&view, cx);
    view.update(cx, |view, _| view.routing.arm_sketch());
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.routing.sketch().is_none() && view.candidates_listed());
    });
}

#[gpui::test]
fn escape_puts_the_candidates_away_before_improve(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    candidates(&view, cx);
    let list = view.update(cx, |view, _| view.routing.take_candidates());
    improved(&view, cx);
    view.update(cx, |view, _| view.routing.list_candidates(list.unwrap()));
    view.update(cx, |view, _| assert!(view.candidates_listed()));
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.routing.candidates().is_none() && view.routing.improving().is_some());
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| assert!(view.routing.improving().is_none()));
}

#[gpui::test]
fn return_and_escape_go_to_improve_before_suggestions(cx: &mut TestAppContext) {
    for name in ["escape", "enter"] {
        let (view, cx) = board(crossed(), cx);
        suggest(&view, cx);
        let shown = view.update(cx, |view, _| view.routing.take_suggestions());
        improved(&view, cx);
        view.update(cx, |view, _| view.routing.suggest(shown.unwrap()));
        key_then(&view, cx, name, |view| {
            assert!(view.routing.improving().is_none());
            assert!(view.routing.suggesting().is_some());
            let laid = !view.board_ref().unwrap().tracks.is_empty();
            assert_eq!(laid, name == "enter", "Return keeps the better board");
        });
    }
}

#[gpui::test]
fn return_and_escape_go_to_suggestions_before_the_picked_connections(cx: &mut TestAppContext) {
    for name in ["escape", "enter"] {
        let (view, cx) = board(crossed(), cx);
        suggest(&view, cx);
        view.update(cx, |view, _| {
            let first = view.derived().connections.list[0].clone();
            view.routing
                .pick_connections(&[connections_panel::picked(&first)], false);
            view.pcb.select(only(placement(view, R1)));
        });
        key_then(&view, cx, name, |view| {
            assert!(view.routing.suggesting().is_none());
            assert_eq!(view.routing.picked_connections().len(), 1);
            assert_eq!(view.pcb.selection().len(), 1);
            let tracks = view.board_ref().unwrap().tracks.len();
            assert_eq!(tracks > 0, name == "enter", "Return lays them all");
        });
    }
}

#[gpui::test]
fn escape_lets_go_of_connections_before_the_route_tool(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    view.update(cx, |view, _| {
        let first = view.derived().connections.list[0].clone();
        view.routing
            .pick_connections(&[connections_panel::picked(&first)], false);
        view.hand.take_up(Tool::Route(Stroke::default()));
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.routing.picked_connections().is_empty() && view.hand.tool().is_route());
    });
}

#[gpui::test]
fn the_route_tool_takes_escape_and_return_before_routing_cards_and_selection(
    cx: &mut TestAppContext,
) {
    let (view, cx) = board(crossed(), cx);
    suggest(&view, cx);
    let id = view.update(cx, |view, _| {
        view.hand.take_up(Tool::Route(Stroke::default()));
        view.routing.route_on(CopperLayer::Top);
        view.begin_route(G1);
        view.hand.route_mut().unwrap().points = vec![G1, Pt::new(5.0, 8.0)];
        let id = placement(view, R2);
        view.pcb.select(only(id));
        id
    });
    key_then(&view, cx, "enter", |view| {
        assert_eq!(view.board_ref().unwrap().tracks.len(), 1, "the route drawn");
    });
    // The board changed, so ask for suggestions again.
    suggest(&view, cx);
    view.update(cx, |view, _| {
        view.hand.take_up(Tool::Route(Stroke::default()));
        view.hand.route_mut().unwrap().points = vec![G1];
        view.pcb.select(only(id));
    });
    key_then(&view, cx, "escape", |view| {
        assert!(view.hand.tool().is_route() && view.hand.tool().route_points().is_empty());
        assert!(view.routing.suggesting().is_some());
    });
    key_then(&view, cx, "escape", |view| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert!(view.routing.suggesting().is_some());
        assert_eq!(*view.pcb.selection(), only(id));
    });
}

#[gpui::test]
fn escape_puts_the_via_tool_away_before_the_selection(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let id = view.update(cx, |view, cx| {
        view.toggle_via_tool(cx);
        let id = placement(view, R1);
        view.pcb.select(only(id));
        id
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert_eq!(*view.pcb.selection(), only(id));
    });
}

#[gpui::test]
fn escape_lets_go_of_the_board_before_the_sheet(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let part = view.update(cx, |view, cx| {
        view.set_wire_mode(true, cx);
        view.hand.wire_mut().unwrap().points = vec![Pt::ORIGIN];
        view.pcb.select(only(placement(view, R1)));
        let part = view.drawing.pages[view.page_index]
            .parts
            .first()
            .map(|p| p.id);
        view.schematic.select(part.into_iter().collect());
        view.schematic.selection().clone()
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.pcb.selection().is_empty() && view.hand.tool().is_wire());
        assert_eq!(*view.schematic.selection(), part);
        assert_eq!(view.hand.wire_mut().unwrap().points.len(), 1);
    });
}

#[gpui::test]
fn escape_unwinds_the_wire_tool_before_the_sheets_selection(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(Pt::new(50.0, 50.0))]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, cx| {
        view.set_wire_mode(true, cx);
        view.hand.wire_mut().unwrap().points = vec![Pt::ORIGIN];
        view.schematic.select(only(ids[0]));
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.hand.tool().is_wire() && view.hand.wire_mut().unwrap().points.is_empty());
        assert_eq!(*view.schematic.selection(), only(ids[0]));
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert_eq!(*view.schematic.selection(), only(ids[0]));
        view.hand.take_up(Tool::NoConnect);
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert_eq!(*view.schematic.selection(), only(ids[0]));
    });
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.schematic.selection().is_empty() && view.viewport.fits);
    });
}

#[gpui::test]
fn return_finishes_a_wire_and_otherwise_does_nothing(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(Pt::new(50.0, 50.0))]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| view.schematic.select(only(ids[0])));
    key(&view, cx, "enter");
    view.update(cx, |view, cx| {
        assert_eq!(
            (view.schematic.selection().len(), view.history.undo.len()),
            (1, 0)
        );
        view.set_wire_mode(true, cx);
        view.hand.wire_mut().unwrap().points = vec![Pt::new(0.0, 0.0), Pt::new(20.0, 0.0)];
    });
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert_eq!(view.drawing.pages[0].parts.len(), 2);
    });
}

// ---- A press on the board ----

#[gpui::test]
fn a_stroke_armed_takes_the_press_before_anything(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    suggest(&view, cx);
    view.update(cx, |view, _| view.routing.arm_sketch());
    on_board(&view, cx, G1);
    view.update(cx, |view, _| {
        assert!(view.routing.sketch().unwrap().drawing);
        assert!(view.pcb.selection().is_empty());
        assert!(view.board_ref().unwrap().tracks.is_empty());
    });
}

#[gpui::test]
fn the_turn_handle_is_over_copper_unless_shift_is_held(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let (id, handle) = view.update(cx, |view, _| {
        view.viewport.zoom = 10.0;
        let id = placement(view, R2);
        view.pcb.select(only(id));
        (id, view.turn_handle().unwrap().at)
    });
    let track = view.update(cx, |view, _| {
        let ends = [handle - Pt::new(1.0, 0.0), handle + Pt::new(1.0, 0.0)];
        let track = Track::new(CopperLayer::Top, 0.25, ends.to_vec());
        let made = track.id;
        view.board_mut().unwrap().tracks.push(track);
        made
    });
    on_board(&view, cx, handle);
    view.update(cx, |view, _| {
        assert!(matches!(view.pcb.drag(), BoardDrag::Turn { .. }));
        assert_eq!(*view.pcb.selection(), only(id));
        view.pcb.end_drag();
    });
    board_press(&view, cx, handle, Modifiers::shift());
    view.update(cx, |view, _| {
        assert!(!matches!(view.pcb.drag(), BoardDrag::Turn { .. }));
        assert_eq!(*view.pcb.selection(), HashSet::from([id, track]));
    });
}

#[gpui::test]
fn a_suggestions_ghost_is_laid_before_what_is_under_it(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    suggest(&view, cx);
    view.update(cx, |view, _| {
        view.viewport.zoom = 10.0;
        assert!(view.suggestion_at(G1).is_some() && view.board_pad_at(G1).is_some());
    });
    on_board(&view, cx, G1);
    view.update(cx, |view, _| {
        assert!(!view.board_ref().unwrap().tracks.is_empty());
        assert!(view.pcb.selection().is_empty());
        assert!(!view.pcb.is_dragging());
    });
}

/// A point along a routed track that's on no pad.
fn on_route(view: &mut SheetView) -> (Uuid, Pt) {
    view.viewport.zoom = 10.0;
    let tracks = view.board_ref().unwrap().tracks.clone();
    tracks
        .iter()
        .flat_map(|t| {
            t.points
                .windows(2)
                .map(move |w| (t.id, (w[0] + w[1]) * 0.5))
        })
        .find(|&(id, at)| view.board_pad_at(at).is_none() && view.board_copper_at(at) == Some(id))
        .unwrap()
}

#[gpui::test]
fn a_laid_route_is_dragged_before_a_piece_of_the_selected_track(cx: &mut TestAppContext) {
    let (view, cx) = board(routed(), cx);
    let (track, at) = view.update(cx, |view, _| on_route(view));
    view.update(cx, |view, _| view.pcb.select(only(track)));
    on_board(&view, cx, at);
    view.update(cx, |view, _| {
        assert!(matches!(view.pcb.drag(), BoardDrag::Nudge { .. }));
        assert_eq!(*view.pcb.selection(), only(track));
        assert!(view.pcb.track_piece().is_none());
        view.pcb.end_drag();
        view.pcb.deselect();
        view.pcb.forget_press();
    });
    // Shift leaves the route where it is and only selects.
    board_press(&view, cx, at, Modifiers::shift());
    view.update(cx, |view, _| {
        assert!(!view.pcb.is_dragging());
        assert_eq!(*view.pcb.selection(), only(track));
    });
}

#[gpui::test]
fn a_pad_is_picked_before_the_route_on_it(cx: &mut TestAppContext) {
    let (view, cx) = board(routed(), cx);
    on_board(&view, cx, G1);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(matches!(view.pcb.drag(), BoardDrag::Move { .. }));
        assert!(view.pcb.pad().is_some());
    });
}

#[gpui::test]
fn the_selected_tracks_piece_or_corner_is_over_the_footprint(cx: &mut TestAppContext) {
    let [a, b] = across_body();
    let (drawing, track) = with_track(&[a, b]);
    let (view, cx) = board(drawing, cx);
    for (at, corner) in [(BODY, false), (b, true)] {
        view.update(cx, |view, _| {
            view.pcb.select(only(track));
            view.pcb.forget_press();
            view.pcb.end_drag();
        });
        on_board(&view, cx, at);
        view.update(cx, |view, _| {
            match view.pcb.drag() {
                BoardDrag::TrackCorner { index, .. } => assert!(corner && index == 1),
                BoardDrag::TrackPiece { index, .. } => assert!(!corner && index == 0),
                _ => panic!("no track drag at {at:?}"),
            }
            assert_eq!(*view.pcb.selection(), only(track));
        });
    }
}

#[gpui::test]
fn the_picked_pours_corner_is_over_a_footprint(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let mut zone = Zone::new("GND", CopperLayer::Top);
    zone.outline = vec![BODY, Pt::new(12.0, 5.0), Pt::new(12.0, 9.0)];
    let id = zone.id;
    board_in(&mut drawing).zones.push(zone);
    let (view, cx) = board(drawing, cx);
    view.update(cx, |view, _| view.pcb.pick_pour(id));
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert!(matches!(
            view.pcb.drag(),
            BoardDrag::PourCorner { index: 0, .. }
        ));
        assert!(view.pcb.selection().is_empty());
        view.pcb.unpick_areas();
        view.pcb.forget_press();
    });
    // Not picked, its corner is no different.
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
    });
}

#[gpui::test]
fn the_selected_outlines_corner_is_over_a_footprint(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let corner = board_of(&drawing).outline[0];
    board_in(&mut drawing).placements[R1].offset = corner;
    let (view, cx) = board(drawing, cx);
    view.update(cx, |view, _| view.pcb.select_outline());
    on_board(&view, cx, corner);
    view.update(cx, |view, _| {
        assert!(matches!(
            view.pcb.drag(),
            BoardDrag::Corner { index: 0, .. }
        ));
        assert!(view.pcb.outline_selected() && view.pcb.selection().is_empty());
        view.pcb.deselect_outline();
        view.pcb.forget_press();
    });
    on_board(&view, cx, corner);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(!view.pcb.outline_selected());
    });
}

#[gpui::test]
fn a_draft_is_picked_before_a_text_and_both_before_copper(cx: &mut TestAppContext) {
    let (mut drawing, track) = with_track(&across_body());
    let draft = BoardDraft {
        id: Uuid::new_v4(),
        item: DraftItem::Pad(PadKind::Smd.pad(BODY, 1)),
    };
    let text = BoardText::new("HH", BODY);
    let (draft_id, text_id) = (draft.id, text.id);
    let board_data = board_in(&mut drawing);
    board_data.drafts.push(draft);
    board_data.texts.push(text);
    let (view, cx) = board(drawing, cx);
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(draft_id));
        view.board_mut().unwrap().drafts.clear();
        view.pcb.deselect();
        view.pcb.forget_press();
    });
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(text_id));
        assert!(!view.pcb.selection().contains(&track));
    });
}

#[gpui::test]
fn copper_is_over_a_footprint_except_on_its_pads(cx: &mut TestAppContext) {
    let (drawing, track) = with_track(&across_body());
    let (view, cx) = board(drawing, cx);
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(track));
        assert!(!view.pcb.is_dragging());
    });
    let (drawing, _) = with_track(&[Pt::new(2.0, G1.y), Pt::new(8.0, G1.y)]);
    let (view, cx) = board(drawing, &mut cx.cx);
    on_board(&view, cx, G1);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
    });
}

#[gpui::test]
fn a_via_over_a_footprint_is_picked_and_ready_to_drag(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let via = Via {
        id: Uuid::new_v4(),
        at: BODY,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    let id = via.id;
    board_in(&mut drawing).vias.push(via);
    let (view, cx) = board(drawing, cx);
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(id));
        assert!(matches!(view.pcb.drag(), BoardDrag::Via { .. }));
        view.pcb.deselect();
        view.pcb.forget_press();
        view.pcb.end_drag();
    });
    // With Shift it's only added.
    board_press(&view, cx, BODY, Modifiers::shift());
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(id));
        assert!(!view.pcb.is_dragging());
    });
}

#[gpui::test]
fn the_edge_gives_way_to_copper_and_footprints(cx: &mut TestAppContext) {
    let outline = board_of(&crossed()).outline.clone();
    let edge = (outline[0] + outline[1]) * 0.5;
    let (view, cx) = board(crossed(), cx);
    on_board(&view, cx, edge);
    view.update(cx, |view, _| {
        assert!(view.pcb.outline_selected() && !view.pcb.is_dragging());
    });
    let mut drawing = crossed();
    board_in(&mut drawing).placements[R1].offset = edge;
    let (view, cx) = board(drawing, &mut cx.cx);
    on_board(&view, cx, edge);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(!view.pcb.outline_selected());
    });
    let along = (outline[1] - outline[0]) * 0.1;
    let (drawing, track) = with_track(&[edge - along, edge + along]);
    let (view, cx) = board(drawing, &mut cx.cx);
    on_board(&view, cx, edge);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(track));
        assert!(!view.pcb.outline_selected());
    });
}

#[gpui::test]
fn bare_board_starts_a_box_and_off_it_moves_the_board(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    view.update(cx, |view, _| view.pcb.select(only(placement(view, R1))));
    on_board(&view, cx, Pt::new(10.0, 2.0));
    view.update(cx, |view, _| {
        assert!(matches!(view.pcb.drag(), BoardDrag::Band { .. }));
        assert!(view.pcb.selection().is_empty());
        view.pcb.end_drag();
    });
    on_board(&view, cx, Pt::new(-4.0, -4.0));
    view.update(cx, |view, _| {
        assert!(matches!(view.pcb.drag(), BoardDrag::AreaMove { .. }));
    });
}

// ---- A press on the canvas ----

fn line(kind: PrimitiveKind, points: &[(f64, f64)]) -> Primitive {
    Primitive::new(kind, points.iter().map(|&(x, y)| Pt::new(x, y)).collect())
}

/// A square round `at`.
fn square(at: Pt) -> Primitive {
    line(
        PrimitiveKind::Rectangle,
        &[(at.x - 8.0, at.y - 8.0), (at.x + 8.0, at.y + 8.0)],
    )
}

fn boxed(at: Pt) -> Part {
    let mut body = square(at);
    body.filled = true;
    Part::new(vec![body], None)
}

/// A sheet of `parts`, and their ids.
fn sheet(parts: Vec<Part>) -> (Drawing, Vec<Uuid>) {
    let ids = parts.iter().map(|p| p.id).collect();
    let page = Page {
        name: "1".into(),
        parts,
        ..Page::default()
    };
    let drawing = Drawing {
        pages: vec![page],
        ..Drawing::default()
    };
    (drawing, ids)
}

const HERE: Pt = Pt::new(50.0, 50.0);

/// A box with a pin whose end is at [`HERE`] and a name label at `label`.
fn pinned(label: Pt) -> Part {
    let pin = line(PrimitiveKind::Pin, &[(HERE.x, HERE.y)]);
    let mut name = Primitive::new(PrimitiveKind::Text, vec![label]);
    name.field = Some(LabelField::Reference);
    name.text = "R1".into();
    Part::new(vec![square(Pt::new(HERE.x - 8.0, HERE.y)), pin, name], None)
}

const AWAY: Pt = Pt::new(100.0, 100.0);

#[gpui::test]
fn a_pin_end_starts_a_wire_before_a_label_or_part_is_moved(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![pinned(HERE)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::PinWire { .. }));
        assert!(view.schematic.selection().is_empty());
        view.schematic.end_drag();
    });
    // Shift toggles the part instead.
    press(&view, cx, HERE, |e| e.modifiers = Modifiers::shift());
    view.update(cx, |view, _| {
        assert_eq!(*view.schematic.selection(), only(ids[0]));
        assert!(!view.schematic.is_dragging());
    });
}

#[gpui::test]
fn a_selected_shapes_handle_is_over_its_pin_end(cx: &mut TestAppContext) {
    let pin = line(PrimitiveKind::Pin, &[(HERE.x, HERE.y)]);
    let (drawing, ids) = sheet(vec![Part::new(vec![pin], None)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| view.schematic.select(only(ids[0])));
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::Control { .. }));
    });
}

#[gpui::test]
fn a_label_is_dragged_before_its_part(cx: &mut TestAppContext) {
    let label = Pt::new(HERE.x - 8.0, HERE.y);
    let (drawing, ids) = sheet(vec![pinned(label)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, label);
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::Label { item: 2, .. }));
        assert_eq!(*view.schematic.selection(), only(ids[0]));
    });
}

#[gpui::test]
fn a_part_is_moved_and_a_lone_wire_dragged_by_the_segment(cx: &mut TestAppContext) {
    let wire = line(PrimitiveKind::Wire, &[(30.0, 50.0), (70.0, 50.0)]);
    let (drawing, ids) = sheet(vec![Part::new(vec![wire], None), boxed(AWAY)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, AWAY);
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::Move { .. }));
        assert_eq!(*view.schematic.selection(), only(ids[1]));
    });
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::Segment { .. }));
        assert_eq!(*view.schematic.selection(), only(ids[0]));
        assert!(view.schematic.net_pick().is_some());
    });
}

#[gpui::test]
fn a_part_is_over_the_title_block_and_the_bare_sheet_starts_a_box(cx: &mut TestAppContext) {
    let (mut drawing, _) = sheet(Vec::new());
    let (view, cx) = window(drawing.clone(), cx);
    let cell = view.update(cx, |view, _| {
        let size = view.drawing.sheet_size;
        let (w, h) = (size.0, size.1);
        let mut cells =
            (0..w as usize).flat_map(|x| (0..h as usize).map(move |y| Pt::new(x as f64, y as f64)));
        cells
            .find(|&p| matches!(view.title_block_hit(p), Some(TitleField::Title)))
            .unwrap()
    });
    left(&view, cx, cell);
    view.update(cx, |view, _| {
        assert!(view.typing.is_on() && !view.schematic.is_dragging());
        view.typing.drop_edit();
    });
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::Band { .. }));
    });
    let part = boxed(cell);
    let id = part.id;
    drawing.pages[0].parts.push(part);
    let (view, cx) = window(drawing, &mut cx.cx);
    left(&view, cx, cell);
    view.update(cx, |view, _| {
        assert_eq!(*view.schematic.selection(), only(id));
        assert!(!view.typing.is_on());
    });
}

#[gpui::test]
fn a_double_click_names_a_free_pins_net_before_any_drag(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![pinned(HERE)]);
    let (view, cx) = window(drawing, cx);
    press(&view, cx, HERE, |e| e.click_count = 2);
    view.update(cx, |view, _| {
        assert!(view.typing.is_on() && !view.schematic.is_dragging());
        assert_eq!(*view.schematic.selection(), only(ids[0]));
        assert!(view.panels.properties_shown());
    });
}

#[gpui::test]
fn a_double_click_on_a_label_types_in_it_before_dragging_it(cx: &mut TestAppContext) {
    let label = Pt::new(HERE.x - 8.0, HERE.y);
    let (drawing, ids) = sheet(vec![pinned(label)]);
    let (view, cx) = window(drawing, cx);
    press(&view, cx, label, |e| e.click_count = 2);
    view.update(cx, |view, _| {
        assert!(view.typing.is_on() && !view.schematic.is_dragging());
        assert_eq!(*view.schematic.selection(), only(ids[0]));
    });
}

#[gpui::test]
fn a_folded_blocks_box_is_taken_before_what_is_in_it(cx: &mut TestAppContext) {
    let (mut drawing, ids) = sheet(vec![boxed(HERE), boxed(Pt::new(80.0, 50.0))]);
    let all: HashSet<Uuid> = ids.iter().copied().collect();
    let block = blocks::make(&mut drawing, 0, &all, "Pair").unwrap();
    let copy = blocks::copies(&drawing, block)[0].0;
    assert!(blocks::set_folded(&mut drawing, block, copy, true));
    let (view, cx) = window(drawing, cx);
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert_eq!(view.schematic.selection().len(), 2, "the whole copy");
    });
}

#[gpui::test]
fn pan_mode_and_the_middle_button_move_the_view_over_a_part(cx: &mut TestAppContext) {
    let (drawing, _) = sheet(vec![pinned(HERE)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| view.hand.toggle_pan());
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(
            matches!(view.schematic.drag(), Drag::Pan { .. })
                && view.schematic.selection().is_empty()
        );
        view.hand.toggle_pan();
        view.schematic.end_drag();
    });
    press(&view, cx, HERE, |e| e.button = MouseButton::Middle);
    view.update(cx, |view, _| {
        assert!(
            matches!(view.schematic.drag(), Drag::Pan { .. })
                && view.schematic.selection().is_empty()
        );
    });
}

#[gpui::test]
fn the_tool_in_hand_takes_a_press_on_a_part(cx: &mut TestAppContext) {
    let (drawing, _) = sheet(vec![pinned(HERE)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, cx| view.set_wire_mode(true, cx));
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert_eq!(view.hand.wire_mut().unwrap().points.len(), 1);
        assert!(view.schematic.selection().is_empty() && !view.schematic.is_dragging());
        view.hand.take_up(Tool::NoConnect);
    });
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert_eq!(
            view.drawing.pages[0].parts[0].items[1].no_connect,
            Some(true)
        );
        assert!(view.schematic.selection().is_empty() && !view.schematic.is_dragging());
        view.hand.take_up(Tool::Place {
            kind: PrimitiveKind::Rectangle,
            shown: true,
        });
        // Even ahead of Pan.
        view.hand.pan_with_tool();
    });
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert_eq!(view.drawing.pages[0].parts.len(), 2);
        assert!(!view.schematic.is_dragging());
    });
}

#[gpui::test]
fn a_board_tool_takes_a_press_on_a_footprint(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let at = view.update(cx, |view, cx| {
        view.toggle_via_tool(cx);
        on_sheet(view, BODY)
    });
    left(&view, cx, at);
    view.update(cx, |view, _| {
        assert_eq!(view.board_ref().unwrap().vias.len(), 1);
        assert!(view.pcb.selection().is_empty());
        view.hand.take_up(Tool::Select);
        view.pcb.deselect();
        view.board_mut().unwrap().vias.clear();
    });
    left(&view, cx, at);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
    });
}

#[gpui::test]
fn a_press_off_the_board_lets_the_boards_selection_go(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    view.update(cx, |view, _| view.pcb.select(only(placement(view, R1))));
    left(&view, cx, Pt::new(-40.0, -40.0));
    view.update(cx, |view, _| {
        assert!(view.pcb.selection().is_empty() && !view.in_pcb);
    });
}

#[gpui::test]
fn the_typing_box_takes_a_press_before_the_part_under_it(cx: &mut TestAppContext) {
    let (drawing, _) = sheet(Vec::new());
    let (view, cx) = window(drawing, cx);
    editing(&view, cx);
    view.update_in(cx, |view, window, cx| {
        screen(view, HERE);
        let overlay = view.edit_overlay().unwrap();
        let mut part = boxed(view.model_at(point(px(overlay.x + 2.0), px(overlay.y + 2.0))));
        part.items[0].line_width = 1.0;
        view.page_mut().unwrap().parts.push(part);
        let inside = down(point(px(overlay.x + 2.0), px(overlay.y + 2.0)));
        view.on_mouse_down(&inside, window, cx);
        assert!(view.typing.is_on() && view.typing.is_selecting());
        assert!(view.schematic.selection().is_empty() && !view.schematic.is_dragging());
    });
    // A press elsewhere keeps what was typed, then does its own work.
    left(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(!view.typing.is_on());
        assert_eq!(title(view), "typed");
        assert!(matches!(view.schematic.drag(), Drag::Band { .. }));
    });
}

#[gpui::test]
fn a_press_on_the_chrome_does_nothing_to_the_canvas(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(HERE)]);
    let (view, cx) = window(drawing, cx);
    editing(&view, cx);
    view.update_in(cx, |view, window, cx| {
        screen(view, HERE);
        view.schematic.select(only(ids[0]));
        view.menus.open_popup(ToolbarPopup::Colour);
        view.library.search = Some(library_search::LibrarySearch {
            edit: TextEdit::default(),
            focused: true,
        });
        view.on_mouse_down(&down(point(px(600.0), px(2.0))), window, cx);
        // Menus close and the search box lets go all the same.
        assert!(view.menus.popup().is_none() && !view.library_search_focused());
        assert!(view.typing.is_on());
        assert_eq!(*view.schematic.selection(), only(ids[0]));
    });
}

// ---- A move ----

fn moved(view: &Entity<SheetView>, cx: &mut Cx, sheet: Pt) {
    view.update_in(cx, |view, window, cx| {
        let position = screen(view, sheet);
        let event = MouseMoveEvent {
            position,
            ..Default::default()
        };
        view.on_mouse_move(&event, window, cx);
    });
}

#[gpui::test]
fn a_move_goes_to_the_board_tool_before_the_hover(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let at = view.update(cx, |view, cx| {
        view.toggle_via_tool(cx);
        on_sheet(view, BODY)
    });
    moved(&view, cx, at);
    view.update(cx, |view, _| {
        assert!(matches!(view.hand.tool(), Tool::Via { cursor: Some(_) }));
        assert!(view.pcb.hover().is_none() && view.schematic.hover().is_none());
        view.hand.take_up(Tool::Select);
    });
    moved(&view, cx, at);
    view.update(cx, |view, _| {
        assert_eq!(view.pcb.hover(), Some(placement(view, R1)));
        assert!(view.schematic.hover().is_none());
    });
}

#[gpui::test]
fn a_move_over_the_sheet_lights_what_is_there_or_carries_a_wire(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(HERE)]);
    let (view, cx) = window(drawing, cx);
    moved(&view, cx, HERE);
    view.update(cx, |view, cx| {
        assert_eq!(view.schematic.hover(), Some(ids[0]));
        view.set_wire_mode(true, cx);
        view.schematic.point_at(None);
    });
    moved(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert!(view.schematic.hover().is_none());
        assert!(view.hand.wire_mut().unwrap().cursor.is_some());
    });
}

#[gpui::test]
fn a_move_over_the_chrome_drops_the_hover_unless_dragging(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(HERE)]);
    let (view, cx) = window(drawing, cx);
    view.update_in(cx, |view, window, cx| {
        screen(view, HERE);
        view.schematic.point_at(Some(ids[0]));
        let event = MouseMoveEvent {
            position: point(px(600.0), px(2.0)),
            ..Default::default()
        };
        view.on_mouse_move(&event, window, cx);
        assert!(view.schematic.hover().is_none());
        let (ox, oy) = (view.viewport.ox, view.viewport.oy);
        view.schematic.begin_drag(Drag::Pan {
            start: (600.0, 400.0),
            ox,
            oy,
        });
        view.on_mouse_move(&event, window, cx);
        assert_eq!(view.viewport.oy, oy - 398.0);
    });
}

#[gpui::test]
fn a_drag_on_the_board_carries_on_off_it(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    on_board(&view, cx, BODY);
    let off = view.update(cx, |view, _| on_sheet(view, Pt::new(-6.0, -6.0)));
    moved(&view, cx, off);
    view.update(cx, |view, _| {
        assert!(matches!(
            view.pcb.drag(),
            BoardDrag::Move { recorded: true, .. }
        ));
        assert!(view.schematic.hover().is_none());
    });
}
