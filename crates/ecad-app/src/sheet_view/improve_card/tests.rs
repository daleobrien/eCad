//! Improve in the Actions card on GPUI's test platform, as the buttons
//! call it: run to its end and kept, stopped and carried on, and dropped by
//! an edit but not by a save.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use std::path::Path;
use std::time::Duration;

use ecad_core::suggest::job::State;
use gpui::{Entity, TestAppContext};

use super::*;
use crate::route_choice::{RouteChoice, Until};

/// Longer than the window waits before it looks at the job again.
const A_TICK: Duration = Duration::from_millis(200);

/// Two parts, two connections that cross.
fn view(cx: &mut TestAppContext) -> Entity<SheetView> {
    view_of("crossed", cx)
}

fn view_of(name: &str, cx: &mut TestAppContext) -> Entity<SheetView> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ecad-core/tests/fixtures/kicad")
        .join(format!("{name}.kicad_pcb"));
    let imported = ecad_core::kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    let view = cx.new(|cx| SheetView::new(drawing, "crossed".into(), None, cx));
    view.update(cx, |view, _| {
        view.routing.engine = "topo";
        view.routing.lay_when_done = false;
        view.routing.choice = RouteChoice {
            until: Until::Improve,
            pins: true,
            ..RouteChoice::default()
        };
        view.ensure_board_footprints();
    });
    view
}

fn settle(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(A_TICK);
    cx.run_until_parked();
}

fn start(view: &Entity<SheetView>, cx: &mut TestAppContext) -> ImproveJob {
    view.update(cx, |view, cx| {
        assert!(view.can_improve());
        view.start_route(cx);
        view.routing.improving.as_ref().unwrap().job.clone()
    })
}

/// Running, complete, and how many buttons there are.
fn card_state(view: &Entity<SheetView>, cx: &mut TestAppContext) -> (bool, bool, usize) {
    view.update(cx, |view, cx| {
        let buttons = view.improve_buttons(cx).map_or(0, |b| b.len());
        assert!(view.improve_section().is_some());
        let improving = view.routing.improving.as_ref().unwrap();
        (improving.running, improving.complete, buttons)
    })
}

#[gpui::test]
fn it_runs_to_its_end_and_keep_is_one_undo_step(cx: &mut TestAppContext) {
    let view = view(cx);
    let before = view.update(cx, |view, _| view.drawing.clone());
    let job = start(&view, cx);
    assert_eq!(card_state(&view, cx), (true, false, 1));
    settle(cx);
    assert_eq!(job.status().state, State::Done);
    assert_eq!(card_state(&view, cx), (false, true, 2), "Keep and ×");
    view.update(cx, |view, cx| {
        assert!(*view.drawing == *before, "nothing changes until it's kept");
        assert!(view.improve_ready());
        view.keep_improved(cx);
        assert!(view.routing.improving.is_none());
        assert!(view.file.dirty);
        assert_eq!(view.history.undo.len(), 1);
        assert!(view.derived().connections.list.is_empty());
        assert!(view
            .routing
            .lay_note
            .as_deref()
            .unwrap()
            .starts_with("Improved: 2"));
        view.undo();
        assert!(*view.drawing == *before);
    });
}

#[gpui::test]
fn the_canvas_shows_the_better_board_until_its_put_away(cx: &mut TestAppContext) {
    let view = view(cx);
    let before = view.update(cx, |view, _| view.drawing.clone());
    let tracks = |view: &Entity<SheetView>, cx: &mut TestAppContext| {
        view.update(cx, |view, cx| {
            let better = view.better_shown(cx)?;
            assert!(better.derived.connections.list.is_empty());
            Some(better.board()?.tracks.clone())
        })
    };
    assert!(tracks(&view, cx).is_none());
    let job = start(&view, cx);
    settle(cx);
    assert!(tracks(&view, cx).is_none(), "being made ready");
    settle(cx);
    let shown = tracks(&view, cx).unwrap();
    let found = job.found().unwrap();
    let page = found.drawing.board_page_index().unwrap();
    assert!(shown == found.drawing.pages[page].board.as_ref().unwrap().tracks);
    assert!(!shown.is_empty());
    view.update(cx, |view, cx| {
        assert!(*view.drawing == *before, "only shown");
        view.dismiss_improve();
        assert!(view.better_shown(cx).is_none());
    });
}

