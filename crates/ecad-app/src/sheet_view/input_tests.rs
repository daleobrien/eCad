//! Who takes an event, on GPUI's test platform: keys through `on_key`, and a
//! press or a move over the things it can land on, or with one held. The
//! order these are tried in is what the app does, so each test sets up two
//! things that want the event and checks that the first took it and the
//! other was left as it was.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use std::time::Duration;

use ecad_core::board_text::BoardText;
use ecad_core::checks::Fix;
use ecad_core::draft::{BoardDraft, DraftItem, PadKind};
use ecad_core::edge_edit::{EdgeField, EdgeId, EdgePart};
use ecad_core::model::LabelField;
use ecad_core::{blocks, Corner, Cutout, Keepout, Track, Via, Zone};
use gpui::{Entity, Keystroke, TestAppContext, VisualTestContext};

use super::draft::DraftTool;
use super::edit_tests::{board_in, board_of, crossed, on_sheet, routed, G1, G2, R1, R2};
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
    let event = pressed(Keystroke::parse(name).unwrap());
    view.update_in(cx, |view, window, cx| {
        view.on_key(&event, window, cx);
        look(view);
    });
}

/// Press `name` with the platform's command key held: ⌘, or Ctrl.
fn command_key(view: &Entity<SheetView>, cx: &mut Cx, name: &'static str) {
    let mut keystroke = Keystroke::parse(name).unwrap();
    view.update_in(cx, |view, window, cx| {
        let mac = cx.platform_info().is_mac();
        keystroke.modifiers.platform = mac;
        keystroke.modifiers.control = !mac;
        view.on_key(&pressed(keystroke), window, cx);
    });
}

fn pressed(keystroke: Keystroke) -> KeyDownEvent {
    KeyDownEvent {
        keystroke,
        is_held: false,
        prefer_character_input: false,
    }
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
            // Return's own edit is a change, and this fix is no problem's.
            assert_eq!(view.design_check.offers_fix(), name == "escape");
            assert_eq!(track_width(view), 0.25);
            assert_eq!(title(view), if name == "enter" { "typed" } else { "" });
        });
    }
}

/// A chip whose supply pin wants a capacitor it hasn't got.
fn wanting_a_capacitor() -> Drawing {
    use ecad_core::{knowledge, pin_net};
    let names = [(1, "VDD".to_string()), (2, "GND".to_string())];
    let mut items = vec![square(HERE)];
    for (i, (number, name)) in names.iter().enumerate() {
        let at = Pt::new(HERE.x + 20.0, HERE.y - 5.0 * i as f64);
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
        pin.text = name.clone();
        pin.number = *number;
        items.push(pin);
    }
    let info = PartInfo {
        prefix: "U".into(),
        index: Some(1),
        facts: vec![knowledge::parse("100nF on VDD", &names).unwrap()],
        ..PartInfo::default()
    };
    let (mut drawing, ids) = sheet(vec![Part::new(items, Some(info))]);
    for (item, net) in [(1, "+3V3"), (2, "GND")] {
        let style = pin_net::label_style(&drawing, net);
        pin_net::connect_pin(&mut drawing.pages[0], ids[0], item, net, style);
    }
    drawing
}

#[gpui::test]
fn a_fix_shown_outlasts_typing_that_leaves_its_problem(cx: &mut TestAppContext) {
    let (view, cx) = window(wanting_a_capacitor(), cx);
    let parts = |view: &SheetView| view.drawing.pages[0].parts.len();
    let (key_of_it, were) = view.update(cx, |view, cx| {
        let report = view.check_report();
        let wants = |i: &&ecad_core::checks::Issue| matches!(i.fix, Some(Fix::AddParts { .. }));
        let issue = report.open.iter().find(wants).expect("a missing capacitor");
        view.show_issue(&issue.place, &issue.key, issue.fix.as_ref(), cx);
        (issue.key.clone(), parts(view))
    });
    editing(&view, cx);
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert_eq!((title(view).as_str(), parts(view)), ("typed", were));
        assert!(view.design_check.offers_fix_for(&key_of_it) && view.fix_ghosts().is_some());
    });
    // Waived by what's typed, the problem's gone and its fix with it.
    let before = view.update(cx, |view, cx| {
        let before = view.drawing.clone();
        view.start_waive(key_of_it.clone(), cx);
        *view.typing.text_mut().unwrap() = TextEdit::new("on the module");
        before
    });
    key(&view, cx, "enter");
    view.update(cx, |view, cx| {
        assert!(view.drawing.waiver(&key_of_it).is_some());
        assert!(!view.design_check.offers_fix());
        // Any other change still puts it away.
        view.drawing = before;
        let report = view.check_report();
        let issue = report.open.iter().find(|i| i.key == key_of_it).unwrap();
        view.show_issue(&issue.place, &key_of_it, issue.fix.as_ref(), cx);
        view.push_undo();
        assert!(!view.design_check.offers_fix());
        view.show_issue(&issue.place, &key_of_it, issue.fix.as_ref(), cx);
    });
    // The next Return adds it.
    key(&view, cx, "enter");
    view.update(cx, |view, _| {
        assert!(parts(view) > were && !view.design_check.offers_fix());
    });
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

// ---- Other keys ----

#[gpui::test]
fn command_leaves_a_fix_the_candidates_and_improve_alone(cx: &mut TestAppContext) {
    let (drawing, track) = with_track(&across_body());
    let (view, cx) = board(drawing, cx);
    for name in ["escape", "enter"] {
        view.update(cx, |view, _| {
            view.hand.take_up(Tool::BoardText { cursor: None });
            widen(view, track);
        });
        command_key(&view, cx, name);
        view.update(cx, |view, _| {
            assert!(view.design_check.offers_fix());
            assert_eq!(track_width(view), 0.25);
            // Esc goes on to the tool.
            assert_eq!(view.hand.tool().is_board_text(), name == "enter");
        });
    }
    // The ghosts of the candidate shown have no such exception.
    let (view, cx) = board(crossed(), &mut cx.cx);
    candidates(&view, cx);
    view.update(cx, |view, _| {
        assert!(view.routing.suggesting().is_some());
    });
    command_key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert!(view.candidates_listed() && view.routing.suggesting().is_none());
    });
    let (view, cx) = board(crossed(), &mut cx.cx);
    improved(&view, cx);
    for name in ["enter", "escape"] {
        command_key(&view, cx, name);
        view.update(cx, |view, _| {
            assert!(view.improve_ready());
            assert!(view.board_ref().unwrap().tracks.is_empty());
        });
    }
}

