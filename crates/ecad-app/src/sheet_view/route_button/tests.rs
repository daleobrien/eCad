//! What the Route button says, and the run it starts, for each choice.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use std::path::Path;
use std::time::Duration;

use gpui::{Entity, TestAppContext};

use super::*;
use ecad_core::rules::FabLimits;

/// Two parts, two connections that cross; the usual choices.
fn view(cx: &mut TestAppContext) -> Entity<SheetView> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ecad-core/tests/fixtures/kicad/crossed.kicad_pcb");
    let imported = ecad_core::kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    let view = cx.new(|cx| SheetView::new(drawing, "crossed".into(), None, cx));
    view.update(cx, |view, _| {
        view.routing.test_engine("topo");
        view.routing.test_lay_when_done(false);
        *view.routing.test_choice() = RouteChoice::default();
        view.ensure_board_footprints();
    });
    view
}

fn settle(cx: &mut TestAppContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(200));
    }
    cx.run_until_parked();
}

/// Route all of it and keep that.
fn route_all(view: &Entity<SheetView>, cx: &mut TestAppContext) {
    view.update(cx, |view, cx| {
        view.routing.test_choice().until = Until::Improve;
        view.start_route(cx);
    });
    settle(cx);
    view.update(cx, |view, cx| {
        view.keep_improved(cx);
        assert!(view.derived().connections.list.is_empty());
        view.routing.test_choice().until = Until::Route;
    });
}

#[gpui::test]
fn picking_a_connection_routes_only_it_and_open_lets_go(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, cx| {
        assert_eq!(view.route_what(), What::Open);
        assert_eq!(view.route_label().as_deref(), Some("Route 2"));
        let one = super::super::connections_panel::picked(&view.derived().connections.list[0]);
        view.routing.pick_connections(&[one], false);
        // As a click on its row does, which lights the pad it starts at.
        let from = view.derived().connections.list[0].from.clone();
        view.pcb.pick_pad(Some((from.placement, from.pad)));
        assert_eq!(view.route_what(), What::Selected);
        assert_eq!(view.route_label().as_deref(), Some("Route 1"));
        view.routing.test_choice().until = Until::Improve;
        view.routing.test_choice().pins = true;
        let scope = view.route_scope();
        assert_eq!(scope.wanted.as_ref().map(Vec::len), Some(1));
        assert_eq!(scope.routes, Some(HashSet::new()));
        assert!(!scope.swaps, "pins stay with Selected");
        view.start_route(cx);
    });
    settle(cx);
    view.update(cx, |view, cx| {
        view.keep_improved(cx);
        assert_eq!(view.derived().connections.list.len(), 1);
        // The one picked is routed, so what's left is open again, even with
        // more open on the net of the pad its row lit.
        let other = view.derived().connections.list[0].from.clone();
        view.pcb.pick_pad(Some((other.placement, other.pad)));
        assert_eq!(view.route_what(), What::Open);
        view.routing.test_choice().what = What::Selected;
        assert_eq!(view.route_label(), None);
        view.routing.test_choice().what = What::Selected;
        view.choose_what(What::Open, cx);
        assert!(view.routing.picked_connections().is_empty());
    });
}

#[gpui::test]
fn stopping_after_route_lists_the_ways_unless_routes_are_taken_up(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, cx| {
        view.start_route(cx);
        assert!(view.candidates_listed() && view.routing.improving().is_none());
        view.routing.dismiss_candidates();
    });
    route_all(&view, cx);
    view.update(cx, |view, cx| {
        assert_eq!(view.route_label(), None, "nothing open");
        assert!(view.route_why_not().starts_with("To better"));
        view.routing.test_choice().until = Until::Combine;
        assert_eq!(view.route_label().as_deref(), Some("Improve"));
        view.routing.test_choice().laid = false;
        assert_eq!(view.route_label(), None);
        view.routing.test_choice().until = Until::Route;
        view.routing.test_choice().what = What::Board;
        assert_eq!(view.route_label().as_deref(), Some("Route board"));
        assert!(view.may(May::Laid) && !view.may_matters(May::Laid));
        view.start_route(cx);
        assert!(!view.candidates_listed() && view.routing.improving().is_some());
        view.routing.dismiss_improve();
    });
}

/// The view's board made at `fab`, in `copper`.
fn made_at(view: &mut SheetView, fab: Fab, copper: &str) {
    let drawing = Arc::make_mut(&mut view.drawing);
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.fab = fab;
    board.fab_limits = FabLimits {
        via_diameter: 0.4,
        drill: 0.2,
        ring: 0.1,
        ..FabLimits::default()
    };
    board.copper_weight = copper.into();
}

