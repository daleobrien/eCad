//! Showing a field being typed into: its text with a blinking caret and any
//! selection, and putting the caret where the pointer clicks or drags.
//!
//! The text is laid out once, as a whole line, and the caret and selection are
//! drawn over it at the letters' real positions, so the letters never shift
//! as the caret moves, and a click lands between the right two letters.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::render::caret_index_at;
use crate::text_edit::{KeyMods, TextEdit};

/// The size of the text in a details field.
pub(crate) const FIELD_FONT: f32 = 14.0;
/// From a details field's left edge to its text: the border and padding.
pub(crate) const FIELD_INSET: f32 = 5.0;

/// How long the caret stays on, then off.
const BLINK: Duration = Duration::from_millis(530);

/// Text with the caret drawn between `before` and `after`.
pub(crate) fn caret_text(before: &str, after: &str, caret_on: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .child(before.to_string())
        .child(caret_bar(caret_on))
        .child(after.to_string())
        .into_any_element()
}

/// The caret: a thin bar drawn over the gap between two letters. It takes
/// up no width itself, so showing it (or moving it) never shifts the text.
fn caret_bar(caret_on: bool) -> Div {
    let color = if caret_on {
        rgb(0x1d1d1f)
    } else {
        rgba(0x00000000)
    };
    div().relative().w(px(0.0)).h(px(15.0)).child(
        div()
            .absolute()
            .top(px(0.0))
            .left(px(-0.75))
            .w(px(1.5))
            .h_full()
            .bg(color),
    )
}

/// The colour behind selected text.
pub(crate) const SELECTION_BG: u32 = 0xb4d5fe;

/// A field's contents: `value` as plain text, or, while it is being edited,
/// the text being typed with its caret and any selection. `spot` remembers
/// where the text was drawn, for the field's mouse handlers.
pub(crate) fn edit_text(
    edit: Option<&TextEdit>,
    value: String,
    caret_on: bool,
    spot: &FieldSpot,
) -> AnyElement {
    match edit {
        Some(edit) => field_text(edit, caret_on, spot),
        None => div().child(value).into_any_element(),
    }
}

/// The text being edited, painted as one line with the selection behind it
/// and the caret over it. An invisible copy of the text sizes the element,
/// so it takes the same room as the plain text does.
fn field_text(edit: &TextEdit, caret_on: bool, spot: &FieldSpot) -> AnyElement {
    let text = edit.text().to_string();
    let caret = edit.caret();
    let selection = edit.selection();
    let line_cell = spot.line.clone();
    let sizer = if text.is_empty() {
        " ".to_string()
    } else {
        text.clone()
    };
    div()
        .relative()
        .child(div().text_color(rgba(0x00000000)).child(sizer))
        .child(
            canvas(
                |_bounds, _window, _cx| (),
                move |bounds, _state, window, cx| {
                    let style = window.text_style();
                    let size = style.font_size.to_pixels(window.rem_size());
                    let height = window.line_height();
                    let run = style.to_run(text.len());
                    let line = window.text_system().shape_line(
                        SharedString::from(text),
                        size,
                        std::slice::from_ref(&run),
                        None,
                    );
                    let origin = bounds.origin;
                    if let Some((start, end)) = selection {
                        let from = line.x_for_index(start);
                        let to = line.x_for_index(end);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(origin.x + from, origin.y),
                                size_of(to - from, height),
                            ),
                            rgb(SELECTION_BG),
                        ));
                    }
                    let _ = line.paint(origin, height, window, cx);
                    if caret_on {
                        let x = origin.x + line.x_for_index(caret) - px(0.75);
                        window.paint_quad(fill(
                            Bounds::new(point(x, origin.y), size_of(px(1.5), height)),
                            rgb(0x1d1d1f),
                        ));
                    }
                    *line_cell.borrow_mut() = Some((origin, line));
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

/// A size `w` wide and `h` high (GPUI's `size`, named apart from the many
/// local `size` variables).
fn size_of(w: Pixels, h: Pixels) -> Size<Pixels> {
    size(w, h)
}

/// ⌘C, ⌘X and ⌘V (Ctrl elsewhere) in a field being edited: copy or cut the
/// selection, or paste over it. Returns whether `key` was one of them.
pub(crate) fn clipboard_key(key: &str, secondary: bool, edit: &mut TextEdit, cx: &mut App) -> bool {
    if !secondary {
        return false;
    }
    match key {
        "c" => {
            if let Some(text) = edit.selected_text() {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            }
        }
        "x" => {
            if let Some(text) = edit.cut() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }
        "v" => {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                edit.insert(&text);
            }
        }
        _ => return false,
    }
    true
}

/// The modifiers of a key press, as [`TextEdit::key`] wants them.
pub(crate) fn key_mods(modifiers: &Modifiers) -> KeyMods {
    KeyMods {
        alt: modifiers.alt,
        secondary: modifiers.secondary(),
        shift: modifiers.shift,
    }
}