#[gpui::test]
fn a_better_board_found_while_one_is_shown_takes_its_place(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    settle(cx);
    let found = job.found().unwrap();
    // As if an earlier find were the one on the canvas.
    let earlier = Arc::new((*found).clone());
    view.update(cx, |view, _| {
        let footprints = job.asked().footprints.clone();
        let improving = view.routing.improving.as_mut().unwrap();
        improving.showing = better::Showing::of(earlier.clone(), footprints);
    });
    let shown = |view: &Entity<SheetView>, cx: &mut TestAppContext| {
        view.update(cx, |view, cx| {
            let better = view.better_shown(cx).unwrap();
            std::ptr::from_ref(better.drawing())
        })
    };
    assert_eq!(
        shown(&view, cx),
        &raw const earlier.drawing,
        "until it's ready"
    );
    settle(cx);
    assert_eq!(shown(&view, cx), &raw const found.drawing);
}

#[gpui::test]
fn a_board_that_can_only_be_neater_is_offered_and_kept(cx: &mut TestAppContext) {
    let view = view_of("kicad10", cx);
    // Routed as well as it can be, but not laid neatly.
    view.update(cx, |view, cx| {
        ecad_core::trim::clear_tracks_and_vias(Arc::make_mut(&mut view.drawing));
        view.after_history();
        let footprints = view.derived().footprints.clone();
        let wanted = view.wanted_connections();
        let drawing = Arc::make_mut(&mut view.drawing);
        let ways = ecad_core::suggest::suggest(drawing, &footprints, &wanted);
        assert!(ecad_core::suggest::lay(drawing, &ways) > 0);
        view.after_history();
        view.history.undo.clear();
        cx.notify();
    });
    let job = start(&view, cx);
    settle(cx);
    let found = job.found().expect("a neater board");
    assert!(!found.better());
    assert_eq!(card_state(&view, cx), (false, true, 2), "Keep and \u{d7}");
    view.update(cx, |view, cx| {
        assert!(view.improve_ready());
        view.keep_improved(cx);
        assert_eq!(view.history.undo.len(), 1);
        let said = "Neater: only the tracks' looks changed.";
        assert_eq!(view.routing.lay_note.as_deref(), Some(said));
    });
}

#[gpui::test]
fn stopped_it_can_carry_on(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    view.update(cx, |view, _| view.stop_routing());
    assert_eq!(job.status().state, State::Stopped);
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, false, 2), "Resume and ×");
    view.update(cx, |view, cx| view.run_improve(cx));
    assert_eq!(card_state(&view, cx), (true, false, 1));
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, true, 2));
    assert!(job.found().is_some());
}

#[gpui::test]
fn combining_says_what_it_is_at_and_is_kept_the_same_way(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, _| view.routing.choice.until = Until::Combine);
    let job = start(&view, cx);
    assert_eq!(job.asked().effort, Effort::Thorough);
    let doing = |view: &Entity<SheetView>, cx: &mut TestAppContext| {
        view.update(cx, |view, _| {
            view.routing.improving.as_ref().unwrap().doing()
        })
    };
    assert_eq!(doing(&view, cx), "Trying every way", "not begun");
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, true, 2), "Keep and \u{d7}");
    assert_eq!(doing(&view, cx), "Combining the best");
    let stages = view.update(cx, |view, _| {
        view.routing.improving.as_ref().unwrap().stages()
    });
    assert_eq!(stages.len(), 3);
    assert!(stages.iter().all(|stage| stage.over));
    view.update(cx, |view, cx| {
        view.keep_improved(cx);
        assert!(view.derived().connections.list.is_empty());
        assert_eq!(view.history.undo.len(), 1);
    });
}