#[gpui::test]
fn up_and_down_step_the_candidates_before_nudging(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    candidates(&view, cx);
    let at = |view: &SheetView| view.board_ref().unwrap().placements[R1].offset;
    let was = view.update(cx, |view, _| {
        view.pcb.select(only(placement(view, R1)));
        at(view)
    });
    for name in ["down", "up"] {
        key(&view, cx, name);
        view.update(cx, |view, _| {
            assert!(view.candidates_listed() && view.routing.suggesting().is_some());
            assert_eq!(at(view), was);
        });
    }
    // Left isn't the candidates'.
    key(&view, cx, "left");
    view.update(cx, |view, _| {
        assert_eq!(at(view), was - Pt::new(0.5, 0.0));
        assert!(!view.candidates_listed());
    });
    key(&view, cx, "up");
    view.update(cx, |view, _| {
        assert_eq!(at(view), was + Pt::new(-0.5, 0.5));
    });
}

#[gpui::test]
fn tab_goes_between_fields_and_otherwise_types(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    editing(&view, cx);
    let on = |view: &SheetView, field| {
        view.typing
            .edit()
            .is_some_and(|e| e.target == EditTarget::TitleField(field))
    };
    view.update_in(cx, |view, window, cx| {
        let mut press = |view: &mut SheetView, name: &'static str| {
            let event = pressed(Keystroke::parse(name).unwrap());
            view.on_key(&event, window, cx);
        };
        // With nowhere else to go it stays.
        view.clear_tab_stops();
        press(view, "tab");
        assert!(on(view, TitleField::Title) && title(view).is_empty());
        for field in [TitleField::Title, TitleField::Author, TitleField::Company] {
            view.tab_stop(EditTarget::TitleField(field), move |view, cx| {
                view.start_title_edit(field, cx);
            });
        }
        press(view, "tab");
        assert!(on(view, TitleField::Author));
        assert_eq!(title(view), "typed");
        press(view, "shift-tab");
        assert!(on(view, TitleField::Title));
        press(view, "shift-tab");
        assert!(on(view, TitleField::Company));
    });
    command_key(&view, cx, "tab");
    view.update(cx, |view, _| assert!(on(view, TitleField::Company)));
}

#[gpui::test]
fn the_library_search_shortcut_is_over_the_typing(cx: &mut TestAppContext) {
    let (view, cx) = window(crossed(), cx);
    editing(&view, cx);
    command_key(&view, cx, "alt-f");
    view.update(cx, |view, _| {
        assert!(view.library_search_focused() && !view.typing.is_on());
        assert_eq!(title(view), "typed");
    });
    // And over the box itself, which it closes.
    command_key(&view, cx, "alt-f");
    view.update(cx, |view, _| assert!(view.library.search.is_none()));
}

/// The Route tool in hand on the top, from G1 to a corner at (5, 8).
fn routing(view: &Entity<SheetView>, cx: &mut Cx) {
    view.update(cx, |view, _| {
        view.hand.take_up(Tool::Route(Stroke::default()));
        view.routing.route_on(CopperLayer::Top);
        view.begin_route(G1);
        view.hand.route_mut().unwrap().points = vec![G1, CORNER];
        // Selected, so a key let past would work on it.
        view.pcb.select(only(placement(view, R2)));
    });
}

const CORNER: Pt = Pt::new(5.0, 8.0);

#[gpui::test]
fn the_route_tool_takes_its_letters(cx: &mut TestAppContext) {
    for name in ["l", "v"] {
        let (view, cx) = board(crossed(), cx);
        routing(&view, cx);
        command_key(&view, cx, "l");
        view.update(cx, |view, _| {
            assert_eq!(view.hand.tool().route_points(), [G1, CORNER]);
        });
        key(&view, cx, name);
        view.update(cx, |view, _| {
            let board = view.board_ref().unwrap();
            assert_eq!((board.tracks.len(), board.vias.len()), (1, 1));
            assert_eq!(board.vias[0].at, CORNER);
            assert_eq!(view.routing.layer(), CopperLayer::Bottom);
            assert_eq!(view.hand.tool().route_points(), [CORNER]);
        });
    }
    let (view, cx) = board(crossed(), cx);
    routing(&view, cx);
    command_key(&view, cx, "w");
    view.update(cx, |view, _| assert!(view.hand.tool().is_route()));
    key(&view, cx, "w");
    view.update(cx, |view, _| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert!(view.board_ref().unwrap().tracks.is_empty());
    });
}

#[gpui::test]
fn the_route_tool_takes_backspace_before_the_selection(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    routing(&view, cx);
    view.update(cx, |view, _| {
        view.hand.route_mut().unwrap().cursor = Some(BODY);
    });
    key(&view, cx, "backspace");
    view.update(cx, |view, _| {
        assert_eq!(view.hand.tool().route_points(), [G1]);
        assert_eq!(view.hand.tool().route_cursor(), Some(BODY));
    });
    for _ in 0..2 {
        key(&view, cx, "delete");
        view.update(cx, |view, _| {
            assert!(view.hand.tool().is_route() && view.hand.tool().route_points().is_empty());
            assert!(view.hand.tool().route_cursor().is_none());
            assert_eq!(view.board_ref().unwrap().placements.len(), 2);
        });
    }
}

#[gpui::test]
fn tab_lays_the_rest_of_the_route(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    routing(&view, cx);
    view.update(cx, |view, _| {
        let line = view.hand.route_mut().unwrap();
        line.points = vec![G1];
        line.cursor = Some(G2);
    });
    key(&view, cx, "tab");
    settle(cx);
    view.update(cx, |view, _| {
        assert!(!view.board_ref().unwrap().tracks.is_empty());
        assert!(view.hand.tool().is_route() && view.hand.tool().route_points().is_empty());
    });
}