/// A click at text offset `at`: a plain click puts the caret there, a
/// shift-click selects to there, a double-click selects the word and a
/// triple-click everything.
pub(crate) fn click_text(edit: &mut TextEdit, at: usize, ev: &MouseDownEvent) {
    match ev.click_count {
        2 => edit.select_word_at(at),
        n if n >= 3 => edit.select_all(),
        _ if ev.modifiers.shift => edit.extend_to(at),
        _ => edit.set_caret(at),
    }
}

/// A line of text as laid out and painted: where it starts, and the layout.
type DrawnLine = (Point<Pixels>, ShapedLine);

/// Where a field's text was last drawn, shared between the field (which
/// records it as it paints) and its mouse handlers (which put the caret under
/// the pointer).
#[derive(Clone)]
pub(crate) struct FieldSpot {
    /// The field's box, for a click before it is being edited.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// From the box's left edge to where its text starts.
    inset: f32,
    /// The text as last laid out while being edited, and where it was drawn.
    line: Rc<RefCell<Option<DrawnLine>>>,
}

impl Default for FieldSpot {
    /// For a details field: its text starts past the border and padding.
    fn default() -> Self {
        Self::with_inset(FIELD_INSET)
    }
}

impl FieldSpot {
    /// For a box whose text starts `inset` pixels in from its left edge.
    pub(crate) fn with_inset(inset: f32) -> Self {
        Self {
            bounds: Rc::default(),
            inset,
            line: Rc::default(),
        }
    }

    /// An invisible element over its parent, which must be `relative`, that
    /// records where the parent is.
    pub(crate) fn tracker(&self) -> impl IntoElement {
        let cell = self.bounds.clone();
        canvas(
            move |bounds, _window, _cx| cell.set(Some(bounds)),
            |_bounds, _state, _window, _cx| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The caret position in `text` nearest `pointer`: between the letters as
    /// they were drawn, once the field is being edited, or measured from the
    /// box's edge for the click that starts editing.
    pub(crate) fn caret_at(
        &self,
        text: &str,
        pointer: Point<Pixels>,
        window: &mut Window,
    ) -> Option<usize> {
        if let Some((origin, line)) = self.line.borrow().as_ref() {
            return Some(
                line.closest_index_for_x(pointer.x - origin.x)
                    .min(text.len()),
            );
        }
        let left: f32 = self.bounds.get()?.origin.x.into();
        let x: f32 = pointer.x.into();
        Some(caret_index_at(
            text,
            FIELD_FONT,
            x - left - self.inset,
            window,
        ))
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
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        if !self.editing.as_ref().is_some_and(|e| e.target == target) {
            start(self, cx);
        }
        if let Some(edit) = self.editing.as_mut().filter(|e| e.target == target) {
            if let Some(at) = spot.caret_at(edit.buffer.text(), ev.position, window) {
                click_text(&mut edit.buffer, at, ev);
            }
        }
        self.caret_on = true;
        cx.notify();
    }

    /// Dragging in a field being edited selects from where the button went
    /// down to the pointer.
    pub(crate) fn drag_field(
        &mut self,
        target: EditTarget,
        spot: &FieldSpot,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(edit) = self.editing.as_mut().filter(|e| e.target == target) else {
            return;
        };
        if let Some(at) = spot.caret_at(edit.buffer.text(), ev.position, window) {
            if at != edit.buffer.caret() {
                edit.buffer.extend_to(at);
                self.caret_on = true;
                cx.notify();
            }
        }
    }

    /// Dragging after a click in the in-place editor selects to the pointer.
    /// Returns whether such a drag is going on.
    pub(crate) fn drag_in_place_editor(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.text_drag {
            return false;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            self.text_drag = false;
            return false;
        }
        if let Some(overlay) = self.edit_overlay() {
            let x: f32 = ev.position.x.into();
            let at = caret_index_at(&overlay.text, overlay.size_px, x - overlay.x - 3.0, window);
            if let Some(edit) = self.editing.as_mut() {
                if at != edit.buffer.caret() {
                    edit.buffer.extend_to(at);
                    self.caret_on = true;
                    cx.notify();
                }
            }
        }
        true
    }

    /// A click inside the in-place editor on the sheet (or the find box)
    /// moves its caret. Returns whether the click was inside it.
    pub(crate) fn click_in_place_editor(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(overlay) = self.edit_overlay() else {
            return false;
        };
        let x: f32 = ev.position.x.into();
        let y: f32 = ev.position.y.into();
        let inside = x >= overlay.x
            && x <= overlay.x + overlay.w
            && y >= overlay.y
            && y <= overlay.y + overlay.h;
        if !inside {
            return false;
        }
        let at = caret_index_at(&overlay.text, overlay.size_px, x - overlay.x - 3.0, window);
        if let Some(edit) = self.editing.as_mut() {
            click_text(&mut edit.buffer, at, ev);
        }
        self.text_drag = true;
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
