//! Routes following their parts (P4 part 2). While footprints are dragged,
//! the new router's routes they carry are laid again on a background thread
//! ([`ecad_core::laid::reflow_routes`]) and shown as ghosts, with the old
//! tracks faded, catching up with the drag as it goes. When the move ends
//! (a drag let go, a nudge, a turn or a flip) they're laid again for real,
//! as part of the move's undo.

use std::sync::Weak;

use super::*;
use ecad_core::laid::{reflow_routes, Reflowed};

/// The ghosts, and what they were worked out from.
#[derive(Default)]
pub(crate) struct ReflowState {
    ghosts: Arc<Vec<Reflowed>>,
    made_from: Weak<Drawing>,
    /// Whether a working-out is under way.
    running: bool,
}

impl SheetView {
    /// The footprints a drag is moving, once it has moved them.
    fn dragged_placements(&self) -> Option<HashSet<Uuid>> {
        matches!(self.board_drag, BoardDrag::Move { recorded: true, .. })
            .then(|| self.board_selection.clone())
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
            .reflow
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        if !current && !self.reflow.running {
            self.start_reflow(moved, cx);
        }
        self.reflow.ghosts.clone()
    }

    /// Work out the routes `moved` carries, away from the screen.
    fn start_reflow(&mut self, moved: HashSet<Uuid>, cx: &mut Context<Self>) {
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let made_from = Arc::downgrade(&self.drawing);
        self.reflow.running = true;
        let task = cx
            .background_executor()
            .spawn(async move { reflow_routes(&drawing, &loaded, &moved) });
        cx.spawn(async move |this, cx| {
            let ghosts = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // A drag that ended meanwhile has laid them for real.
                    if view.dragged_placements().is_some() {
                        view.reflow = ReflowState {
                            ghosts: Arc::new(ghosts),
                            made_from,
                            running: false,
                        };
                    } else {
                        view.reflow = ReflowState::default();
                    }
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    /// After footprints `moved` moved: lay the routes they carry again, in
    /// place, as part of the move's undo.
    pub(crate) fn reflow_moved(&mut self, moved: &HashSet<Uuid>) {
        self.reflow = ReflowState::default();
        if moved.is_empty() || !self.carries_routes(moved) {
            return;
        }
        let derived = self.derived();
        let reflowed = reflow_routes(&self.drawing, &derived.footprints, moved);
        if reflowed.is_empty() {
            return;
        }
        let Some(page) = self.drawing.board_page_index() else {
            return;
        };
        self.dirty = true;
        if let Some(board) = Arc::make_mut(&mut self.drawing).pages[page].board.as_mut() {
            board.apply_reflows(&reflowed);
        }
    }
}
