//! What came of the last action ("Routed 3.", or why it did nothing) shows
//! under the Actions card's buttons, and in the details of what's selected,
//! for a few seconds and then goes.

use std::time::Duration;

use super::*;

/// How long `note` stays: long enough to read it.
pub(super) fn stays_for(note: &str) -> Duration {
    Duration::from_millis(4000 + 60 * note.chars().count() as u64)
}

impl SheetView {
    /// Start the time of a note not timed yet, once it can be seen. Called
    /// as the view is drawn.
    pub(super) fn time_note(&mut self, cx: &mut Context<Self>) {
        if self.note_timed == self.lay_note {
            return;
        }
        let seen = self.activity_open(Activity::Route) || !self.board_selection.is_empty();
        if self.lay_note.is_some() && !seen {
            return;
        }
        self.note_timed = self.lay_note.clone();
        self.note_turn += 1;
        let Some(note) = self.lay_note.as_deref() else {
            return;
        };
        let (turn, stays) = (self.note_turn, stays_for(note));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stays).await;
            this.update(cx, |view, cx| {
                // Another may have come since.
                if view.note_turn == turn && view.note_timed == view.lay_note {
                    view.lay_note = None;
                    view.note_timed = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