#[gpui::test]
fn page_up_and_down_change_the_layer_on_the_board(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let layer = |view: &Entity<SheetView>, cx: &mut Cx| view.update(cx, |v, _| v.routing.layer());
    view.update(cx, |view, _| view.routing.route_on(CopperLayer::Top));
    command_key(&view, cx, "pagedown");
    assert_eq!(layer(&view, cx), CopperLayer::Top);
    key(&view, cx, "pagedown");
    assert_eq!(layer(&view, cx), CopperLayer::Bottom);
    key(&view, cx, "pageup");
    assert_eq!(layer(&view, cx), CopperLayer::Top);
    // Off the board they do nothing.
    view.update(cx, |view, _| view.in_pcb = false);
    key(&view, cx, "pagedown");
    assert_eq!(layer(&view, cx), CopperLayer::Top);
    // With a route going it carries on by a via.
    view.update(cx, |view, _| view.in_pcb = true);
    routing(&view, cx);
    key(&view, cx, "pagedown");
    view.update(cx, |view, _| {
        assert_eq!(view.board_ref().unwrap().vias.len(), 1);
        assert_eq!(view.hand.tool().route_points(), [CORNER]);
    });
}

#[gpui::test]
fn v_is_the_via_tool_only_on_the_board(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    key(&view, cx, "v");
    view.update(cx, |view, _| assert!(view.hand.tool().is_via()));
    key(&view, cx, "v");
    view.update(cx, |view, _| {
        assert_eq!(*view.hand.tool(), Tool::Select);
        view.in_pcb = false;
    });
    key(&view, cx, "v");
    view.update(cx, |view, _| {
        assert_eq!(*view.hand.tool(), Tool::Select);
    });
}

#[gpui::test]
fn the_boards_selection_takes_keys_before_the_sheets(cx: &mut TestAppContext) {
    let (drawing, track) = with_track(&[Pt::new(2.0, 2.0), Pt::new(8.0, 2.0)]);
    let (view, cx) = board(drawing, cx);
    let (id, sheet) = view.update(cx, |view, _| {
        let part = boxed(AWAY);
        let id = part.id;
        view.page_mut().unwrap().parts.push(part);
        view.schematic.select(only(id));
        view.pcb.select(only(placement(view, R1)));
        (id, view.drawing.pages[view.page_index].parts.clone())
    });
    let r1 = |view: &SheetView| view.board_ref().unwrap().placements[R1].clone();
    let was = view.update(cx, |view, _| r1(view));
    for (name, d) in [
        ("left", Pt::new(-0.5, 0.0)),
        ("right", Pt::new(0.5, 0.0)),
        ("alt-up", Pt::new(0.0, 0.1)),
        ("alt-down", Pt::new(0.0, -0.1)),
    ] {
        let before = view.update(cx, |view, _| r1(view).offset);
        key(&view, cx, name);
        view.update(cx, |view, _| {
            assert!((r1(view).offset - before).distance(d) < 1e-9, "{name}");
        });
    }
    key(&view, cx, "r");
    view.update(cx, |view, _| assert_ne!(r1(view).rotation, was.rotation));
    key(&view, cx, "f");
    view.update(cx, |view, _| assert_ne!(r1(view).side, was.side));
    let flipped = view.update(cx, |view, _| r1(view));
    // ⌘ goes past all but Delete.
    command_key(&view, cx, "left");
    view.update(cx, |view, _| {
        assert_eq!(r1(view).offset, flipped.offset);
        assert_eq!(*view.schematic.selection(), only(id));
        assert_eq!(view.drawing.pages[view.page_index].parts, sheet);
        view.pcb.select(only(track));
    });
    key(&view, cx, "delete");
    view.update(cx, |view, _| {
        assert!(view.board_ref().unwrap().tracks.is_empty());
        assert_eq!(view.drawing.pages[view.page_index].parts, sheet);
    });
}

#[gpui::test]
fn the_sheets_keys_work_on_what_is_selected(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(HERE), boxed(AWAY)]);
    let (view, cx) = window(drawing, cx);
    let at = |view: &SheetView| view.drawing.pages[0].parts[0].items[0].points[0];
    let was = view.update(cx, |view, _| at(view));
    // With nothing selected an arrow isn't even an undo step.
    key(&view, cx, "right");
    view.update(cx, |view, _| {
        assert!(at(view) == was && view.history.undo.is_empty());
        view.schematic.select(only(ids[0]));
    });
    key(&view, cx, "right");
    key(&view, cx, "alt-down");
    view.update(cx, |view, _| {
        assert_eq!(at(view), was + Pt::new(GRID_PITCH, -1.0));
        assert_eq!(view.history.undo.len(), 2);
    });
    command_key(&view, cx, "right");
    view.update(cx, |view, _| assert_eq!(view.history.undo.len(), 2));
    key(&view, cx, "l");
    view.update(cx, |view, _| {
        assert!(!view.drawing.pages[0].parts[0].items[0].filled);
    });
    for (name, kind) in [("w", PrimitiveKind::Wire), ("b", PrimitiveKind::Bus)] {
        key(&view, cx, name);
        view.update(cx, |view, _| assert!(view.hand.tool().lays(kind)));
    }
    // Delete takes back a corner, and only with no wire in hand the part.
    view.update(cx, |view, _| {
        let line = view.hand.wire_mut().unwrap();
        *line = Stroke {
            points: vec![HERE, AWAY],
            cursor: Some(AWAY),
        };
        view.schematic.select(only(ids[0]));
    });
    key(&view, cx, "backspace");
    view.update(cx, |view, _| {
        let line = view.hand.wire_mut().unwrap();
        assert_eq!((line.points.as_slice(), line.cursor), (&[HERE][..], None));
    });
    key(&view, cx, "b");
    view.update(cx, |view, _| view.schematic.select(only(ids[0])));
    key(&view, cx, "backspace");
    view.update(cx, |view, _| {
        let left: Vec<Uuid> = view.drawing.pages[0].parts.iter().map(|p| p.id).collect();
        assert_eq!(left, [ids[1]]);
    });
    command_key(&view, cx, "a");
    view.update(cx, |view, _| {
        assert_eq!(*view.schematic.selection(), only(ids[1]));
    });
}

/// Where the pin of [`pinned`] is now.
fn pin_end(view: &SheetView, id: Uuid) -> Pt {
    let mut parts = view.drawing.pages[0].parts.iter();
    parts.find(|p| p.id == id).unwrap().items[1].points[0]
}

/// The ends of the only wire on the sheet.
fn wire_ends(view: &SheetView) -> [Pt; 2] {
    let parts = view.drawing.pages[0].parts.iter();
    let mut wires = parts.filter(|p| p.items[0].kind == PrimitiveKind::Wire);
    let points = &wires.next().expect("a wire").items[0].points;
    assert!(wires.next().is_none(), "one wire");
    [points[0], points[points.len() - 1]]
}

