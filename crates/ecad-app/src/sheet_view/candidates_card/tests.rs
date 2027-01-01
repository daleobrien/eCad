//! The Route card on GPUI's test platform: Route, Stop, Resume and Lay as
//! the buttons call them. The test platform runs the background work only
//! when told to, on the test's own thread, so each test picks the moment a
//! button is pressed.

// `gpui::test` writes `#[test]`, which `super::*` would make itself.
use std::prelude::v1::test;

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use ecad_core::engine::{Job as Routing, RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::laid::Laying;
use ecad_core::suggest::job::State;
use ecad_core::suggest::{candidates_every, Request, Suggestion, Why};
use ecad_core::topo::Steer;
use gpui::{Entity, TestAppContext};

use super::*;

/// Longer than the window waits before it looks at the job again.
const A_TICK: Duration = Duration::from_millis(200);

/// Two parts, two connections that cross.
fn view(cx: &mut TestAppContext) -> Entity<SheetView> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ecad-core/tests/fixtures/kicad/crossed.kicad_pcb");
    let imported = ecad_core::kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    drawing.footprints = imported.footprints.into_iter().collect();
    let view = cx.new(|cx| SheetView::new(drawing, "crossed".into(), None, cx));
    // Whatever this machine's own choices are.
    view.update(cx, |view, _| {
        view.routing.test_engine("topo");
        view.routing.test_push_aside(false);
        view.routing.test_lay_when_done(false);
    });
    view
}

/// Let the background work run, and the window catch up with it.
fn settle(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(A_TICK);
    cx.run_until_parked();
}

fn start(view: &Entity<SheetView>, cx: &mut TestAppContext) -> Job {
    view.update(cx, |view, cx| {
        view.ensure_board_footprints();
        view.start_candidates_of(view.wanted_connections(), cx);
        view.routing.candidates().unwrap().job.clone()
    })
}

/// The card's state: running, complete, how many ways are listed, how many
/// buttons there are.
fn card_state(view: &Entity<SheetView>, cx: &mut TestAppContext) -> (bool, bool, usize, usize) {
    view.update(cx, |view, cx| {
        let buttons = view.candidate_buttons(cx).map_or(0, |b| b.len());
        let _ = view.candidates_section(cx);
        let (c, list) = view.candidates_now().unwrap();
        (c.running, c.complete, list.len(), buttons)
    })
}

/// The names of every way there is, found by one call with no card.
fn every_way(view: &Entity<SheetView>, cx: &mut TestAppContext) -> Vec<String> {
    view.update(cx, |view, _| {
        view.ensure_board_footprints();
        let found = candidates_every(
            &view.drawing,
            &view.derived().footprints,
            &view.wanted_connections(),
            &engine_order(view.route_engine()),
            None,
            &mut || true,
            &mut |_| {},
        );
        names(&found)
    })
}

fn names(found: &[Candidate]) -> Vec<String> {
    found.iter().map(|c| c.name.clone()).collect()
}

fn unrouted_now(view: &Entity<SheetView>, cx: &mut TestAppContext) -> usize {
    view.update(cx, |view, _| view.derived().connections.list.len())
}

#[gpui::test]
fn route_runs_to_its_end_and_shows_the_best(cx: &mut TestAppContext) {
    let view = view(cx);
    let whole = every_way(&view, cx);
    let job = start(&view, cx);
    assert_eq!(card_state(&view, cx), (true, false, 0, 1));
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, true, whole.len(), 2));
    assert_eq!(names(&job.found()), whole);
    view.update(cx, |view, _| {
        let best = best_first(&job.found())[0];
        assert_eq!(view.routing.candidates().unwrap().shown, Some(best));
        assert!(view.routing.suggesting().is_some(), "its ghosts are shown");
        assert!(view.routing.job().is_none());
    });
}

