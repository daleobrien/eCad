//! What a session allows while a job runs, with the job's [`Run`] held here
//! rather than on a thread, so it runs for exactly as long as the test
//! wants. `tests/routing.rs` has the commands end to end.

use std::path::{Path, PathBuf};

use ecad_core::suggest::candidates_every;
use serde_json::{json, Value};

use super::*;
use crate::command::CloseArgs;
use crate::error::ErrorCode;
use crate::{Command, Config, Reply};

/// The crossed board (two connections) imported from a folder of its own,
/// and the session's id. Unsaved, as an import is.
fn board(name: &str) -> (Api, String) {
    let root = std::env::temp_dir().join(format!("ecad-jobs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let from: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ecad-core/tests/fixtures/kicad/crossed.kicad_pcb");
    std::fs::copy(from, root.join("crossed.kicad_pcb")).unwrap();
    let mut api = Api::new(Config {
        roots: vec![root],
        library: None,
    })
    .unwrap();
    let opened = api.import_kicad_board("crossed.kicad_pcb").unwrap();
    (api, opened.session.id)
}

fn route_args(session: &str) -> RouteArgs {
    RouteArgs {
        session: session.into(),
        ..RouteArgs::default()
    }
}

fn job_args(job: &JobStatus) -> JobArgs {
    JobArgs {
        job: job.job.clone(),
    }
}

fn wait_args(job: &JobStatus, timeout_s: Option<u32>) -> JobWaitArgs {
    JobWaitArgs {
        job: job.job.clone(),
        timeout_s,
    }
}

fn call(api: &mut Api, name: &str, args: Value) -> ApiResult<Reply> {
    api.call(Command::from_args(name, args)?)
}

#[test]
fn while_a_job_runs_the_drawing_can_be_read_and_saved_but_not_changed() {
    let (mut api, id) = board("busy");
    let (job, run) = api.begin_route(&route_args(&id)).unwrap();
    assert_eq!(job.state, JobState::Running);
    assert_eq!((job.connections, job.revision), (2, 1));
    let on_session = json!({"session": id});
    let changes = [
        ("lay", json!({"job": job.job})),
        ("undo", on_session.clone()),
        ("redo", on_session.clone()),
        ("route", on_session.clone()),
        ("improve", on_session.clone()),
        (
            "move_part",
            json!({"session": id, "parts": [{"part": "R1", "by": [1, 0]}]}),
        ),
        ("annotate", json!({"session": id, "mode": "renumber"})),
        ("swap_pins", json!({"session": id, "key": "pins:x#0"})),
        ("apply_fix", json!({"session": id, "fix_key": "x#0"})),
    ];
    for (name, args) in changes {
        let error = call(&mut api, name, args).unwrap_err();
        assert_eq!(error.code, ErrorCode::Conflict, "{name}");
        assert!(error.message.contains(&job.job), "{name}: {error}");
    }
    for name in ["nets", "check", "connections", "history", "text_form"] {
        call(&mut api, name, on_session.clone()).unwrap();
    }
    let to = json!({"session": id, "path": "board.ecad"});
    call(&mut api, "save_as", to).unwrap();
    call(&mut api, "save", on_session).unwrap();
    // Saving isn't a change: the ways can still be laid.
    let ways = api.candidates(&CandidatesArgs {
        job: job.job.clone(),
        way: None,
    });
    assert!(ways.unwrap().current);
    run.go();
    assert_eq!(
        api.job_status(&job_args(&job)).unwrap().state,
        JobState::Done
    );
}

#[test]
fn the_session_list_has_the_job() {
    let (mut api, id) = board("listed");
    assert_eq!(api.list_sessions().sessions[0].job, None);
    let (job, run) = api.begin_route(&route_args(&id)).unwrap();
    assert_eq!(api.list_sessions().sessions[0].job, Some(job));
    run.go();
    let after = api.list_sessions().sessions.remove(0).job.unwrap();
    assert_eq!((after.state, after.percent), (JobState::Done, 100));
}

#[test]
fn closing_the_session_stops_its_job_and_tells_whoever_waits() {
    let (mut api, id) = board("close");
    let (job, run) = api.begin_route(&route_args(&id)).unwrap();
    let waiter = api.waiter(&wait_args(&job, Some(600))).unwrap();
    let close = |discard| CloseArgs {
        session: id.clone(),
        discard,
    };
    // Refused for the unsaved changes, it leaves the job alone.
    let error = api.close(&close(false)).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    let still = api.job_status(&job_args(&job)).unwrap();
    assert_eq!(still.state, JobState::Running);
    api.close(&close(true)).unwrap();
    assert_eq!(waiter.wait(&mut |_| {}).state, JobState::Stopped);
    run.go();
    let gone = api.job_status(&job_args(&job)).unwrap_err();
    assert_eq!(gone.code, ErrorCode::NotFound);
}

#[test]
fn a_wait_ends_with_the_job_the_time_or_a_cancel() {
    let (mut api, id) = board("wait");
    let (job, run) = api.begin_route(&route_args(&id)).unwrap();
    // No time to wait: how it is now.
    let now = api.waiter(&wait_args(&job, Some(0))).unwrap();
    let mut heard = Vec::new();
    let status = now.wait(&mut |s| heard.push(s.clone()));
    assert_eq!(status.state, JobState::Running);
    assert_eq!(heard, [status]);
    // Cancelled: the wait ends, the job doesn't.
    let waiter = api.waiter(&wait_args(&job, Some(600))).unwrap();
    waiter.cancel().cancel();
    assert_eq!(waiter.wait(&mut |_| {}).state, JobState::Running);
    // Too long to ask for.
    let long = api.waiter(&wait_args(&job, Some(601))).err().unwrap();
    assert_eq!(long.code, ErrorCode::BadArgument);
    // On another thread, until the end, which is the last thing it says.
    let waiter = api.waiter(&wait_args(&job, None)).unwrap();
    let waiting = std::thread::spawn(move || {
        let mut last = None;
        let status = waiter.wait(&mut |s| last = Some(s.clone()));
        (status, last)
    });
    run.go();
    let (status, last) = waiting.join().unwrap();
    assert_eq!(status.state, JobState::Done);
    assert_eq!(last, Some(status));
}

#[test]
fn stopped_and_resumed_it_finds_what_a_direct_call_does() {
    let (mut api, id) = board("resume");
    let whole: Vec<String> = {
        let session = api.session(&id).unwrap();
        let wanted = wanted(session, &route_args("")).unwrap();
        let found = candidates_every(
            &session.drawing,
            &session.found_footprints(),
            &wanted,
            engines(),
            None,
            &mut || true,
            &mut |_| {},
        );
        found.iter().map(|c| c.name.clone()).collect()
    };
    let (job, old) = api.begin_route(&route_args(&id)).unwrap();
    // Running: nothing to resume.
    assert!(api.begin_resume(&job.job).unwrap().1.is_none());
    let stopped = api.job_stop(&job_args(&job)).unwrap();
    assert_eq!(stopped.state, JobState::Stopped);
    // A stop again changes nothing.
    assert_eq!(api.job_stop(&job_args(&job)).unwrap(), stopped);
    let (running, run) = api.begin_resume(&job.job).unwrap();
    assert_eq!(running.state, JobState::Running);
    old.go();
    run.unwrap().go();
    let list = api
        .candidates(&CandidatesArgs {
            job: job.job.clone(),
            way: None,
        })
        .unwrap();
    let mut names: Vec<(usize, String)> = list.ways.into_iter().map(|w| (w.way, w.name)).collect();
    names.sort();
    let names: Vec<String> = names.into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, whole);
    // Done: resuming and stopping leave it so.
    let (done, run) = api.begin_resume(&job.job).unwrap();
    assert_eq!(done.state, JobState::Done);
    assert!(run.is_none());
    assert_eq!(api.job_stop(&job_args(&job)).unwrap(), done);
}

