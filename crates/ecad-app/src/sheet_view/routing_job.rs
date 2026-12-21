//! The routing runner: routing that takes a while (Suggest, Sketch, the
//! Connections card's Route buttons, Re-route, Tab, letting go of a route
//! drag) runs away from the screen, one job at a time, so the window never
//! stops answering. The toolbar shows the job going: what it is, how far
//! it's got and a **Stop** button, unless the card that started it shows
//! that itself (Route's run, [`SheetView::run_routing_at`]). When it finishes, its result is used
//! only if the board is still as it was when it started; a job started
//! while another runs stops the other. One that ran a while and ends with
//! its window in the background posts a notification (`job_notice.rs`).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Weak};
use std::time::{Duration, Instant};

use super::segmented::action_button;
use super::*;

/// How often the screen catches up with a job going.
const TICK: Duration = Duration::from_millis(80);

/// What a job can see and say while it runs: how far it's got, and
/// whether it has been stopped.
#[derive(Clone, Default)]
pub(crate) struct Progress {
    done: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Progress {
    /// One more piece done.
    pub(crate) fn step(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    /// Whether it has been told to stop.
    pub(crate) fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub(crate) fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }
}

/// The job running.
pub(crate) struct RoutingJob {
    label: String,
    /// How many pieces it has (0 when it can't say).
    total: usize,
    progress: Progress,
    id: u64,
    /// Whether the card that started it shows its progress, so the
    /// toolbar doesn't (Route's run, on its button).
    in_card: bool,
}

impl SheetView {
    /// Run `work` away from the screen as the routing job, `label`
    /// saying what it is and `total` how many pieces it has (it calls
    /// [`Progress::step`] after each), stopping any job going. When it's
    /// done, `apply` gets its result, and whether the board is still as it
    /// was when it started (unless it was stopped for another job).
    pub(crate) fn run_routing<T: Send + 'static>(
        &mut self,
        label: impl Into<String>,
        total: usize,
        work: impl FnOnce(&Progress) -> T + Send + 'static,
        apply: impl FnOnce(&mut SheetView, T, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.run_routing_at(label, total, (0, false), work, apply, cx);
    }

    /// [`Self::run_routing`], its progress starting at `start` pieces done
    /// (carrying on from where an earlier run stopped), and with `in_card`
    /// shown by the card that started it instead of the toolbar.
    pub(crate) fn run_routing_at<T: Send + 'static>(
        &mut self,
        label: impl Into<String>,
        total: usize,
        (start, in_card): (usize, bool),
        work: impl FnOnce(&Progress) -> T + Send + 'static,
        apply: impl FnOnce(&mut SheetView, T, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.stop_routing();
        self.routing_jobs += 1;
        let id = self.routing_jobs;
        let progress = Progress::default();
        progress.done.store(start, Ordering::Relaxed);
        self.routing_job = Some(RoutingJob {
            label: label.into(),
            total,
            progress: progress.clone(),
            id,
            in_card,
        });
        let made_from: Weak<Drawing> = Arc::downgrade(&self.drawing);
        let result: Arc<Mutex<Option<T>>> = Arc::default();
        let finished = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        {
            let (result, finished) = (result.clone(), finished.clone());
            cx.background_executor()
                .spawn(async move {
                    let out = work(&progress);
                    if let Ok(mut slot) = result.lock() {
                        *slot = Some(out);
                    }
                    finished.store(true, Ordering::Release);
                })
                .detach();
        }
        let mut apply = Some(apply);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(TICK).await;
            let done = finished.load(Ordering::Acquire);
            let alive = cx.update(|app| {
                this.update(app, |view, cx| {
                    let ours = view.routing_job.as_ref().is_some_and(|j| j.id == id);
                    if done && ours {
                        let job = view.routing_job.take();
                        let note_before = view.lay_note.clone();
                        let out = result.lock().ok().and_then(|mut slot| slot.take());
                        let current = made_from
                            .upgrade()
                            .is_some_and(|d| Arc::ptr_eq(&d, &view.drawing));
                        if let (Some(out), Some(apply)) = (out, apply.take()) {
                            apply(view, out, current, cx);
                        }
                        if let Some(job) = job {
                            let body = job_notice::notice_body(
                                note_before.as_deref(),
                                view.lay_note.as_deref(),
                            );
                            view.tell_job_done(&job.label, started.elapsed(), body, cx);
                        }
                    }
                    cx.notify();
                    ours && !done
                })
                .unwrap_or(false)
            });
            if !alive {
                break;
            }
        })
        .detach();
    }

    /// Tell the job going, if any, to stop; it's forgotten (what it found
    /// is dropped).
    pub(crate) fn stop_routing(&mut self) {
        if let Some(job) = self.routing_job.take() {
            job.progress.stop.store(true, Ordering::Relaxed);
        }
        // Candidates coming in stop where they are.
        self.candidates_stopped();
        // Suggestions coming in stop where they are.
        if let Some(s) = self.suggesting.as_mut() {
            s.stopped();
        }
    }

    /// The toolbar's view of the job going: what, how far, and Stop.
    pub(crate) fn routing_status(&self, cx: &mut Context<Self>) -> Option<Div> {
        let job = self.routing_job.as_ref().filter(|j| !j.in_card)?;
        let done = job.progress.done().min(job.total);
        let text = if job.total > 1 {
            format!(
                "{} {} of {}",
                job.label,
                (done + 1).min(job.total),
                job.total
            )
        } else {
            format!("{}…", job.label)
        };
        let width = 90.0;
        let filled = if job.total > 0 {
            width * done as f32 / job.total as f32
        } else {
            0.0
        };
        let bar = div()
            .w(px(width))
            .h(px(5.0))
            .rounded(px(3.0))
            .bg(rgb(palette::TRACK_BG))
            .child(
                div()
                    .w(px(filled))
                    .h_full()
                    .rounded(px(3.0))
                    .bg(rgb(palette::ACCENT)),
            );
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .text_color(rgb(palette::TEXT_QUIET))
                .child(text)
                .child(bar)
                .child(action_button(
                    cx,
                    "routing-stop",
                    "Stop",
                    false,
                    |this, cx| this.stop_job(cx),
                )),
        )
    }

    /// How far the job a card shows has got: pieces done, and of how many.
    pub(crate) fn card_job_progress(&self) -> Option<(usize, usize)> {
        let job = self.routing_job.as_ref().filter(|j| j.in_card)?;
        Some((job.progress.done().min(job.total), job.total))
    }

    /// **Stop**: stop the job going, keeping what it has handed over so
    /// far (suggestions shown stay).
    fn stop_job(&mut self, cx: &mut Context<Self>) {
        self.stop_routing();
        self.lay_note = Some("Stopped.".into());
        cx.notify();
    }
}
