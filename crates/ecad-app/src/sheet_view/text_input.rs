//! Text from a browser: typed, composed (accents, Chinese and Japanese),
//! picked from an emoji menu or pasted. GPUI gives a browser's text to
//! whichever text box says it wants some, which on the web is the one being
//! typed into here. A paste arrives this way too, as a page can't read the
//! clipboard when it likes.
//!
//! Only on the web: elsewhere the key presses say it all (`on_key`).

#![cfg_attr(not(target_family = "wasm"), allow(dead_code))]

use std::ops::Range;

use super::*;

/// Byte offsets in `text` for `range`, which counts as JavaScript does.
fn bytes(text: &str, range: Range<usize>) -> Range<usize> {
    let at = |wanted: usize| {
        let mut units = 0;
        text.char_indices()
            .find(|(_, c)| {
                let here = units;
                units += c.len_utf16();
                here >= wanted
            })
            .map_or(text.len(), |(i, _)| i)
    };
    at(range.start)..at(range.end)
}

/// The other way round.
fn units(text: &str, range: Range<usize>) -> Range<usize> {
    let at = |i: usize| text[..i].encode_utf16().count();
    at(range.start)..at(range.end)
}

impl SheetView {
    /// The text box being typed into, if any.
    fn text_box(&self) -> Option<&TextEdit> {
        if let Some(palette) = &self.command_palette {
            return Some(&palette.edit);
        }
        if let Some(picker) = &self.examples {
            return Some(&picker.edit);
        }
        match &self.library.search {
            Some(search) if search.focused => Some(&search.edit),
            _ => self.editing.as_ref().map(|edit| &edit.buffer),
        }
    }

    fn text_box_mut(&mut self) -> Option<&mut TextEdit> {
        if let Some(palette) = &mut self.command_palette {
            return Some(&mut palette.edit);
        }
        if let Some(picker) = &mut self.examples {
            return Some(&mut picker.edit);
        }
        match &mut self.library.search {
            Some(search) if search.focused => Some(&mut search.edit),
            _ => self.editing.as_mut().map(|edit| &mut edit.buffer),
        }
    }

    /// Put `text` in the text box, over `range`, else over what's being
    /// composed, else over the selection.
    fn put_text(&mut self, range: Option<Range<usize>>, text: &str, cx: &mut Context<Self>) {
        let composed = self.composed.take();
        let Some(edit) = self.text_box_mut() else {
            return;
        };
        let range = range.map(|range| bytes(edit.text(), range)).or(composed);
        if let Some(range) = range {
            edit.set_caret(range.start);
            edit.extend_to(range.end);
        }
        // A field is one line; a pasted line break would break it.
        edit.insert(&text.replace(['\r', '\n'], " "));
        // The list changed under it: start from the best.
        if let Some(palette) = &mut self.command_palette {
            palette.selected = 0;
        } else if let Some(picker) = &mut self.examples {
            picker.selected = 0;
        } else {
            self.find_as_typed();
        }
        self.caret_on = true;
        cx.notify();
    }

    /// Say that text is wanted, while a text box has the typing.
    pub(crate) fn text_input(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.text_box()?;
        let (view, focus) = (cx.entity(), self.focus.clone());
        let ask = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, view), cx);
            },
        );
        Some(ask.absolute().size_full())
    }

    /// Whether the browser's text will bring this key press, so that it's
    /// not for `on_key`. Keys that are for it are kept from the browser, for
    /// which Tab leaves the drawing and / finds in the page; but not its own
    /// shortcuts.
    pub(crate) fn browser_brings(&self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Keystroke { key, modifiers, .. } = &ev.keystroke;
        // Ctrl and Alt together are AltGr, which types.
        let command = modifiers.platform || (modifiers.control && !modifiers.alt);
        let function = key.len() > 1 && key.starts_with('f') && key[1..].parse::<u8>().is_ok();
        // A letter of more than one byte has no `key_char`.
        let letter = ev.keystroke.key_char.is_some() || key.chars().count() == 1;
        let composing = self.composed.is_some();
        if self.text_box().is_some() && !command && (letter || composing) {
            return true;
        }
        if !command && !function {
            cx.stop_propagation();
        }
        false
    }
}

impl EntityInputHandler for SheetView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.text_box()?.text();
        let range = bytes(text, range);
        *adjusted = Some(units(text, range.clone()));
        Some(text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let edit = self.text_box()?;
        let (start, end) = edit.selection().unwrap_or((edit.caret(), edit.caret()));
        Some(UTF16Selection {
            range: units(edit.text(), start..end),
            reversed: edit.caret() < end,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = self.text_box_mut() {
            let range = bytes(edit.text(), range);
            edit.set_caret(range.start);
            if !range.is_empty() {
                edit.extend_to(range.end);
            }
            cx.notify();
        }
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.text_box()?.text().encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let composed = self.composed.clone()?;
        Some(units(self.text_box()?.text(), composed))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.composed = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put_text(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _selected: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put_text(range, text, cx);
        let end = self.text_box().map_or(0, TextEdit::caret);
        self.composed = Some(end.saturating_sub(text.len())..end);
    }

    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{bytes, units};

    #[test]
    fn offsets_count_as_javascript_does() {
        // Ω is two bytes and one unit, the emoji four and two.
        let text = "4Ω🙂x";
        assert_eq!(bytes(text, 1..2), 1..3);
        assert_eq!(bytes(text, 2..4), 3..7);
        assert_eq!(units(text, 3..7), 2..4);
        assert_eq!(bytes(text, 4..9), 7..8);
        assert_eq!(units(text, 8..8), 5..5);
    }
}
