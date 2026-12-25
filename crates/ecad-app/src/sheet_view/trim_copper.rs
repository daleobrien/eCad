//! Trimming dead copper (**Trim Dead Copper** in the Actions card, and after re-routing):
//! tracks that lead nowhere, lone vias and islands (see
//! [`ecad_core::trim`]); and taking every track and via off the board
//! (Edit ▸ Delete All Tracks and Vias…), once a dialog confirms it.

use super::*;
use ecad_core::trim::{clear_tracks_and_vias, trim_dead_copper, Trimmed};
use gpui::PromptLevel;

/// "1 track", "3 vias".
pub(super) fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl SheetView {
    /// Trim the board's dead copper as part of the change being made: no
    /// undo of its own.
    pub(crate) fn trim_in_place(&mut self) -> Trimmed {
        if self.drawing.board_page_index().is_none() {
            return Trimmed::default();
        }
        self.ensure_board_footprints();
        let footprints = self.derived().footprints.clone();
        let mut drawing = (*self.drawing).clone();
        let trimmed = trim_dead_copper(&mut drawing, &footprints);
        if !trimmed.is_empty() {
            self.replace_board_copper(drawing);
        }
        trimmed
    }

    /// Put `drawing` in place of the one shown after its tracks and vias
    /// changed, dropping any that went from the selection.
    pub(super) fn replace_board_copper(&mut self, drawing: Drawing) {
        let kept: HashSet<Uuid> = drawing
            .board_page_index()
            .and_then(|i| drawing.pages[i].board.as_ref())
            .map(|board| {
                let tracks = board.tracks.iter().map(|t| t.id);
                tracks.chain(board.vias.iter().map(|v| v.id)).collect()
            })
            .unwrap_or_default();
        let was: HashSet<Uuid> = self
            .board_ref()
            .map(|board| {
                let tracks = board.tracks.iter().map(|t| t.id);
                tracks.chain(board.vias.iter().map(|v| v.id)).collect()
            })
            .unwrap_or_default();
        self.pcb
            .selection
            .retain(|id| !was.contains(id) || kept.contains(id));
        self.drawing = Arc::new(drawing);
        self.file.dirty = true;
    }

    /// After a re-route: trim what it left dead, in the same undo, and say
    /// so after the routing's note.
    pub(crate) fn trim_after_routing(&mut self) {
        let trimmed = self.trim_in_place();
        if !trimmed.is_empty() {
            let note = self.routing.lay_note.take().unwrap_or_default();
            self.routing.lay_note = Some(format!("{note} {}", trimmed.note()).trim().to_string());
        }
    }

    /// Whether the Actions card has Trim Dead Copper: not while Improve's
    /// board waits to be kept, as a change would drop it.
    pub(super) fn can_trim(&self) -> bool {
        let copper = |b: &ecad_core::board::Board| !b.tracks.is_empty() || !b.vias.is_empty();
        self.routing.improving.is_none() && self.board_ref().is_some_and(copper)
    }

    /// **Trim Dead Copper**: as one undo.
    pub(crate) fn trim_dead_copper(&mut self, cx: &mut Context<Self>) {
        if self.board_ref().is_none() {
            return;
        }
        self.commit_edit(cx);
        let mut trimmed = Trimmed::default();
        self.edit(|this| {
            trimmed = this.trim_in_place();
            !trimmed.is_empty()
        });
        self.routing.lay_note = Some(trimmed.note());
        cx.notify();
    }

    /// Edit ▸ Delete All Tracks and Vias…: asks first.
    pub(crate) fn confirm_delete_all_copper(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(board) = self.board_ref() else {
            return;
        };
        let (tracks, vias) = (board.tracks.len(), board.vias.len());
        if tracks + vias == 0 {
            self.routing.lay_note = Some("No tracks or vias to delete.".into());
            cx.notify();
            return;
        }
        self.commit_edit(cx);
        let detail = format!(
            "{} and {} will go. Undo brings them back.",
            counted(tracks, "track"),
            counted(vias, "via")
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            "Delete every track and via on the board?",
            Some(&detail),
            &["Delete All", "Cancel"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |view, cx| view.delete_all_copper(cx)).ok();
            }
        })
        .detach();
    }

    /// Take every track and via off the board, as one undo.
    pub(super) fn delete_all_copper(&mut self, cx: &mut Context<Self>) {
        // A routing job's result would be for the board as it was.
        self.stop_routing();
        let mut drawing = (*self.drawing).clone();
        let (tracks, vias) = clear_tracks_and_vias(&mut drawing);
        if tracks + vias == 0 {
            return;
        }
        self.edit(|this| {
            this.replace_board_copper(drawing);
            true
        });
        self.routing.lay_note = Some(format!(
            "Deleted {} and {}.",
            counted(tracks, "track"),
            counted(vias, "via")
        ));
        cx.notify();
    }
}