#[gpui::test]
fn an_arrow_brings_the_wires_along_as_one_undo_step(cx: &mut TestAppContext) {
    let far = Pt::new(HERE.x + 40.0, HERE.y);
    let wire = line(PrimitiveKind::Wire, &[(HERE.x, HERE.y), (far.x, far.y)]);
    let parts = vec![pinned(Pt::new(30.0, 70.0)), Part::new(vec![wire], None)];
    let (drawing, ids) = sheet(parts);
    let (view, cx) = window(drawing, cx);
    let was = view.update(cx, |view, _| {
        view.schematic.select(only(ids[0]));
        view.drawing.clone()
    });
    let mut at = HERE;
    let moves = [("up", GRID_PITCH), ("alt-up", 1.0), ("down", -GRID_PITCH)];
    for (i, (name, dy)) in moves.into_iter().enumerate() {
        key(&view, cx, name);
        at.y += dy;
        view.update(cx, |view, _| {
            assert!(pin_end(view, ids[0]).distance(at) < 1e-9, "{name}");
            let [a, b] = wire_ends(view);
            assert!(a.distance(at) < 1e-9 && b.distance(far) < 1e-9, "{name}");
            assert_eq!(view.history.undo.len(), i + 1);
            assert_eq!(*view.schematic.selection(), only(ids[0]));
        });
    }
    view.update(cx, |view, _| {
        for _ in moves {
            view.undo();
        }
        assert!(view.drawing == was);
    });
}

#[gpui::test]
fn an_arrow_pulls_touching_pins_apart_and_lays_a_wire(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![pinned(AWAY), pinned(AWAY)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| {
        // So far out that a drag let go here would snap back.
        view.viewport.zoom = 1.0;
        view.schematic.select(only(ids[0]));
    });
    key(&view, cx, "alt-right");
    let to = HERE + Pt::new(1.0, 0.0);
    view.update(cx, |view, _| {
        assert!(pin_end(view, ids[0]).distance(to) < 1e-9);
        let [a, b] = wire_ends(view);
        assert!(a.distance(HERE) < 1e-9 && b.distance(to) < 1e-9);
    });
}

#[gpui::test]
fn an_arrow_leaves_a_drag_alone(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(HERE)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, HERE);
    key(&view, cx, "right");
    view.update(cx, |view, _| {
        assert!(matches!(view.schematic.drag(), Drag::Move { .. }));
        assert_eq!(*view.schematic.selection(), only(ids[0]));
        assert!(view.history.undo.is_empty());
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
    view.update(cx, |view, _| view.pcb.select_edge(EdgeId::Outline));
    on_board(&view, cx, corner);
    view.update(cx, |view, _| {
        assert!(matches!(
            view.pcb.drag(),
            BoardDrag::Corner { index: 0, .. }
        ));
        assert!(view.pcb.edge() == Some(EdgeId::Outline) && view.pcb.selection().is_empty());
        view.pcb.deselect_edge();
        view.pcb.forget_press();
    });
    on_board(&view, cx, corner);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(view.pcb.edge().is_none());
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
        assert!(view.pcb.edge() == Some(EdgeId::Outline) && !view.pcb.is_dragging());
    });
    let mut drawing = crossed();
    board_in(&mut drawing).placements[R1].offset = edge;
    let (view, cx) = board(drawing, &mut cx.cx);
    on_board(&view, cx, edge);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(view.pcb.edge().is_none());
    });
    let along = (outline[1] - outline[0]) * 0.1;
    let (drawing, track) = with_track(&[edge - along, edge + along]);
    let (view, cx) = board(drawing, &mut cx.cx);
    on_board(&view, cx, edge);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(track));
        assert!(view.pcb.edge().is_none());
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

#[gpui::test]
fn the_picked_keepouts_corner_is_over_a_footprint(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let keepout = Keepout::new(vec![Pt::new(12.0, 9.0), BODY, Pt::new(12.0, 5.0)]);
    let id = keepout.id;
    board_in(&mut drawing).keepouts.push(keepout);
    let (view, cx) = board(drawing, cx);
    view.update(cx, |view, _| view.pcb.pick_keepout(id));
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert!(matches!(
            view.pcb.drag(),
            BoardDrag::PourCorner { index: 1, zone, .. } if zone == id
        ));
        assert!(view.pcb.selection().is_empty());
        assert_eq!(view.pcb.picked_keepout(), Some(id));
        view.pcb.end_drag();
        view.pcb.forget_press();
    });
    // Shift adds the footprint, and puts the keep-out down.
    board_press(&view, cx, BODY, Modifiers::shift());
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(view.pcb.picked_keepout().is_none());
    });
}

#[gpui::test]
fn a_via_on_the_selected_track_is_over_the_tracks_piece(cx: &mut TestAppContext) {
    let (mut drawing, track) = with_track(&across_body());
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
    view.update(cx, |view, _| view.pcb.select(only(track)));
    on_board(&view, cx, BODY);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(id));
        assert!(matches!(view.pcb.drag(), BoardDrag::Via { .. }));
        assert!(view.pcb.track_piece().is_none());
    });
}

#[gpui::test]
fn a_double_click_types_in_a_board_text_or_picks_a_footprint_alone(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let text = BoardText::new("HH", BODY);
    let id = text.id;
    board_in(&mut drawing).texts.push(text);
    let (view, cx) = board(drawing, cx);
    let (at, parts) = view.update(cx, |view, _| {
        let parts = HashSet::from([placement(view, R1), placement(view, R2)]);
        (on_sheet(view, BODY), parts)
    });
    // With Shift it's only added.
    press(&view, cx, at, |e| {
        e.click_count = 2;
        e.modifiers = Modifiers::shift();
    });
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(id));
        assert!(!view.typing.is_on() && !view.pcb.is_dragging());
        view.pcb.select(parts.clone());
        view.pcb.forget_press();
    });
    press(&view, cx, at, |e| e.click_count = 2);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(id));
        let field = ecad_core::board_text::BoardTextField::Words;
        let target = EditTarget::BoardText { id, field };
        assert!(view.typing.text_of(target).is_some() && !view.pcb.is_dragging());
        view.typing.drop_edit();
        view.board_mut().unwrap().texts.clear();
        view.pcb.select(parts);
        view.pcb.forget_press();
    });
    press(&view, cx, at, |e| e.click_count = 2);
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(placement(view, R1)));
        assert!(matches!(view.pcb.drag(), BoardDrag::Move { .. }));
    });
}