#[test]
fn a_job_whose_thread_broke_off_has_failed_and_can_resume() {
    let (mut api, id) = board("failed");
    let (job, run) = api.begin_route(&route_args(&id)).unwrap();
    drop(run);
    let failed = api.job_status(&job_args(&job)).unwrap();
    assert_eq!(failed.state, JobState::Failed);
    assert!(failed.error.is_some());
    let (again, run) = api.begin_resume(&job.job).unwrap();
    assert_eq!((again.state, again.error), (JobState::Running, None));
    run.unwrap().go();
}

#[test]
fn a_job_stopped_with_no_way_has_nothing_to_lay() {
    let (mut api, id) = board("none");
    let (job, _run) = api.begin_route(&route_args(&id)).unwrap();
    api.job_stop(&job_args(&job)).unwrap();
    let error = api
        .lay(&LayArgs {
            job: job.job.clone(),
            way: None,
            base_revision: None,
        })
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    // Another takes its place, and the old one's id is gone.
    let (next, _run) = api.begin_route(&route_args(&id)).unwrap();
    assert_ne!(next.job, job.job);
    let gone = api.job_status(&job_args(&job)).unwrap_err();
    assert_eq!(gone.code, ErrorCode::NotFound);
}

#[test]
fn an_edit_that_changes_nothing_or_fails_leaves_the_session_as_it_was() {
    let (mut api, id) = board("change");
    let session = api.session(&id).unwrap();
    let before = session.drawing.clone();
    let nothing = session.change::<()>(None, |drawing| {
        drawing.pages.clear();
        Ok(None)
    });
    assert!(nothing.unwrap().is_none());
    let failed = session.change::<()>(None, |drawing| {
        drawing.pages.clear();
        Err(ApiError::failed("no"))
    });
    assert!(failed.is_err());
    assert!(Arc::ptr_eq(&session.drawing, &before));
    assert_eq!((session.revision, session.history.undo.len()), (1, 0));
}

#[test]
fn an_improve_job_stopped_early_carries_on_and_can_be_laid() {
    let (mut api, id) = board("improve-stop");
    let args = ImproveArgs {
        session: id.clone(),
        ..ImproveArgs::default()
    };
    let (job, old) = api.begin_improve(&args).unwrap();
    assert_eq!((job.kind, job.connections), (JobKind::Improve, 2));
    assert_eq!((job.state, &job.improved), (JobState::Running, &None));
    let error = call(&mut api, "lay", json!({"job": job.job})).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict, "still running");
    api.job_stop(&job_args(&job)).unwrap();
    old.go();
    let error = call(&mut api, "lay", json!({"job": job.job})).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound, "nothing found yet");
    let (running, run) = api.begin_resume(&job.job).unwrap();
    assert_eq!(running.state, JobState::Running);
    run.unwrap().go();
    let done = api.job_status(&job_args(&job)).unwrap();
    assert_eq!((done.state, done.percent), (JobState::Done, 100));
    assert_eq!(done.improved.unwrap().after.unrouted, 0);
    // Saving keeps the revision, so it still fits.
    let to = json!({"session": id, "path": "board.ecad"});
    call(&mut api, "save_as", to).unwrap();
    call(&mut api, "lay", json!({"job": job.job})).unwrap();
}
