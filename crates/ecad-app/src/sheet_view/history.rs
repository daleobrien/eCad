//! Undo and redo over core's [`ecad_core::history::History`], with the
//! window's own part (dirty, the History card's branches, what's picked),
//! and saving the window's state after a change.
//!
//! [`SheetView::edit`] is the way to make a change as one undo step.

use super::*;

impl SheetView {
    /// Make an edit as one undo step. `change` says whether it changed
    /// anything; when it didn't, the drawing, the steps to redo and the
    /// unsaved mark stay as they were.
    ///
    /// A drag, which changes the drawing again and again in one step, calls
    /// [`Self::push_undo`] at its first move instead.
    pub(crate) fn edit(&mut self, change: impl FnOnce(&mut Self) -> bool) -> bool {
        let (before, dirty) = (self.drawing.clone(), self.file.is_dirty());
        let changed = change(self);
        if changed {
            self.record(Arc::unwrap_or_clone(before));
        } else {
            self.drawing = before;
            self.file.nothing_edited(dirty);
        }
        changed
    }

    /// Keep the drawing as it is now as a step to undo to, before a change.
    pub(crate) fn push_undo(&mut self) {
        self.record((*self.drawing).clone());
    }

    /// Keep `before` as the step to undo to.
    fn record(&mut self, before: Drawing) {
        // Editing from an earlier step: the later ones are kept as a
        // branch to return to (the History card).
        if let Some(tip) = self.history.redo.first() {
            self.timeline.keep_branch(super::timeline_card::Branch {
                from: self.history.undo.len(),
                steps: self.history.redo.len(),
                tip: Arc::new(tip.clone()),
                when: web_time::Instant::now(),
            });
        }
        self.history.push(before);
        self.file.mark_dirty();
        self.routing.forget_move();
        self.design_check.withdraw_fix();
    }

    pub(crate) fn undo(&mut self) {
        // A move's routes still settling are part of it.
        self.settle_now();
        if let Some(previous) = self.history.undo(&self.drawing) {
            self.drawing = Arc::new(previous);
            self.after_history();
        }
    }

    pub(crate) fn redo(&mut self) {
        self.settle_now();
        if let Some(next) = self.history.redo(&self.drawing) {
            self.drawing = Arc::new(next);
            self.after_history();
        }
    }

    pub(crate) fn after_history(&mut self) {
        self.page_index = self
            .page_index
            .min(self.drawing.pages.len().saturating_sub(1));
        self.menus.close_page();
        self.pcb.pick_edge_part(None);
        let ids: HashSet<Uuid> = self
            .drawing
            .pages
            .get(self.page_index)
            .map(|p| p.parts.iter().map(|x| x.id).collect())
            .unwrap_or_default();
        self.schematic.now_there(&ids);
        self.typing.drop_edit();
        if let Some(line) = self.hand.wire_mut() {
            line.cursor = None;
        }
        self.design_check.withdraw_fix();
        self.file.mark_dirty();
    }
}

/// The window's bounds as last kept in the state folder, to open at next
/// time.
#[derive(Default)]
pub(crate) struct WindowState(Option<(f32, f32, f32, f32)>);

impl WindowState {
    /// Keep `window`'s bounds, if they've changed.
    pub(super) fn save(&mut self, window: &Window) {
        let b = window.bounds();
        let x: f32 = b.origin.x.into();
        let y: f32 = b.origin.y.into();
        let w: f32 = b.size.width.into();
        // As it's opened: without the title bar, or it'd grow each launch.
        let h: f32 = (b.size.height - crate::windows::title_bar(window)).into();
        let state = (x.round(), y.round(), w.round(), h.round());
        if self.0 == Some(state) {
            return;
        }
        self.0 = Some(state);
        if let Some(dir) = crate::paths::state_dir() {
            let _ = ecad_core::disk::create_dir_all(&dir);
            let _ = ecad_core::disk::write(
                dir.join("window_state.txt"),
                format!("{} {} {} {}", state.0, state.1, state.2, state.3),
            );
        }
    }
}