#[gpui::test]
fn shift_adds_and_takes_out_what_is_pressed(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let ids = view.update(cx, |view, _| [placement(view, R1), placement(view, R2)]);
    view.update(cx, |view, _| view.pcb.select(only(ids[1])));
    board_press(&view, cx, G1, Modifiers::shift());
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), HashSet::from(ids));
        // A footprint added can be dragged, with the rest.
        assert!(matches!(view.pcb.drag(), BoardDrag::Move { .. }));
        view.pcb.end_drag();
        view.pcb.forget_press();
    });
    board_press(&view, cx, G1, Modifiers::shift());
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(ids[1]));
        view.pcb.end_drag();
    });
    // On bare board what's selected stays, for the box to add to.
    board_press(&view, cx, Pt::new(10.0, 2.0), Modifiers::shift());
    view.update(cx, |view, _| {
        assert_eq!(*view.pcb.selection(), only(ids[1]));
        assert!(matches!(view.pcb.drag(), BoardDrag::Band { .. }));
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
fn each_board_tool_takes_the_press_on_a_footprint(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let at = view.update(cx, |view, _| on_sheet(view, BODY));
    let nothing_picked = |view: &SheetView| {
        assert!(view.pcb.selection().is_empty() && !view.pcb.is_dragging());
        assert!(!view.schematic.is_dragging());
    };
    view.update(cx, |view, _| {
        view.hand.take_up(Tool::Route(Stroke::default()));
    });
    left(&view, cx, at);
    view.update(cx, |view, cx| {
        assert_eq!(view.hand.tool().route_points(), [BODY]);
        nothing_picked(view);
        view.hand.put_down();
        view.toggle_keepout_tool(cx);
    });
    left(&view, cx, at);
    view.update(cx, |view, cx| {
        assert_eq!(view.hand.tool().outline().unwrap().points, [BODY]);
        nothing_picked(view);
        view.set_draft_tool(Some(DraftTool::Pad(PadKind::Smd)), cx);
    });
    left(&view, cx, at);
    view.update(cx, |view, cx| {
        assert_eq!(view.board_ref().unwrap().drafts.len(), 1);
        assert!(view.hand.tool().draft().is_some() && !view.pcb.is_dragging());
        view.pcb.deselect();
        view.toggle_board_text_tool(cx);
    });
    left(&view, cx, at);
    view.update(cx, |view, _| {
        assert_eq!(view.board_ref().unwrap().texts.len(), 1);
        assert!(view.typing.is_on() && !view.pcb.is_dragging());
        assert_eq!(view.board_ref().unwrap().placements.len(), 2);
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

fn lift(view: &Entity<SheetView>, cx: &mut Cx) {
    view.update(cx, |view, cx| view.on_mouse_up(cx));
}

/// The corners of item `item` of the first sheet's first part.
fn corners(view: &SheetView, item: usize) -> Vec<Pt> {
    view.drawing.pages[0].parts[0].items[item].points.clone()
}

#[gpui::test]
fn a_shape_being_placed_follows_and_the_move_goes_on(cx: &mut TestAppContext) {
    let (drawing, ids) = sheet(vec![boxed(HERE)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| {
        view.hand.take_up(Tool::Place {
            kind: PrimitiveKind::Rectangle,
            shown: false,
        });
    });
    moved(&view, cx, HERE);
    view.update_in(cx, |view, window, cx| {
        assert!(view.placing_preview().is_some());
        assert_eq!(view.schematic.hover(), Some(ids[0]));
        let over_the_bar = MouseMoveEvent {
            position: point(px(600.0), px(2.0)),
            ..Default::default()
        };
        view.on_mouse_move(&over_the_bar, window, cx);
        assert!(view.placing_preview().is_none() && view.hand.tool().placing().is_some());
        assert!(view.schematic.hover().is_none());
    });
}

#[gpui::test]
fn each_board_tool_takes_the_move(cx: &mut TestAppContext) {
    let (view, cx) = board(crossed(), cx);
    let at = view.update(cx, |view, _| on_sheet(view, BODY));
    let line = Stroke::default;
    let tool = DraftTool::Shape(PrimitiveKind::Line);
    for held in [
        Tool::Route(line()),
        Tool::Outline {
            of: Outlined::Pour,
            line: line(),
        },
        Tool::BoardText { cursor: None },
        Tool::Draft { tool, line: line() },
    ] {
        view.update(cx, |view, _| view.hand.take_up(held));
        moved(&view, cx, at);
        view.update(cx, |view, _| {
            let cursor = match view.hand.tool() {
                Tool::Route(line) | Tool::Outline { line, .. } | Tool::Draft { line, .. } => {
                    line.cursor
                }
                Tool::BoardText { cursor } => *cursor,
                _ => None,
            };
            assert_eq!(cursor, Some(BODY));
            assert!(view.pcb.hover().is_none() && view.schematic.hover().is_none());
        });
    }
}

#[gpui::test]
fn a_part_moves_by_the_grid_as_one_undo_step(cx: &mut TestAppContext) {
    let body = line(PrimitiveKind::Rectangle, &[(40.0, 40.0), (60.0, 60.0)]);
    let (drawing, _) = sheet(vec![Part::new(vec![body], None)]);
    let (view, cx) = window(drawing, cx);
    let was = view.update(cx, |view, _| corners(view, 0)[0]);
    left(&view, cx, HERE);
    moved(&view, cx, HERE);
    view.update(cx, |view, _| {
        let drag = view.schematic.drag();
        assert!(matches!(
            drag,
            Drag::Move {
                recorded: false,
                ..
            }
        ));
        assert!(view.history.undo.is_empty());
    });
    moved(&view, cx, HERE + Pt::new(21.0, 0.0));
    moved(&view, cx, HERE + Pt::new(29.0, 11.0));
    view.update(cx, |view, _| {
        let by = corners(view, 0)[0] - was;
        assert_eq!(by, Pt::new(3.0 * GRID_PITCH, GRID_PITCH));
        assert_eq!(view.history.undo.len(), 1);
    });
    lift(&view, cx);
    view.update(cx, |view, _| assert!(!view.schematic.is_dragging()));
}

#[gpui::test]
fn a_shapes_handle_is_dragged_by_the_grid(cx: &mut TestAppContext) {
    let wire = line(PrimitiveKind::Wire, &[(50.0, 50.0), (80.0, 50.0)]);
    let (drawing, ids) = sheet(vec![Part::new(vec![wire], None)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| view.schematic.select(only(ids[0])));
    left(&view, cx, HERE);
    moved(&view, cx, Pt::new(42.0, 61.0));
    moved(&view, cx, Pt::new(31.0, 69.0));
    view.update(cx, |view, _| {
        assert_eq!(corners(view, 0), [Pt::new(30.0, 70.0), Pt::new(80.0, 50.0)]);
        assert_eq!(view.history.undo.len(), 1);
    });
}

#[gpui::test]
fn a_label_is_dragged_by_the_millimetre(cx: &mut TestAppContext) {
    let label = Pt::new(HERE.x - 8.0, HERE.y);
    let (drawing, _) = sheet(vec![pinned(label)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, label);
    moved(&view, cx, label + Pt::new(3.2, 4.1));
    moved(&view, cx, label + Pt::new(5.2, -2.1));
    view.update(cx, |view, _| {
        assert_eq!(corners(view, 2), [label + Pt::new(5.0, -2.0)]);
        // The part stays.
        assert_eq!(corners(view, 1), [HERE]);
        assert_eq!(view.history.undo.len(), 1);
    });
}

#[gpui::test]
fn a_wires_segment_slides_once_it_is_a_step_away(cx: &mut TestAppContext) {
    let wire = line(
        PrimitiveKind::Wire,
        &[(20.0, 20.0), (20.0, 50.0), (80.0, 50.0), (80.0, 90.0)],
    );
    let (drawing, _) = sheet(vec![Part::new(vec![wire], None)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, HERE);
    moved(&view, cx, HERE + Pt::new(0.0, 4.0));
    view.update(cx, |view, _| assert!(view.history.undo.is_empty()));
    moved(&view, cx, HERE + Pt::new(0.0, 11.0));
    moved(&view, cx, HERE + Pt::new(0.0, 19.0));
    view.update(cx, |view, _| {
        let points = [(20.0, 20.0), (20.0, 70.0), (80.0, 70.0), (80.0, 90.0)];
        assert_eq!(corners(view, 0), points.map(|(x, y)| Pt::new(x, y)));
        assert_eq!(view.history.undo.len(), 1);
    });
}

#[gpui::test]
fn a_box_selects_what_it_touches_and_keeps_what_was(cx: &mut TestAppContext) {
    let far = Pt::new(200.0, 100.0);
    let (drawing, ids) = sheet(vec![boxed(HERE), boxed(AWAY), boxed(far)]);
    let (view, cx) = window(drawing, cx);
    view.update(cx, |view, _| view.schematic.select(only(ids[2])));
    press(&view, cx, Pt::new(30.0, 30.0), |e| {
        e.modifiers = Modifiers::shift();
    });
    moved(&view, cx, Pt::new(95.0, 95.0));
    view.update(cx, |view, _| {
        assert_eq!(view.schematic.selection().len(), 3);
    });
    moved(&view, cx, HERE);
    view.update(cx, |view, _| {
        assert_eq!(*view.schematic.selection(), HashSet::from([ids[0], ids[2]]));
        assert!(view.history.undo.is_empty());
    });
}

#[gpui::test]
fn a_wire_is_drawn_out_of_a_pin(cx: &mut TestAppContext) {
    let (drawing, _) = sheet(vec![pinned(AWAY)]);
    let (view, cx) = window(drawing, cx);
    left(&view, cx, HERE);
    moved(&view, cx, HERE + Pt::new(30.0, 0.0));
    view.update(cx, |view, _| {
        let Drag::PinWire { from, way } = view.schematic.drag() else {
            panic!("no wire");
        };
        assert_eq!(*from, HERE);
        assert_eq!(way.last(), Some(&(HERE + Pt::new(30.0, 0.0))));
        assert!(view.history.undo.is_empty());
    });
}

#[gpui::test]
fn each_drag_on_the_board_follows_the_pointer_as_one_undo_step(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let mut zone = Zone::new("GND", CopperLayer::Top);
    zone.outline = vec![BODY, Pt::new(12.0, 5.0), Pt::new(12.0, 9.0)];
    let id = zone.id;
    board_in(&mut drawing).zones.push(zone);
    let (view, cx) = board(drawing, cx);
    let (corner, origin, scale) = view.update(cx, |view, _| {
        view.pcb.pick_pour(id);
        let board = view.board_ref().unwrap();
        (board.outline[0], board.origin, board.scale)
    });
    let drag = |cx: &mut Cx, from: Pt, by: &[Pt]| {
        // Worked out first, as the board itself may move.
        let to: Vec<Pt> = view.update(cx, |view, _| {
            by.iter().map(|d| on_sheet(view, from + *d)).collect()
        });
        on_board(&view, cx, from);
        for to in to {
            moved(&view, cx, to);
        }
    };
    let steps = [Pt::new(1.1, 1.1), Pt::new(2.1, 1.1)];
    let end = Pt::new(2.0, 1.0);
    drag(cx, BODY, &steps);
    view.update(cx, |view, _| {
        assert_eq!(view.board_ref().unwrap().zones[0].outline[0], BODY + end);
        assert_eq!(view.history.undo.len(), 1);
        view.pcb.end_drag();
        view.pcb.unpick_areas();
        view.pcb.select_edge(EdgeId::Outline);
    });
    drag(cx, corner, &steps);
    view.update(cx, |view, _| {
        let outline = &view.board_ref().unwrap().outline;
        assert_eq!(outline[0], (corner + steps[1]).snapped(0.5));
        assert_eq!(view.history.undo.len(), 2);
        view.pcb.end_drag();
        view.pcb.deselect_edge();
    });
    // Off the board, the board itself: in the sheet's units.
    drag(cx, Pt::new(-4.0, -4.0), &steps);
    view.update(cx, |view, _| {
        let to = (origin + steps[1] * scale).snapped(0.5);
        assert!(view.board_ref().unwrap().origin.distance(to) < 1e-9);
        assert_eq!(view.history.undo.len(), 3);
    });
}

#[gpui::test]
fn a_box_on_the_board_selects_what_is_all_inside(cx: &mut TestAppContext) {
    let mut drawing = crossed();
    let text = BoardText::new("HH", Pt::new(10.0, 3.0));
    let text_id = text.id;
    board_in(&mut drawing).texts.push(text);
    let (view, cx) = board(drawing, cx);
    let from = Pt::new(1.0, 1.0);
    on_board(&view, cx, from);
    for (to, parts, with_text) in [
        (Pt::new(5.0, 9.0), 0, false),
        (Pt::new(12.0, 9.0), 1, true),
        (Pt::new(19.0, 9.0), 2, true),
    ] {
        let at = view.update(cx, |view, _| on_sheet(view, to));
        moved(&view, cx, at);
        view.update(cx, |view, _| {
            let picked = view.pcb.selection();
            assert_eq!(picked.contains(&text_id), with_text);
            assert_eq!(picked.len() - usize::from(with_text), parts);
            assert!(view.history.undo.is_empty());
        });
    }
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

/// A board 40 mm square with nothing on it, close enough to draw on.
fn bare(cx: &mut TestAppContext) -> (Entity<SheetView>, &mut Cx) {
    let mut drawing = crossed();
    let board_data = board_in(&mut drawing);
    board_data.placements.clear();
    board_data.outline = [(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)]
        .map(|(x, y)| Pt::new(x, y))
        .to_vec();
    board(drawing, cx)
}

/// Press at `from`, go to each of `to`, and let go.
fn stroke(view: &Entity<SheetView>, cx: &mut Cx, from: Pt, to: &[Pt]) {
    let at = view.update(cx, |view, _| {
        view.viewport.zoom = 10.0;
        on_sheet(view, from)
    });
    left(view, cx, at);
    for p in to {
        let at = view.update(cx, |view, _| on_sheet(view, *p));
        moved(view, cx, at);
    }
    lift(view, cx);
}

#[gpui::test]
fn a_cutout_is_drawn_by_its_corners_or_dragged_round(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    view.update(cx, |view, cx| view.toggle_cutout_tool(cx));
    let corners = [(5.0, 5.0), (12.0, 5.0), (12.0, 9.0), (5.0, 9.0)].map(|(x, y)| Pt::new(x, y));
    for p in corners {
        stroke(&view, cx, p, &[]);
    }
    view.update(cx, |view, _| {
        assert!(view.board_ref().unwrap().cutouts.is_empty());
    });
    stroke(&view, cx, corners[0], &[]);
    view.update(cx, |view, cx| {
        let cut = view.board_ref().unwrap().cutouts[0].clone();
        assert_eq!(cut.outline, corners);
        assert_eq!(view.pcb.edge(), Some(EdgeId::Cutout(cut.id)));
        assert_eq!(*view.hand.tool(), Tool::Select);
        assert_eq!(view.history.undo.len(), 1);
        view.toggle_cutout_tool(cx);
    });
    // Dragged from the middle, it's round.
    stroke(
        &view,
        cx,
        Pt::new(25.0, 25.0),
        &[Pt::new(26.0, 25.0), Pt::new(28.0, 25.0)],
    );
    view.update(cx, |view, _| {
        let round = &view.board_ref().unwrap().cutouts[1];
        assert_eq!(round.corners().len(), 2);
        assert!((round.keepout().bounds().w - 6.0).abs() < 0.05);
    });
}

#[gpui::test]
fn a_cutout_that_crosses_itself_is_not_made(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    view.update(cx, |view, cx| view.toggle_cutout_tool(cx));
    for (x, y) in [
        (5.0, 5.0),
        (12.0, 12.0),
        (12.0, 5.0),
        (5.0, 12.0),
        (5.0, 5.0),
    ] {
        stroke(&view, cx, Pt::new(x, y), &[]);
    }
    view.update(cx, |view, _| {
        assert!(view.board_ref().unwrap().cutouts.is_empty());
        // What's drawn is still there to change.
        assert_eq!(view.hand.tool().outline().unwrap().points.len(), 4);
        assert!(view.message_bar.message().is_some());
    });
}

#[gpui::test]
fn a_cutout_is_picked_dragged_reshaped_and_deleted(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    let corners = [(5.0, 5.0), (15.0, 5.0), (15.0, 15.0), (5.0, 15.0)];
    let cut = Cutout::new(corners.map(|(x, y)| Pt::new(x, y)).to_vec());
    let id = cut.id;
    view.update(cx, |view, _| {
        view.board_mut().unwrap().cutouts.push(cut);
    });
    let first = |view: &SheetView| view.board_ref().unwrap().cutouts[0].outline[0];
    // A drag from inside one that isn't picked is a box.
    stroke(&view, cx, Pt::new(10.0, 10.0), &[]);
    view.update(cx, |view, _| {
        assert_eq!(view.pcb.edge(), Some(EdgeId::Cutout(id)));
        view.pcb.forget_press();
    });
    stroke(
        &view,
        cx,
        Pt::new(10.0, 10.0),
        &[Pt::new(11.0, 10.0), Pt::new(13.0, 11.0)],
    );
    view.update(cx, |view, _| {
        assert_eq!(first(view), Pt::new(8.0, 6.0));
        assert_eq!(view.history.undo.len(), 1);
        view.pcb.forget_press();
    });
    stroke(
        &view,
        cx,
        Pt::new(8.0, 6.0),
        &[Pt::new(7.0, 6.0), Pt::new(6.0, 4.0)],
    );
    view.update(cx, |view, _| {
        assert_eq!(first(view), Pt::new(6.0, 4.0));
        assert_eq!(view.history.undo.len(), 2);
    });
    // Past a far side it would cross itself, and stays.
    stroke(&view, cx, Pt::new(6.0, 4.0), &[Pt::new(25.0, 12.0)]);
    view.update(cx, |view, _| {
        assert_eq!(first(view), Pt::new(6.0, 4.0));
        assert_eq!(view.pcb.edge(), Some(EdgeId::Cutout(id)));
    });
    // The corner first is put down, then the hole goes.
    key(&view, cx, "escape");
    key(&view, cx, "delete");
    view.update(cx, |view, _| {
        assert!(view.board_ref().unwrap().cutouts.is_empty());
        assert!(view.pcb.edge().is_none());
        assert_eq!(view.history.undo.len(), 3);
    });
}

#[gpui::test]
fn a_keepout_is_made_a_cutout(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    let corners = [(5.0, 5.0), (15.0, 5.0), (15.0, 15.0)];
    let keepout = Keepout::new(corners.map(|(x, y)| Pt::new(x, y)).to_vec());
    let id = keepout.id;
    view.update(cx, |view, cx| {
        view.board_mut().unwrap().keepouts.push(keepout);
        view.pcb.pick_keepout(id);
        view.cut_keepout(id, cx);
        let board = view.board_ref().unwrap();
        assert!(board.keepouts.is_empty() && board.cutout(id).is_some());
        assert_eq!(view.pcb.edge(), Some(EdgeId::Cutout(id)));
        assert!(view.pcb.picked_keepout().is_none());
    });
}

#[gpui::test]
fn corners_are_added_by_a_sides_middle_and_deleted(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    let outline = |view: &SheetView| view.board_ref().unwrap().outline.clone();
    let middle = Pt::new(20.0, 0.0);
    // Not picked, its middle is only its edge.
    stroke(&view, cx, middle, &[Pt::new(20.0, 5.0)]);
    view.update(cx, |view, _| {
        assert_eq!(outline(view).len(), 4);
        assert_eq!(view.pcb.edge(), Some(EdgeId::Outline));
        view.pcb.forget_press();
    });
    stroke(&view, cx, middle, &[Pt::new(20.0, 2.0), Pt::new(20.0, 5.0)]);
    view.update(cx, |view, _| {
        assert_eq!(outline(view)[1], Pt::new(20.0, 5.0));
        assert_eq!(outline(view).len(), 5);
        assert_eq!(view.history.undo.len(), 1);
        assert_eq!(view.pcb.edge_part(), Some(EdgePart::Corner(1)));
    });
    key(&view, cx, "delete");
    view.update(cx, |view, _| {
        assert_eq!(outline(view).len(), 4);
        assert_eq!(view.pcb.edge(), Some(EdgeId::Outline));
        assert_eq!(view.pcb.edge_part(), None);
        assert_eq!(view.history.undo.len(), 2);
    });
    // With no corner picked there's nothing of the outline to delete.
    key(&view, cx, "delete");
    for left in [3, 3] {
        // A click picks a corner; the last three stay.
        let at = view.update(cx, |view, _| outline(view)[0]);
        stroke(&view, cx, at, &[]);
        view.update(cx, |view, _| {
            assert_eq!(view.pcb.edge_part(), Some(EdgePart::Corner(0)))
        });
        key(&view, cx, "backspace");
        view.update(cx, |view, _| assert_eq!(outline(view).len(), left));
    }
    key(&view, cx, "escape");
    view.update(cx, |view, _| {
        assert_eq!(view.pcb.edge_part(), None);
        assert_eq!(view.pcb.edge(), Some(EdgeId::Outline));
    });
}

#[gpui::test]
fn a_corners_place_is_typed(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    let edge = EdgeId::Outline;
    let typed = |cx: &mut Cx, field: EdgeField, text: &str| {
        view.update(cx, |view, cx| {
            view.pcb.select_edge(edge);
            let target = EditTarget::Edge { edge, field };
            view.typing.begin(target, TextEdit::new(text.to_string()));
            view.commit_edit(cx);
            view.board_ref().unwrap().outline[2]
        })
    };
    assert_eq!(
        typed(cx, EdgeField::CornerX(2), "45.5"),
        Pt::new(45.5, 40.0)
    );
    // Past the first corner it would cross itself.
    assert_eq!(typed(cx, EdgeField::CornerX(2), "-30"), Pt::new(45.5, 40.0));
    view.update(cx, |view, _| {
        assert!(view.message_bar.message().is_some());
        assert_eq!(view.history.undo.len(), 1);
    });
}

#[gpui::test]
fn a_side_is_picked_bent_and_its_middle_drags_it(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    let at = Pt::new(12.0, 0.0);
    stroke(&view, cx, at, &[]);
    view.update(cx, |view, _| {
        assert_eq!(view.pcb.edge_part(), None);
    });
    // Clicked there again, it's the side.
    stroke(&view, cx, at, &[]);
    view.update(cx, |view, cx| {
        assert_eq!(view.pcb.edge_part(), Some(EdgePart::Side(0)));
        let field = EdgeField::Radius(0);
        let edge = EdgeId::Outline;
        let bent = |corners: &[Corner]| ecad_core::edge_curve::with_side_bent(corners, 0, true);
        assert!(view.change_edge(edge, cx, bent));
        view.typing.begin(
            EditTarget::Edge { edge, field },
            TextEdit::new("25".to_string()),
        );
        view.commit_edit(cx);
        // Less than half the side is too tight.
        view.typing.begin(
            EditTarget::Edge { edge, field },
            TextEdit::new("19".to_string()),
        );
        view.commit_edit(cx);
        let corners = view.board_ref().unwrap().corners();
        assert_eq!(field.value(&corners).unwrap(), "25");
        assert!(view.message_bar.message().is_some());
        assert_eq!(view.history.undo.len(), 2);
    });
    // Half of 40 mm across with a radius of 25 dips 10.
    let middle = Pt::new(20.0, -10.0);
    stroke(
        &view,
        cx,
        middle,
        &[Pt::new(20.0, -8.0), Pt::new(23.0, -5.0)],
    );
    view.update(cx, |view, _| {
        let corners = view.board_ref().unwrap().corners();
        assert_eq!(corners.len(), 4);
        assert!((corners[0].bend - 0.25).abs() < 1e-9);
        assert_eq!(view.history.undo.len(), 3);
        assert_eq!(view.pcb.edge_part(), Some(EdgePart::Side(0)));
    });
}

#[gpui::test]
fn rounded_corners_stay_round_when_the_board_is_resized(cx: &mut TestAppContext) {
    let (view, cx) = bare(cx);
    view.update(cx, |view, cx| {
        let (edge, field) = (EdgeId::Outline, EdgeField::RoundAll);
        view.typing.begin(
            EditTarget::Edge { edge, field },
            TextEdit::new("3".to_string()),
        );
        view.commit_edit(cx);
        assert!(view.resize_board(Some(60.0), None));
        let board = view.board_ref().unwrap();
        assert_eq!(field.value(&board.corners()).unwrap(), "3");
        assert!((board.outline_bounds().w - 60.0).abs() < 1e-6);
        // No narrower than its two corners.
        assert!(!view.resize_board(Some(5.0), None));
        assert!(view.message_bar.message().is_some());
    });
}