#[gpui::test]
fn asked_for_neater_it_has_a_stage_of_its_own_and_improve_does_it_too(cx: &mut TestAppContext) {
    let view = view(cx);
    let names = |view: &SheetView| {
        let improving = view.routing.improving.as_ref().unwrap();
        let stages = improving.stages();
        assert_eq!(improving.complete, stages.iter().all(|s| s.over));
        stages.iter().map(|s| s.name).collect::<Vec<_>>()
    };
    let job = start(&view, cx);
    assert!(!job.asked().neater, "off to begin with");
    view.update(cx, |view, cx| {
        assert_eq!(names(view), ["Route", "Improve"]);
        view.dismiss_improve();
        view.toggle_route_neater(cx);
    });
    let job = start(&view, cx);
    assert!(job.asked().neater);
    view.update(cx, |view, _| {
        assert_eq!(names(view), ["Route", "Improve", "Neater"]);
    });
    settle(cx);
    assert_eq!(job.status().state, State::Done);
    view.update(cx, |view, cx| {
        assert_eq!(names(view), ["Route", "Improve", "Neater"]);
        view.keep_improved(cx);
        assert!(view.derived().connections.list.is_empty());
        view.start_improve(cx);
        assert_eq!(names(view), ["Improve", "Neater"]);
        view.dismiss_improve();
        // Shorten is asked for less track, not looks.
        view.start_shorten(cx);
        assert_eq!(names(view), ["Shorten Tracks"]);
    });
}

#[test]
fn a_board_only_neater_says_what_else_changed() {
    let score = BoardScore {
        broken: 0,
        open: 0,
        length: 100.0,
        vias: 4,
        bends: 20,
        sharp: 0,
        shared: 0,
        open_length: 0.0,
        reference: 90.0,
    };
    let found = |length: f64, bends: usize| Improved {
        drawing: Drawing::default(),
        swaps: Vec::new(),
        steps: Vec::new(),
        before: score,
        after: BoardScore {
            length,
            bends,
            ..score
        },
        routings: 0,
        tries: 0,
        stopped: false,
    };
    let looks = found(100.01, 20);
    assert!(same_figures(&looks));
    assert_eq!(kept_note(&looks), "Neater: only the tracks' looks changed.");
    let longer = found(100.6, 22);
    assert!(!same_figures(&longer));
    assert_eq!(
        kept_note(&longer),
        "Neater: 0.6 mm more track, 2 more bends."
    );
}

#[gpui::test]
fn with_lay_when_done_the_better_board_is_kept_at_the_end(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, _| view.routing.lay_when_done = true);
    start(&view, cx);
    settle(cx);
    view.update(cx, |view, _| {
        assert!(view.routing.improving.is_none());
        assert!(view.derived().connections.list.is_empty());
        assert_eq!(view.history.undo.len(), 1);
    });
}

#[gpui::test]
fn a_save_leaves_it_running_and_an_edit_drops_it(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    view.update(cx, |view, _| {
        // As an autosave does.
        let drawing = Arc::make_mut(&mut view.drawing);
        drawing.view = Some(Default::default());
        view.check_improving();
        assert!(view.routing.improving.is_some());
    });
    settle(cx);
    assert_eq!(job.status().state, State::Done);

    let job = start(&view, cx);
    view.update(cx, |view, cx| {
        let page = view.drawing.board_page_index().unwrap();
        let drawing = Arc::make_mut(&mut view.drawing);
        let board = drawing.pages[page].board.as_mut().unwrap();
        board.placements[0].offset.x += 1.0;
        let edited = view.drawing.clone();
        // Even before the window is drawn again.
        view.keep_improved(cx);
        assert!(view.routing.improving.is_none());
        assert!(Arc::ptr_eq(&view.drawing, &edited));
        assert!(view.routing.job.is_none());
        assert_eq!(
            view.routing.lay_note.as_deref(),
            Some("The board changed, so Route was dropped.")
        );
    });
    assert_eq!(job.status().state, State::Stopped);
}

