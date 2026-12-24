//! Checking the swaps the ratsnest suggests, away from the screen: each is
//! made on a copy of the board and what it opens routed again
//! ([`SwapsJudged`]), so the Swaps list has only those that
//! leave the whole board better.
//!
//! A trial belongs to what's worked out from the drawing ([`Derived`]), so
//! any change drops it, which stops its work, and the next look at the list
//! starts another once the board has been still for a moment.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use super::swap_card::SHOWN;
use super::*;
use ecad_core::suggest::job::engine_order;
use ecad_core::suggest::{SwapsJudged, Worthy};
use ecad_core::swaps::Suggestion;

/// How long the board is still before its swaps are checked.
const STILL: Duration = Duration::from_millis(400);
/// How often the list catches up with the check.
const TICK: Duration = Duration::from_millis(100);

/// A check going, or done; dropping it stops it.
#[derive(Default)]
pub(crate) struct SwapTrial {
    found: Arc<Mutex<SwapsJudged>>,
    stop: Arc<AtomicBool>,
}

impl Drop for SwapTrial {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl SheetView {
    /// Those of `list`, the swaps suggested now, found so far to leave the
    /// whole board better, best first, up to [`SHOWN`]; and while there are
    /// more to check, how many have been. Starts the check if need be,
    /// unless something is being dragged or routed.
    pub(super) fn worthy_swaps(
        &self,
        list: &[Suggestion],
        cx: &mut Context<Self>,
    ) -> (Vec<Worthy>, Option<usize>) {
        let derived = self.derived();
        let mut trial = derived.swap_trial.borrow_mut();
        let busy = self.routing_job.is_some()
            || !matches!(self.drag, Drag::Idle)
            || !matches!(self.board_drag, BoardDrag::Idle);
        if trial.is_none() && !busy {
            *trial = Some(self.start_swap_trial(Arc::new(list.to_vec()), cx));
        }
        let found = trial.as_ref().and_then(|t| t.found.lock().ok());
        let found = found.map(|f| f.clone()).unwrap_or_default();
        let checking = (!found.done(list, SHOWN)).then_some(found.checked);
        (found.kept, checking)
    }

    fn start_swap_trial(&self, list: Arc<Vec<Suggestion>>, cx: &mut Context<Self>) -> SwapTrial {
        let trial = SwapTrial::default();
        let (found, stop) = (trial.found.clone(), trial.stop.clone());
        // Not held while waiting: an edit would have to copy the drawing.
        let made_from = Arc::downgrade(&self.drawing);
        let footprints = self.derived().footprints.clone();
        let engines = engine_order(self.route_engine());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STILL).await;
            let Some(drawing) = made_from.upgrade() else {
                return;
            };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let (work, halt) = (found.clone(), stop.clone());
            let judging = list.clone();
            cx.background_executor()
                .spawn(async move {
                    let mut go_on = |_| !halt.load(Ordering::Relaxed);
                    let mut tell = |judged: &SwapsJudged| {
                        if let Ok(mut found) = work.lock() {
                            *found = judged.clone();
                        }
                    };
                    SwapsJudged::default().carry_on(
                        &drawing,
                        &footprints,
                        &engines,
                        &judging,
                        SHOWN,
                        &mut go_on,
                        &mut tell,
                    );
                })
                .detach();
            let mut shown = 0;
            loop {
                cx.background_executor().timer(TICK).await;
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let (judged, done) = found
                    .lock()
                    .map_or((0, true), |f| (f.checked, f.done(&list, SHOWN)));
                if judged != shown || done {
                    shown = judged;
                    let told = cx.update(|app| this.update(app, |_, cx| cx.notify()).is_ok());
                    if !told || done {
                        return;
                    }
                }
            }
        })
        .detach();
        trial
    }
}
