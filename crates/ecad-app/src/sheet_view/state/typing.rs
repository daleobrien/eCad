//! What's being typed in place, on the sheet or in a card: the field and
//! its text, the caret's blinking, and a drag selecting text. The command
//! palette, the examples and the library's search box have texts of their
//! own, but blink by the same caret.

#[cfg(any(target_family = "wasm", test))]
use std::ops::Range;

use gpui::Task;

use crate::sheet_view::types::{EditState, EditTarget};
use crate::text_edit::TextEdit;

/// What's being typed in place.
pub(crate) struct Typing {
    edit: Option<EditState>,
    /// A drag that began in the in-place editor is selecting text.
    selecting: bool,
    /// Text a browser is still composing, in the box being typed into.
    #[cfg(any(target_family = "wasm", test))]
    composed: Option<Range<usize>>,
    /// What a field of several parts showed when typing into it began
    /// (empty when mixed), so leaving it unchanged changes nothing.
    parts_field_was: Option<String>,
    /// Whether the text caret is showing (it blinks while typing).
    caret_on: bool,
    blink: Option<Task<()>>,
}

impl Typing {
    /// Nothing being typed.
    pub(crate) fn new() -> Self {
        Self {
            edit: None,
            selecting: false,
            #[cfg(any(target_family = "wasm", test))]
            composed: None,
            parts_field_was: None,
            caret_on: true,
            blink: None,
        }
    }

    // MARK: - The field

    /// The field being typed into, and its text.
    pub(crate) fn edit(&self) -> Option<&EditState> {
        self.edit.as_ref()
    }

    pub(crate) fn is_on(&self) -> bool {
        self.edit.is_some()
    }

    /// The text being typed into `target`, if that's the field.
    pub(crate) fn text_of(&self, target: EditTarget) -> Option<&TextEdit> {
        let edit = self.edit.as_ref().filter(|edit| edit.target == target);
        edit.map(|edit| &edit.buffer)
    }

    /// The text being typed, to type in or move its caret.
    pub(crate) fn text_mut(&mut self) -> Option<&mut TextEdit> {
        self.edit.as_mut().map(|edit| &mut edit.buffer)
    }

    /// The same, if it's `target`'s.
    pub(crate) fn text_of_mut(&mut self, target: EditTarget) -> Option<&mut TextEdit> {
        let edit = self.edit.as_mut().filter(|edit| edit.target == target);
        edit.map(|edit| &mut edit.buffer)
    }

    /// Start typing into `target`, from `text`. What was being typed into
    /// another is dropped.
    pub(crate) fn begin(&mut self, target: EditTarget, text: TextEdit) {
        self.edit = Some(EditState {
            target,
            buffer: text,
        });
    }

    /// Start typing into a field of several parts, which shows `was`.
    pub(crate) fn begin_parts_field(&mut self, target: EditTarget, was: String) {
        self.parts_field_was = Some(was.clone());
        self.begin(target, TextEdit::new(was));
    }

    /// Whether `value` is what a field of several parts showed when typing
    /// into it began. Asked once.
    pub(crate) fn parts_field_kept(&mut self, value: &str) -> bool {
        self.parts_field_was.take().as_deref() == Some(value)
    }

    /// Stop, dropping what was typed.
    pub(crate) fn drop_edit(&mut self) {
        self.edit = None;
    }

    /// Stop, to keep what was typed.
    pub(crate) fn take_edit(&mut self) -> Option<EditState> {
        self.edit.take()
    }

    // MARK: - Selecting with the pointer

    /// Whether a drag is selecting text in the in-place editor.
    pub(crate) fn is_selecting(&self) -> bool {
        self.selecting
    }

    /// The in-place editor was pressed: a drag from there selects.
    pub(crate) fn begin_selecting(&mut self) {
        self.selecting = true;
    }

    pub(crate) fn end_selecting(&mut self) {
        self.selecting = false;
    }

    // MARK: - The caret

    pub(crate) fn caret_on(&self) -> bool {
        self.caret_on
    }

    /// Show the caret, as something was typed or it moved.
    pub(crate) fn show_caret(&mut self) {
        self.caret_on = true;
    }

    /// A blink's time is up.
    pub(crate) fn blink(&mut self) {
        self.caret_on = !self.caret_on;
    }

    pub(crate) fn is_blinking(&self) -> bool {
        self.blink.is_some()
    }

    /// Blink for as long as `timer`, which calls [`blink`](Self::blink), is
    /// kept.
    pub(crate) fn blink_by(&mut self, timer: Task<()>) {
        self.blink = Some(timer);
    }

    /// Stop the blinking, with the caret left showing.
    pub(crate) fn stop_blinking(&mut self) {
        self.blink = None;
        self.caret_on = true;
    }
}

/// Text a browser composes, as for an accent or another script.
#[cfg(any(target_family = "wasm", test))]
impl Typing {
    /// Where the text still being composed is.
    pub(crate) fn composed(&self) -> Option<Range<usize>> {
        self.composed.clone()
    }

    /// The text at `range` is still being composed.
    pub(crate) fn compose(&mut self, range: Range<usize>) {
        self.composed = Some(range);
    }

    /// The composing is over. Where it was.
    pub(crate) fn take_composed(&mut self) -> Option<Range<usize>> {
        self.composed.take()
    }
}
