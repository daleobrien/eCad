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
        if self.routing.note_is_timed() {
            return;
        }
        let seen = self.panels.is_open(Activity::Route) || !self.pcb.selection().is_empty();
        if self.routing.note().is_some() && !seen {
            return;
        }
        let Some((turn, note)) = self.routing.time_note() else {
            return;
        };
        let stays = stays_for(note);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stays).await;
            this.update(cx, |view, cx| {
                if view.routing.end_note(turn) {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