#[gpui::test]
fn stop_then_resume_finds_every_way(cx: &mut TestAppContext) {
    let view = view(cx);
    let whole = every_way(&view, cx);
    let job = start(&view, cx);
    view.update(cx, |view, _| view.routing.stop());
    assert_eq!(job.status().state, State::Stopped);
    // The thread of the run stopped finds it out, and changes nothing.
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, false, 0, 2));
    view.update(cx, |view, cx| view.resume_candidates(cx));
    assert_eq!(card_state(&view, cx), (true, false, 0, 1));
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, true, whole.len(), 2));
    assert_eq!(names(&job.found()), whole);
}

/// Stop, then Resume before the stopped run's thread has noticed: both are
/// there at once, and only the new one counts.
#[gpui::test(iterations = 10)]
fn a_quick_stop_then_resume_lists_each_way_once(cx: &mut TestAppContext) {
    let view = view(cx);
    let whole = every_way(&view, cx);
    let job = start(&view, cx);
    view.update(cx, |view, cx| {
        view.routing.stop();
        view.resume_candidates(cx);
    });
    assert_eq!(job.status().state, State::Running);
    settle(cx);
    assert_eq!(card_state(&view, cx), (false, true, whole.len(), 2));
    assert_eq!(names(&job.found()), whole);
}

/// Maze, but it holds its connection until the job has done so many steps,
/// then stops it, as a click on Stop partway through would. The ways run at
/// the same time, so it's the steps heard that say how far the job is.
#[derive(Debug)]
struct StopsPartway;

static STOP_PAST: Mutex<Option<(usize, Job)>> = Mutex::new(None);

impl RouteEngine for StopsPartway {
    fn id(&self) -> &'static str {
        "stops-partway"
    }
    fn name(&self) -> &'static str {
        "Stops partway"
    }
    fn about(&self) -> &'static str {
        "For this test"
    }
    fn route(&self, job: &Routing, request: Request, steer: Steer<'_>) -> Result<Laying, Why> {
        if let Some((steps, route_job)) = STOP_PAST.lock().unwrap().take() {
            while route_job.status().done <= steps {
                std::thread::yield_now();
            }
            route_job.stop();
        }
        MAZE.route(job, request, steer)
    }
}

#[gpui::test]
fn stopped_partway_the_ways_found_stay_and_resume_finds_the_rest(cx: &mut TestAppContext) {
    let view = view(cx);
    let asked = |view: &SheetView| Asked {
        drawing: view.drawing.clone(),
        footprints: view.derived().footprints.clone(),
        wanted: view.wanted_connections(),
        engines: vec![&TOPOLOGICAL, &StopsPartway],
        push: false,
    };
    let whole = view.update(cx, |view, _| {
        view.ensure_board_footprints();
        let job = Job::new(asked(view));
        job.start().unwrap().go();
        names(&job.found())
    });
    assert!(whole.len() >= 2, "{whole:?}");
    // Past its first way: each connection, and as many steps for its twin.
    let job = view.update(cx, |view, cx| {
        let job = Job::new(asked(view));
        let first = 2 * job.asked().wanted.len();
        *STOP_PAST.lock().unwrap() = Some((first, job.clone()));
        view.routing.list_candidates(Candidates {
            job: job.clone(),
            fits: view.drawing.clone(),
            running: false,
            complete: false,
            shown: None,
            all: false,
            sort: SortBy::Score,
            live: Live::default(),
        });
        view.run_candidates(cx);
        job
    });
    cx.run_until_parked();
    view.update(cx, |view, _| view.routing.stop());
    settle(cx);
    let (running, complete, listed, _) = card_state(&view, cx);
    assert_eq!((running, complete), (false, false));
    assert!(listed > 0, "the first way stays");
    let status = job.status();
    assert!(status.done > 0 && status.percent() > 0, "{status:?}");
    // One found before the stop can be looked at.
    view.update(cx, |view, cx| {
        assert!(view.step_candidate(0, cx));
        view.resume_candidates(cx);
    });
    settle(cx);
    assert_eq!(names(&job.found()), whole);
    assert!(card_state(&view, cx).1, "complete");
}

