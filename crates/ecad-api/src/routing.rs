//! The routing commands: `route` starts a job on a thread of its own
//! ([`ecad_core::suggest::job`], the app's Route button), `job_status`,
//! `job_wait`, `job_stop` and `job_resume` follow it, `candidates` lists the
//! ways it found and `lay` puts one on the board.
//!
//! A session has one job. Its thread is never joined: it holds its own copy
//! of the drawing and writes no files, so ending the process ends it safely.

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_core::connections::End;
use ecad_core::engine::{engines, RouteEngine};
use ecad_core::suggest::job::{Asked, Job, Run, State, Status};
use ecad_core::suggest::{self, best_first, Candidate, Suggestion};

use crate::command::{CandidatesArgs, JobArgs, JobWaitArgs, LayArgs, RouteArgs};
use crate::command::{MOST_WAIT_S, WAIT_S};
use crate::error::{ApiError, ApiResult};
use crate::reply::{CandidateList, JobState, JobStatus, Laid, MissedRow, WayRow};
use crate::session::Session;
use crate::{new_id, Api};

/// How often a wait says how far the job has got, and sees it's cancelled.
const TICK: Duration = Duration::from_millis(200);

/// A job and what names it in a reply.
#[derive(Clone)]
struct Named {
    id: String,
    session: String,
    /// The drawing's revision when it began.
    revision: u64,
    job: Job,
}

impl Named {
    fn status(&self) -> JobStatus {
        self.told(self.job.status())
    }

    fn told(&self, status: Status) -> JobStatus {
        let failed = status.state == State::Failed;
        JobStatus {
            job: self.id.clone(),
            session: self.session.clone(),
            state: state(status.state),
            percent: status.percent(),
            done: status.done,
            total: status.total,
            ways: status.ways,
            connections: self.job.asked().wanted.len(),
            revision: self.revision,
            error: failed.then(|| "routing broke off before its end".into()),
        }
    }
}

fn state(state: State) -> JobState {
    match state {
        State::Running => JobState::Running,
        State::Stopped => JobState::Stopped,
        State::Done => JobState::Done,
        State::Failed => JobState::Failed,
    }
}

/// A session's routing job. Dropped (the session closed, or another job in
/// its place), it stops.
pub struct RouteJob(Named);

impl RouteJob {
    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn status(&self) -> JobStatus {
        self.0.status()
    }

    pub fn is_running(&self) -> bool {
        self.0.job.status().state == State::Running
    }

    /// Whether `session`'s drawing is as it was when the job began.
    fn is_current(&self, session: &Session) -> bool {
        self.0.revision == session.revision
    }
}

impl Drop for RouteJob {
    fn drop(&mut self) {
        self.0.job.stop();
    }
}

/// Ends a [`Waiter`]'s wait early, from another thread. It ends the wait,
/// not the job.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// A `job_wait` to carry out away from the [`Api`], which can answer other
/// calls meanwhile.
pub struct Waiter {
    job: Named,
    timeout: Duration,
    cancel: Cancel,
}

impl Waiter {
    /// What ends this wait early.
    pub fn cancel(&self) -> Cancel {
        self.cancel.clone()
    }

    /// Wait until the job isn't running, the time is up, or it's cancelled.
    /// `progress` hears the job's status a few times a second, and the last
    /// one, which is the reply.
    pub fn wait(self, progress: &mut dyn FnMut(&JobStatus)) -> JobStatus {
        let end = Instant::now() + self.timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let status = self.job.told(self.job.job.wait(left.min(TICK)));
            progress(&status);
            let over = left.is_zero() || self.cancel.is_cancelled();
            if over || status.state != JobState::Running {
                return status;
            }
        }
    }
}

impl Api {
    pub(crate) fn route(&mut self, args: &RouteArgs) -> ApiResult<JobStatus> {
        let (status, run) = self.begin_route(args)?;
        spawn(run)?;
        Ok(status)
    }

    /// Everything `route` does but the thread, so a test can hold a job
    /// running for as long as it likes.
    pub(crate) fn begin_route(&mut self, args: &RouteArgs) -> ApiResult<(JobStatus, Run)> {
        let session = self.session(&args.session)?;
        session.check_idle()?;
        session.check_revision(args.base_revision)?;
        let engines = engines_named(args.engines.as_deref())?;
        if session.drawing.board_page_index().is_none() {
            return Err(ApiError::not_found("the drawing has no board"));
        }
        let wanted = wanted(session, args)?;
        let job = Job::new(Asked {
            drawing: session.drawing.clone(),
            footprints: session.found_footprints(),
            wanted,
            engines,
            push: args.push_aside,
        });
        let run = job
            .start()
            .ok_or_else(|| ApiError::failed("the job wouldn't start"))?;
        let job = RouteJob(Named {
            id: new_id(),
            session: session.id.clone(),
            revision: session.revision,
            job,
        });
        let status = job.status();
        session.job = Some(job);
        Ok((status, run))
    }

