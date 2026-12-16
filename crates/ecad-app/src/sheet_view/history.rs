//! Undo and redo, and saving the window's state after a change.

use super::*;

impl SheetView {
    pub(crate) fn push_undo(&mut self) {
        // Editing from an earlier step: the later ones are kept as a
        // branch to return to (the History card).
        if let Some(tip) = self.redo.first() {
            self.branches.keep(super::timeline_card::Branch {
                from: self.undo.len(),
                steps: self.redo.len(),
                tip: Arc::new(tip.clone()),
                when: std::time::Instant::now(),
            });
        }
        self.undo.push((*self.drawing).clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.routability_before = None;
        self.offered_fix = None;
    }

    pub(crate) fn undo(&mut self) {
        // A move's routes still settling are part of it.
        self.settle_now();
        if let Some(previous) = self.undo.pop() {
            self.redo.push((*self.drawing).clone());
            self.drawing = Arc::new(previous);
            self.after_history();
        }
    }

    pub(crate) fn redo(&mut self) {
        self.settle_now();
        if let Some(next) = self.redo.pop() {
            self.undo.push((*self.drawing).clone());
            self.drawing = Arc::new(next);
            self.after_history();
        }
    }

    pub(crate) fn after_history(&mut self) {
        self.page_index = self
            .page_index
            .min(self.drawing.pages.len().saturating_sub(1));
        self.page_menu = None;
        let ids: HashSet<Uuid> = self
            .drawing
            .pages
            .get(self.page_index)
            .map(|p| p.parts.iter().map(|x| x.id).collect())
            .unwrap_or_default();
        self.selection.retain(|id| ids.contains(id));
        self.hover = None;
        self.drag = Drag::Idle;
        self.editing = None;
        self.wire_cursor = None;
        self.offered_fix = None;
        self.dirty = true;
    }

    /// Write the drawing to its file without touching the window title.
    pub(crate) fn save_window_state(&mut self, window: &Window) {
        let b = window.bounds();
        let x: f32 = b.origin.x.into();
        let y: f32 = b.origin.y.into();
        let w: f32 = b.size.width.into();
        let h: f32 = b.size.height.into();
        let state = (x.round(), y.round(), w.round(), h.round());
        if self.last_bounds == Some(state) {
            return;
        }
        self.last_bounds = Some(state);
        if let Some(dir) = crate::paths::state_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                dir.join("window_state.txt"),
                format!("{} {} {} {}", state.0, state.1, state.2, state.3),
            );
        }
    }
}
