//! Showing a field being typed into: its text with a blinking caret.

use super::*;
use crate::text_edit::TextEdit;

/// How long the caret stays on, then off.
const BLINK: Duration = Duration::from_millis(530);

/// Text with the caret drawn between `before` and `after`.
pub(crate) fn caret_text(before: &str, after: &str, caret_on: bool) -> AnyElement {
    let caret = if caret_on {
        rgb(0x1d1d1f)
    } else {
        rgba(0x00000000)
    };
    div()
        .flex()
        .items_center()
        .child(before.to_string())
        .child(div().w(px(1.5)).h(px(15.0)).bg(caret))
        .child(after.to_string())
        .into_any_element()
}

/// A field's contents: `value` as plain text, or, while it is being edited,
/// the text being typed with its caret.
pub(crate) fn edit_text(edit: Option<&TextEdit>, value: String, caret_on: bool) -> AnyElement {
    match edit {
        Some(edit) => {
            let (before, after) = edit.split();
            caret_text(before, after, caret_on)
        }
        None => div().child(value).into_any_element(),
    }
}

impl SheetView {
    /// Keep the caret blinking while something is being typed into, and stop
    /// the timer when nothing is.
    pub(crate) fn update_caret_blink(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_none() && self.dialog.is_none() {
            self.caret_blink = None;
            self.caret_on = true;
            return;
        }
        if self.caret_blink.is_some() {
            return;
        }
        self.caret_blink = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(BLINK).await;
            let alive = cx
                .update(|app| {
                    this.update(app, |view, cx| {
                        view.caret_on = !view.caret_on;
                        cx.notify();
                    })
                    .is_ok()
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        }));
    }
}