    pub(crate) fn job_status(&self, args: &JobArgs) -> ApiResult<JobStatus> {
        Ok(self.with_job(&args.job)?.1.status())
    }

    pub(crate) fn job_stop(&self, args: &JobArgs) -> ApiResult<JobStatus> {
        let (_, job) = self.with_job(&args.job)?;
        job.0.job.stop();
        Ok(job.status())
    }

    pub(crate) fn job_resume(&self, args: &JobArgs) -> ApiResult<JobStatus> {
        let (status, run) = self.begin_resume(&args.job)?;
        if let Some(run) = run {
            spawn(run)?;
        }
        Ok(status)
    }

    /// Everything `job_resume` does but the thread: no run when the job is
    /// running or done, so a stop that came too late does no harm.
    pub(crate) fn begin_resume(&self, id: &str) -> ApiResult<(JobStatus, Option<Run>)> {
        let (session, job) = self.with_job(id)?;
        let status = job.status();
        if matches!(status.state, JobState::Running | JobState::Done) {
            return Ok((status, None));
        }
        check_current(session, job)?;
        let run = job.0.job.start();
        Ok((job.status(), run))
    }

    /// `job_wait` for the caller to carry out without the `Api`.
    pub fn waiter(&self, args: &JobWaitArgs) -> ApiResult<Waiter> {
        let seconds = args.timeout_s.unwrap_or(WAIT_S);
        if seconds > MOST_WAIT_S {
            return Err(ApiError::bad_argument(format!(
                "`timeout_s` can be {MOST_WAIT_S} at most: call job_wait again to wait longer"
            )));
        }
        Ok(Waiter {
            job: self.with_job(&args.job)?.1 .0.clone(),
            timeout: Duration::from_secs(seconds.into()),
            cancel: Cancel::default(),
        })
    }

    pub(crate) fn candidates(&self, args: &CandidatesArgs) -> ApiResult<CandidateList> {
        let (session, job) = self.with_job(&args.job)?;
        // Before the ways, so a job said to be done has them all.
        let status = job.status();
        let found = job.0.job.found();
        let order = best_first(&found);
        let best = order.first().copied();
        let missed_of = match args.way {
            Some(way) => Some(way_at(&found, way).map(|_| way)?),
            None => best,
        };
        let missed = missed_of.map_or(Vec::new(), |way| missed(&found[way].suggestions));
        Ok(CandidateList {
            job: status.job,
            state: status.state,
            current: job.is_current(session),
            best,
            ways: order.iter().map(|&i| way_row(i, &found[i])).collect(),
            missed_of,
            missed,
        })
    }

    pub(crate) fn lay(&mut self, args: &LayArgs) -> ApiResult<Laid> {
        let library = self.library.clone();
        let (session, job) = self.with_job(&args.job)?;
        session.check_idle()?;
        session.check_revision(args.base_revision)?;
        check_current(session, job)?;
        let mut found = job.0.job.found();
        let way = match args.way {
            Some(way) => way,
            None => *best_first(&found)
                .first()
                .ok_or_else(|| ApiError::not_found("the job has found no way"))?,
        };
        way_at(&found, way)?;
        let chosen = found.swap_remove(way);
        if chosen.routed == 0 {
            return Err(ApiError::bad_argument(format!(
                "way {way} ({}) routed nothing: there's nothing to lay",
                chosen.name
            )));
        }
        let id = session.id.clone();
        let laid = self
            .session(&id)?
            .change(library.as_deref(), |drawing| {
                Ok(Some(suggest::lay(drawing, &chosen.suggestions)))
            })?
            .unwrap_or(0);
        Ok(Laid {
            session: self.info_by_id(&id),
            way,
            name: chosen.name,
            laid,
            missed: chosen.suggestions.len() - laid,
        })
    }

    /// The job with `id`, and its session.
    fn with_job(&self, id: &str) -> ApiResult<(&Session, &RouteJob)> {
        self.sessions
            .iter()
            .find_map(|s| Some((s, s.job.as_ref().filter(|job| job.id() == id)?)))
            .ok_or_else(|| ApiError::not_found(format!("no job {id}")))
    }
}