#[gpui::test]
fn smaller_vias_begin_on_at_jlcpcb_only_and_are_chosen_apart(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, cx| {
        let on = |view: &mut SheetView| {
            [Fab::Jlcpcb, Fab::Pcbway, Fab::Custom].map(|fab| {
                made_at(view, fab, "1 oz");
                view.small_vias_on()
            })
        };
        assert_eq!(on(view), [true, false, false]);
        // Now on a Custom board.
        view.toggle_route_small_vias(cx);
        assert_eq!(on(view), [true, true, true]);
        made_at(view, Fab::Jlcpcb, "1 oz");
        view.toggle_route_small_vias(cx);
        assert_eq!(on(view), [false, true, true]);
        made_at(view, Fab::Jlcpcb, "1 oz");
        view.toggle_route_small_vias(cx);
        // Thick copper has none, so there's nothing to choose.
        made_at(view, Fab::Jlcpcb, "2 oz");
        assert!(!view.small_vias_on());
        view.toggle_route_small_vias(cx);
        assert_eq!(on(view), [true, true, true]);
    });
}

#[gpui::test]
fn smaller_vias_are_for_the_run_and_never_the_drawing(cx: &mut TestAppContext) {
    let view = view(cx);
    let allowed = |drawing: &Drawing| {
        let page = drawing.board_page_index().unwrap();
        drawing.pages[page].board.as_ref().unwrap().small_vias
    };
    view.update(cx, |view, cx| {
        made_at(view, Fab::Custom, "1 oz");
        assert!(
            Arc::ptr_eq(&view.drawing_to_route(), &view.drawing),
            "off to begin with"
        );
        view.toggle_route_small_vias(cx);
        assert!(allowed(&view.drawing_to_route()) && !allowed(&view.drawing));
        // The ways are for the drawing here, though they're worked out on a copy.
        view.start_route(cx);
        assert!(view.candidates_listed());
        view.routing.dismiss_candidates();
        view.routing.test_choice().until = Until::Improve;
        view.start_route(cx);
        let job = &view.routing.improving().unwrap().job;
        assert!(allowed(&job.asked().drawing));
    });
    settle(cx);
    view.update(cx, |view, cx| {
        view.keep_improved(cx);
        assert!(view.derived().connections.list.is_empty());
        assert!(!allowed(&view.drawing));
        view.start_shorten(cx);
        let job = &view.routing.improving().unwrap().job;
        assert!(!allowed(&job.asked().drawing));
    });
}

#[gpui::test]
fn a_selected_track_is_laid_again_and_the_others_left(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, cx| {
        assert!(view.improve_button(cx).is_none(), "no routes yet");
    });
    route_all(&view, cx);
    view.update(cx, |view, cx| {
        // Improve is there though Route stops after Route.
        assert_eq!(view.route_label(), None);
        assert!(view.improve_button(cx).is_some());
        view.routing.test_choice().pins = true;
        assert_eq!(view.improve_scope().routes, None);
        assert!(view.improve_scope().swaps);
        view.start_improve(cx);
        assert!(view.routing.improving().unwrap().only_improves());
        assert!(view.improve_button(cx).is_none(), "a run is listed");
        view.routing.dismiss_improve();
        view.routing.test_choice().pins = false;
    });
    view.update(cx, |view, _| {
        let route = view.board_ref().unwrap().routes[0].clone();
        view.pcb.select(HashSet::from([route.tracks[0]]));
        assert_eq!(view.route_label(), None, "still Open: nothing is");
        view.routing.test_choice().what = What::Selected;
        assert_eq!(view.route_label().as_deref(), Some("Route again"));
        let own: HashSet<Uuid> = route.tracks.iter().chain(&route.vias).copied().collect();
        assert_eq!(view.route_scope().routes, Some(own.clone()));
        let improve = view.improve_scope();
        assert_eq!((improve.routes, improve.swaps), (Some(own), false));
        view.routing.test_choice().laid = false;
        assert_eq!(view.route_label(), None);
    });
}

#[gpui::test]
fn a_note_goes_after_a_while_unless_another_came(cx: &mut TestAppContext) {
    let view = view(cx);
    let say = |cx: &mut TestAppContext, note: &str| {
        view.update(cx, |view, cx| {
            // Anything selected, so the details show it.
            view.pcb.select(HashSet::from([Uuid::new_v4()]));
            view.routing.say(note.into());
            view.time_note(cx);
        });
    };
    let wait = |cx: &mut TestAppContext, seconds: u64| {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(seconds));
        cx.run_until_parked();
        view.update(cx, |view, _| view.routing.note().map(str::to_string))
    };
    say(cx, "Routed 1.");
    assert_eq!(wait(cx, 3).as_deref(), Some("Routed 1."));
    say(cx, "Routed 2.");
    assert_eq!(wait(cx, 3).as_deref(), Some("Routed 2."), "its own time");
    assert_eq!(wait(cx, 3), None);
    say(cx, "Routed 2.");
    assert_eq!(wait(cx, 3).as_deref(), Some("Routed 2."), "said again");
}