#[gpui::test]
fn route_again_while_running_stops_the_first(cx: &mut TestAppContext) {
    let view = view(cx);
    let first = start(&view, cx);
    let second = start(&view, cx);
    assert_eq!(first.status().state, State::Stopped);
    assert_eq!(second.status().state, State::Running);
    settle(cx);
    assert_eq!(first.status().ways, 0);
    assert_eq!(second.status().state, State::Done);
    assert!(card_state(&view, cx).1, "complete");
}

#[gpui::test]
fn stop_pressed_just_as_the_run_ends_resumes_to_the_end(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    // The thread is done; the window hasn't looked yet.
    cx.run_until_parked();
    assert_eq!(job.status().state, State::Done);
    assert!(card_state(&view, cx).0, "still shown running");
    view.update(cx, |view, _| view.routing.stop());
    assert_eq!(card_state(&view, cx).3, 2, "Resume and ×");
    view.update(cx, |view, cx| view.resume_candidates(cx));
    let (running, complete, ..) = card_state(&view, cx);
    assert_eq!((running, complete), (false, true));
    view.update(cx, |view, _| assert!(view.routing.suggesting().is_some()));
}

#[gpui::test]
fn putting_the_ways_away_stops_the_run(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    view.update(cx, |view, _| view.routing.dismiss_candidates());
    assert_eq!(job.status().state, State::Stopped);
    // And so does anything else that drops them.
    let job = start(&view, cx);
    view.update(cx, |view, _| drop(view.routing.take_candidates()));
    assert_eq!(job.status().state, State::Stopped);
    settle(cx);
    assert_eq!(job.status().ways, 0);
}

#[gpui::test]
fn lay_is_one_undo_step(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    settle(cx);
    let before = view.update(cx, |view, _| view.drawing.clone());
    assert_eq!(unrouted_now(&view, cx), 2);
    let shown: Vec<Suggestion> = {
        let found = job.found();
        found[best_first(&found)[0]].suggestions.clone()
    };
    view.update(cx, |view, cx| {
        view.accept_all_suggestions(cx);
        assert_eq!(view.routing.note(), Some("Routed 2."));
        assert_eq!(view.history.undo.len(), 1);
        assert!(view.file.is_dirty());
        assert!(!view.candidates_listed(), "gone once laid");
        let mut by_hand = (*before).clone();
        assert_eq!(ecad_core::suggest::lay(&mut by_hand, &shown), 2);
        assert!(*view.drawing == by_hand);
    });
    assert_eq!(unrouted_now(&view, cx), 0);
    view.update(cx, |view, _| {
        view.undo();
        assert!(*view.drawing == *before);
        assert!(view.history.undo.is_empty());
    });
}

/// With Lay when done, a run that ends lays its best way as one undo; one
/// stopped lays nothing until it's carried on to its end.
#[gpui::test]
fn lay_when_done_lays_at_the_end_only(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, _| view.routing.test_lay_when_done(true));
    let before = view.update(cx, |view, _| view.drawing.clone());
    let job = start(&view, cx);
    view.update(cx, |view, cx| view.stop_candidates(cx));
    settle(cx);
    view.update(cx, |view, cx| {
        assert!(Arc::ptr_eq(&view.drawing, &before), "stopped: nothing laid");
        view.resume_candidates(cx);
    });
    settle(cx);
    let found = job.found();
    let best = &found[best_first(&found)[0]];
    view.update(cx, |view, _| {
        assert_eq!(view.routing.note(), Some("Routed 2."));
        assert_eq!(view.history.undo.len(), 1);
        assert!(
            view.file.is_dirty()
                && !view.candidates_listed()
                && view.routing.suggesting().is_none()
        );
        let mut by_hand = (*before).clone();
        ecad_core::suggest::lay(&mut by_hand, &best.suggestions);
        assert!(*view.drawing == by_hand);
        view.undo();
        assert!(*view.drawing == *before);
    });
}