/// Run `run` on a thread of its own. If there's no thread to be had, `run`
/// is dropped, which marks the job failed.
fn spawn(run: Run) -> ApiResult<()> {
    std::thread::Builder::new()
        .name("ecad-route".into())
        .spawn(move || run.go())
        .map(|_| ())
        .map_err(|e| ApiError::failed(format!("could not start routing: {e}")))
}

/// Refuse the job's ways once the drawing isn't the one they're for.
fn check_current(session: &Session, job: &RouteJob) -> ApiResult<()> {
    if job.is_current(session) {
        return Ok(());
    }
    Err(ApiError::conflict(format!(
        "the drawing has changed since the job began (revision {}, now {}): route again",
        job.0.revision, session.revision
    )))
}

/// The engines with `ids`, in that order; all of them when not given.
fn engines_named(ids: Option<&[String]>) -> ApiResult<Vec<&'static dyn RouteEngine>> {
    let Some(ids) = ids else {
        return Ok(engines().to_vec());
    };
    let known = || {
        let ids: Vec<&str> = engines().iter().map(|e| e.id()).collect();
        ids.join(", ")
    };
    let mut out: Vec<&'static dyn RouteEngine> = Vec::new();
    for id in ids {
        let engine = engines().iter().find(|e| e.id() == id).ok_or_else(|| {
            ApiError::bad_argument(format!("no engine {id}; the engines are {}", known()))
        })?;
        if out.iter().any(|e| e.id() == id) {
            return Err(ApiError::bad_argument(format!(
                "engine {id} is named twice"
            )));
        }
        out.push(*engine);
    }
    if out.is_empty() {
        return Err(ApiError::bad_argument(format!(
            "`engines` names none; the engines are {}",
            known()
        )));
    }
    Ok(out)
}

/// The connections `args` asks for: on a net named, or with an end on a
/// part named; all of them when it names neither.
fn wanted(session: &mut Session, args: &RouteArgs) -> ApiResult<Vec<(End, End)>> {
    let derived = session.derived();
    let net_names: Vec<&str> = derived
        .netlist
        .nets
        .iter()
        .map(|n| n.name.as_str())
        .collect();
    let nets = args.nets.as_deref().unwrap_or_default();
    let parts = args.parts.as_deref().unwrap_or_default();
    if let Some(net) = nets.iter().find(|n| !net_names.contains(&n.as_str())) {
        return Err(ApiError::not_found(format!("no net {net}")));
    }
    if let Some(part) = parts.iter().find(|p| !has_part(session, p)) {
        return Err(ApiError::not_found(format!("no part {part}")));
    }
    let all = args.nets.is_none() && args.parts.is_none();
    let out: Vec<(End, End)> = derived
        .connections
        .list
        .iter()
        .filter(|c| {
            let net = net_names.get(c.net);
            all || net.is_some_and(|name| nets.iter().any(|n| n == name))
                || parts.contains(&c.from.reference)
                || parts.contains(&c.to.reference)
        })
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    if out.is_empty() {
        return Err(ApiError::bad_argument("there's nothing to route"));
    }
    Ok(out)
}

fn has_part(session: &Session, reference: &str) -> bool {
    let parts = session.drawing.pages.iter().flat_map(|page| &page.parts);
    parts
        .filter_map(|part| part.info.as_ref())
        .any(|info| info.reference() == reference)
}

/// Way number `way`, if there is one.
fn way_at(found: &[Candidate], way: usize) -> ApiResult<&Candidate> {
    found.get(way).ok_or_else(|| {
        ApiError::not_found(format!("no way {way}: the job has found {}", found.len()))
    })
}

fn way_row(way: usize, c: &Candidate) -> WayRow {
    WayRow {
        way,
        name: c.name.clone(),
        routed: c.routed,
        unrouted: c.suggestions.len() - c.routed,
        length: c.length,
        vias: c.vias,
        clashes: c.clashes,
        moved: c.moved,
        margin: c.margin,
        score: c.cost().quality,
        summary: c.summary(),
        note: c.cost_note(),
    }
}

/// The connections `suggestions` found no way for, and why.
fn missed(suggestions: &[Suggestion]) -> Vec<MissedRow> {
    let row = |s: &Suggestion| {
        let why = s.result.as_ref().err()?;
        Some(MissedRow {
            from: s.from.label(),
            to: s.to.label(),
            reason: why.reason.clone(),
            at: why.at.map(|p| [p.x, p.y]),
            fix: why.fix.as_ref().map(|fix| fix.label.clone()),
        })
    };
    suggestions.iter().filter_map(row).collect()
}
