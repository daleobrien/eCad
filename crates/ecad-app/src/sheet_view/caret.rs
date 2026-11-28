//! Showing a field being typed into: its text with a blinking caret.

use std::cell::Cell;
use std::rc::Rc;

use super::*;
use crate::render::caret_index_at;
use crate::text_edit::TextEdit;

/// The size of the text in a details field.
pub(crate) const FIELD_FONT: f32 = 14.0;
/// From a details field's left edge to its text: the border and padding.
pub(crate) const FIELD_INSET: f32 = 5.0;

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

/// Where a field's box was last laid out, shared between the box (which
/// records it) and its click handler (which puts the caret under the pointer).
#[derive(Clone, Default)]
pub(crate) struct FieldSpot(Rc<Cell<Option<Bounds<Pixels>>>>);

impl FieldSpot {
    /// An invisible element over its parent, which must be `relative`, that
    /// records where the parent is.
    pub(crate) fn tracker(&self) -> impl IntoElement {
        let cell = self.0.clone();
        canvas(
            move |bounds, _window, _cx| cell.set(Some(bounds)),
            |_bounds, _state, _window, _cx| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The caret position in `text` nearest `pointer`, for a box whose text
    /// starts `inset` pixels in from its left edge.
    pub(crate) fn caret_at(
        &self,
        text: &str,
        pointer: Point<Pixels>,
        inset: f32,
        window: &mut Window,
    ) -> Option<usize> {
        let left: f32 = self.0.get()?.origin.x.into();
        let x: f32 = pointer.x.into();
        Some(caret_index_at(text, FIELD_FONT, x - left - inset, window))
    }
}

impl SheetView {
    /// A click in a details field: start editing `target` with `start`
    /// (unless it already is being edited), then put the caret under the
    /// pointer.
    pub(crate) fn click_field(
        &mut self,
        target: EditTarget,
        spot: &FieldSpot,
        pointer: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        if !self.editing.as_ref().is_some_and(|e| e.target == target) {
            start(self, cx);
        }
        if let Some(edit) = self.editing.as_mut().filter(|e| e.target == target) {
            if let Some(at) = spot.caret_at(edit.buffer.text(), pointer, FIELD_INSET, window) {
                edit.buffer.set_caret(at);
            }
        }
        self.caret_on = true;
        cx.notify();
    }

    /// A click inside the in-place editor on the sheet (or the find box)
    /// moves its caret. Returns whether the click was inside it.
    pub(crate) fn click_in_place_editor(
        &mut self,
        pointer: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(overlay) = self.edit_overlay() else {
            return false;
        };
        let x: f32 = pointer.x.into();
        let y: f32 = pointer.y.into();
        let inside = x >= overlay.x
            && x <= overlay.x + overlay.w
            && y >= overlay.y
            && y <= overlay.y + overlay.h;
        if !inside {
            return false;
        }
        let at = caret_index_at(&overlay.text, overlay.size_px, x - overlay.x - 3.0, window);
        if let Some(edit) = self.editing.as_mut() {
            edit.buffer.set_caret(at);
        }
        self.caret_on = true;
        cx.notify();
        true
    }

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