#[gpui::test]
fn an_edit_that_drops_a_better_board_says_so_after_its_own_note(cx: &mut TestAppContext) {
    let view = view(cx);
    start(&view, cx);
    settle(cx);
    view.update(cx, |view, _| {
        assert!(view.improve_ready());
        let page = view.drawing.board_page_index().unwrap();
        let drawing = Arc::make_mut(&mut view.drawing);
        let board = drawing.pages[page].board.as_mut().unwrap();
        board.placements[0].offset.x += 1.0;
        view.routing.lay_note = Some("Moved.".into());
        view.check_improving();
        assert!(view.routing.improving.is_none());
        let said = "Moved. The board changed, so the better one Route found was dropped.";
        assert_eq!(view.routing.lay_note.as_deref(), Some(said));
        // Said once.
        view.check_improving();
        assert_eq!(view.routing.lay_note.as_deref(), Some(said));
    });
}

#[gpui::test]
fn shorten_runs_in_the_card_and_leaves_hand_drawn_tracks(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, cx| {
        assert!(!view.can_better() && !view.can_trim());
        view.start_shorten(cx);
        assert!(view.routing.improving.is_none(), "no routes yet");
        assert!(view
            .routing
            .lay_note
            .as_deref()
            .unwrap()
            .starts_with("Nothing to"));
    });
    start(&view, cx);
    settle(cx);
    view.update(cx, |view, cx| view.keep_improved(cx));
    let track = view.update(cx, |view, cx| {
        let track = view.board_ref().unwrap().routes[0].tracks[0];
        view.pcb.selection = HashSet::from([track]);
        assert!(view.can_better() && view.can_trim());
        view.start_shorten(cx);
        assert!(!view.can_better() && !view.can_trim(), "a run is listed");
        let improving = view.routing.improving.as_ref().unwrap();
        let only = improving.job.asked().shorten.clone().unwrap().only;
        assert_eq!(only, Some(HashSet::from([track])));
        track
    });
    settle(cx);
    assert!(card_state(&view, cx).1);
    view.update(cx, |view, cx| {
        view.dismiss_improve();
        let page = view.drawing.board_page_index().unwrap();
        let drawing = Arc::make_mut(&mut view.drawing);
        let board = drawing.pages[page].board.as_mut().unwrap();
        let drawn = board.tracks.iter_mut().find(|t| t.id == track).unwrap();
        drawn.width += 0.05;
        view.start_shorten(cx);
        assert!(view.routing.improving.is_none(), "changed by hand");
    });
}

#[gpui::test]
fn route_and_improve_take_each_others_place(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    view.update(cx, |view, cx| {
        view.ensure_board_footprints();
        view.start_candidates_of(view.wanted_connections(), cx);
        assert!(view.routing.improving.is_none() && view.candidates_listed());
    });
    assert_eq!(job.status().state, State::Stopped);
    settle(cx);
    let job = start(&view, cx);
    view.update(cx, |view, _| {
        assert!(!view.candidates_listed() && view.routing.suggesting.is_none());
        view.dismiss_improve();
    });
    assert_eq!(job.status().state, State::Stopped);
}

#[test]
fn track_and_vias_are_judged_only_with_as_much_routed() {
    let score = |open, length, vias| BoardScore {
        broken: 0,
        open,
        open_length: 0.0,
        length,
        vias,
        bends: 0,
        sharp: 0,
        shared: 0,
        reference: 100.0,
    };
    let better = |now, then| -> Vec<Option<bool>> {
        figures(&now, &then).into_iter().map(|row| row.3).collect()
    };
    let more_routed = better(score(4, 90.0, 5), score(0, 110.0, 7));
    assert_eq!(more_routed, [Some(true), None, None, None]);
    let shorter = better(score(0, 110.0, 5), score(0, 90.0, 6));
    assert_eq!(shorter, [None, Some(true), Some(false), Some(true)]);
}
