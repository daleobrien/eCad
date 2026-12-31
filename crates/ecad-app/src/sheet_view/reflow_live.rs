//! Routes following their parts (P4 part 2). While footprints are dragged,
//! the new router's routes they carry are laid again on a background thread
//! ([`ecad_core::laid::reflow_routes`]) and shown as ghosts, with the old
//! tracks faded, catching up with the drag as it goes. When the move ends
//! (a drag let go, a nudge, a turn or a flip) they're laid again for real,
//! as part of the move's undo: at once from the ghosts if they're up to
//! date, else worked out away from the screen (moves made meanwhile join
//! in, and it starts again if the board changes before it's done). Settling
//! that takes a while with the window in the background posts a
//! notification (`job_notice.rs`).

use std::sync::Weak;
use web_time::Instant;

use super::*;
use ecad_core::laid::{reflow_routes, Reflowed};

/// The ghosts, and what they were worked out from.
#[derive(Default)]
pub(crate) struct ReflowState {
    ghosts: Arc<Vec<Reflowed>>,
    made_from: Weak<Drawing>,
    /// Whether a working-out is under way.
    running: bool,
    /// Footprints moved whose routes are still to be laid again for real.
    settling: HashSet<Uuid>,
    /// Whether that's being worked out.
    settle_running: bool,
}

impl SheetView {
    /// The footprints a drag is moving or turning, once it has.
    pub(crate) fn dragged_placements(&self) -> Option<HashSet<Uuid>> {
        matches!(
            self.pcb.drag,
            BoardDrag::Move { recorded: true, .. } | BoardDrag::Turn { recorded: true, .. }
        )
        .then(|| self.pcb.selection.clone())
    }

    /// Whether moving `moved` might carry any of the board's routes, or
    /// land on one: whether there are routes, and something moved.
    fn carries_routes(&self, moved: &HashSet<Uuid>) -> bool {
        !moved.is_empty()
            && self
                .drawing
                .board_page_index()
                .and_then(|page| self.drawing.pages[page].board.as_ref())
                .is_some_and(|board| !board.routes.is_empty())
    }

    /// The routes the drag going carries, laid again where they'd go, as
    /// last worked out; a new working-out starts when the drag has moved on
    /// and none is running.
    pub(crate) fn reflow_ghosts(&mut self, cx: &mut Context<Self>) -> Arc<Vec<Reflowed>> {
        // Copper the route going pushes aside shows the same way.
        if let Some(ghosts) = self.shove_ghosts().filter(|g| !g.is_empty()) {
            return Arc::new(ghosts);
        }
        // A route being dragged shows the same way.
        if let Some(ghost) = self.nudge_ghost(cx) {
            return ghost;
        }
        let Some(moved) = self.dragged_placements() else {
            return Arc::default();
        };
        if !self.carries_routes(&moved) {
            return Arc::default();
        }
        let current = self
            .routing
            .reflow
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        if !current && !self.routing.reflow.running {
            self.start_reflow(moved, cx);
        }
        self.routing.reflow.ghosts.clone()
    }

    /// Work out the routes `moved` carries, away from the screen.
    fn start_reflow(&mut self, moved: HashSet<Uuid>, cx: &mut Context<Self>) {
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let made_from = Arc::downgrade(&self.drawing);
        self.routing.reflow.running = true;
        let task = cx
            .background_executor()
            .spawn(async move { reflow_routes(&drawing, &loaded, &moved) });
        cx.spawn(async move |this, cx| {
            let ghosts = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // A drag that ended meanwhile has laid them for real.
                    if view.dragged_placements().is_some() {
                        view.routing.reflow.ghosts = Arc::new(ghosts);
                        view.routing.reflow.made_from = made_from;
                        view.routing.reflow.running = false;
                    } else {
                        view.routing.reflow.ghosts = Arc::default();
                        view.routing.reflow.made_from = Weak::new();
                        view.routing.reflow.running = false;
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// After footprints `moved` moved: lay the routes they carry again, in
    /// place, as part of the move's undo; from the drag's ghosts if they
    /// were worked out for the board as it is, else away from the screen.
    pub(crate) fn reflow_moved(&mut self, moved: &HashSet<Uuid>, cx: &mut Context<Self>) {
        let ghosts = std::mem::take(&mut self.routing.reflow.ghosts);
        let fresh = !self.routing.reflow.running
            && self
                .routing
                .reflow
                .made_from
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        self.routing.reflow.made_from = Weak::new();
        self.routing.reflow.running = false;
        if moved.is_empty() || !self.carries_routes(moved) {
            return;
        }
        // Nothing else to settle: the drag's ghosts are the answer.
        if fresh && self.routing.reflow.settling.is_empty() {
            self.apply_reflowed(&ghosts);
            return;
        }
        self.routing.reflow.settling.extend(moved.iter().copied());
        if !self.routing.reflow.settle_running {
            self.start_settle(Instant::now(), cx);
        }
    }

    /// Work out the routes the footprints waiting to settle carry, away
    /// from the screen, and lay them when done. `since` is when settling
    /// began (before any start again), for the notification.
    fn start_settle(&mut self, since: Instant, cx: &mut Context<Self>) {
        let moved = self.routing.reflow.settling.clone();
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let made_from = Arc::downgrade(&self.drawing);
        self.routing.reflow.settle_running = true;
        let task = cx
            .background_executor()
            .spawn(async move { reflow_routes(&drawing, &loaded, &moved) });
        cx.spawn(async move |this, cx| {
            let reflowed = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.routing.reflow.settle_running = false;
                    // Put away meanwhile (an undo).
                    if view.routing.reflow.settling.is_empty() {
                        return;
                    }
                    let current = made_from
                        .upgrade()
                        .is_some_and(|d| Arc::ptr_eq(&d, &view.drawing));
                    if current {
                        view.routing.reflow.settling.clear();
                        view.apply_reflowed(&reflowed);
                        if !reflowed.is_empty() {
                            let body = job_notice::reflow_body(reflowed.len());
                            view.tell_job_done("Settling routes", since.elapsed(), body, cx);
                        }
                    } else {
                        // The board changed first: again, on it as it is.
                        view.start_settle(since, cx);
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Put `reflowed` on the board, with no undo of its own.
    fn apply_reflowed(&mut self, reflowed: &[Reflowed]) {
        if reflowed.is_empty() {
            return;
        }
        let Some(page) = self.drawing.board_page_index() else {
            return;
        };
        self.file.dirty = true;
        if let Some(board) = Arc::make_mut(&mut self.drawing).pages[page].board.as_mut() {
            board.apply_reflows(reflowed);
        }
    }

    /// Lay the routes waiting to settle now, on the screen's time: before
    /// an undo or redo, or when the next step needs them in place.
    pub(crate) fn settle_now(&mut self) {
        if self.routing.reflow.settling.is_empty() {
            return;
        }
        let moved = std::mem::take(&mut self.routing.reflow.settling);
        let derived = self.derived();
        let reflowed = reflow_routes(&self.drawing, &derived.footprints, &moved);
        self.apply_reflowed(&reflowed);
    }
}