/// Changing the board ends the run: Lay when done lays nothing on it.
#[gpui::test]
fn lay_when_done_leaves_a_board_changed_meanwhile(cx: &mut TestAppContext) {
    let view = view(cx);
    view.update(cx, |view, _| view.routing.test_lay_when_done(true));
    start(&view, cx);
    let changed = view.update(cx, |view, _| {
        view.push_undo();
        Arc::make_mut(&mut view.drawing).pages[0].name.push('!');
        view.drawing.clone()
    });
    settle(cx);
    view.update(cx, |view, _| assert!(*view.drawing == *changed));
}

/// Suggest over a selected track lays it again, and Accept all takes the
/// old one away in the same undo step.
#[gpui::test]
fn accepting_suggestions_replaces_the_selected_tracks(cx: &mut TestAppContext) {
    let view = view(cx);
    start(&view, cx);
    settle(cx);
    let old = view.update(cx, |view, cx| {
        view.accept_all_suggestions(cx);
        let old = view.board_ref().unwrap().tracks[0].id;
        view.pcb.select([old].into());
        view.start_suggest(cx);
        old
    });
    settle(cx);
    let before = view.update(cx, |view, _| view.drawing.clone());
    view.update(cx, |view, cx| {
        view.accept_all_suggestions(cx);
        assert_eq!(view.routing.note(), Some("Routed 1."));
        assert_eq!(view.history.undo.len(), 2);
        let tracks = &view.board_ref().unwrap().tracks;
        assert!(tracks.iter().all(|t| t.id != old), "the old one is gone");
    });
    assert_eq!(unrouted_now(&view, cx), 0);
    view.update(cx, |view, _| {
        view.undo();
        assert!(*view.drawing == *before);
    });
}

/// A moved view is saved a moment later. That's no edit: the run goes on,
/// and so do its ghosts and all that's worked out from the drawing.
#[gpui::test]
fn moving_the_view_and_saving_it_leaves_the_run_going(cx: &mut TestAppContext) {
    let view = view(cx);
    let dir = std::env::temp_dir().join(format!("ecad-view-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("moved.ecad");
    let job = start(&view, cx);
    let pan_and_save = |view: &mut SheetView, zoom: f32| {
        let before = view.drawing.clone();
        view.note_view();
        view.viewport.zoom = zoom;
        view.note_view();
        assert!(view.file.is_dirty(), "there's a view to save");
        view.autosave();
        assert!(!view.file.is_dirty());
        assert!(Arc::ptr_eq(&view.drawing, &before));
        let saved = ecad_core::document::load_drawing(&path).unwrap();
        assert!(saved.view.unwrap().similar(&view.capture_view()));
    };
    view.update(cx, |view, _| {
        view.viewport.fits = false;
        view.file.place_at(path.clone());
        pan_and_save(view, 3.0);
    });
    assert_eq!(card_state(&view, cx), (true, false, 0, 1));
    settle(cx);
    assert_eq!(job.status().state, State::Done);
    view.update(cx, |view, _| {
        pan_and_save(view, 5.0);
        // Back to a view saved before, but not last.
        pan_and_save(view, 3.0);
        assert!(!view.routes_shown().is_empty(), "the ghosts stay");
        assert!(view.candidates_listed());
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Mid-run the best way so far is drawn, only to look at; ■ leaves it to
/// lay, and carrying on takes it back.
#[gpui::test]
fn the_run_is_drawn_as_it_goes(cx: &mut TestAppContext) {
    let view = view(cx);
    let job = start(&view, cx);
    view.update(cx, |view, _| assert!(view.routes_shown().is_empty()));
    // The thread is done; the window hasn't looked yet.
    cx.run_until_parked();
    let best = {
        let found = job.found();
        found[best_first(&found)[0]].suggestions.clone()
    };
    view.update(cx, |view, cx| {
        assert!(view.routing.candidates().unwrap().running);
        assert_eq!(*view.routes_shown(), best);
        assert!(view.routing.suggesting().is_none(), "nothing to lay yet");
        view.stop_candidates(cx);
        assert!(view.routing.suggesting().is_some());
        assert_eq!(*view.routes_shown(), best);
        view.resume_candidates(cx);
        view.routing.dismiss_candidates();
        assert!(view.routes_shown().is_empty());
    });
}
