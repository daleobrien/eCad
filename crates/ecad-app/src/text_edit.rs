//! The text being typed into a field, its caret and any selection.
//!
//! Every editable place (labels on the sheet, the inspector's fields, the
//! title block, the sheet tabs and the find box) keeps one of these, so they all move the caret, select and delete the same way:
//!
//! | Key                     | Does                                  |
//! | ----------------------- | ------------------------------------- |
//! | ← / →                   | one character                         |
//! | ⌥← / ⌥→ (Alt on Linux)  | one word                              |
//! | ⌘← / ⌘→, Home / End     | start or end of the line              |
//! | ⇧ with any of those     | select as the caret moves             |
//! | ⌘A                      | select everything                     |
//! | Backspace / Delete      | the selection, or the character before / after |
//! | ⌥Backspace              | the word before                       |
//!
//! A click puts the caret at the nearest gap ([`TextEdit::set_caret`]), a
//! shift-click selects to there ([`TextEdit::extend_to`]), a double-click
//! selects a word and a triple-click everything. Copy, cut and paste use the
//! selection ([`TextEdit::selected_text`], [`TextEdit::cut`],
//! [`TextEdit::insert`]).

/// The modifier keys that change what a key does.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeyMods {
    pub(crate) alt: bool,
    /// ⌘ on macOS, Ctrl elsewhere.
    pub(crate) secondary: bool,
    pub(crate) shift: bool,
}

/// A field's text and caret (a byte offset on a character boundary), and
/// where a selection began, if one is being made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextEdit {
    text: String,
    caret: usize,
    /// The selection runs from here to the caret.
    anchor: Option<usize>,
}

impl TextEdit {
    /// Start editing `text` with the caret at the end.
    pub(crate) fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let caret = text.len();
        Self {
            text,
            caret,
            anchor: None,
        }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn into_text(self) -> String {
        self.text
    }

    /// The text before and after the caret (for the tests; the app draws
    /// the caret at [`TextEdit::caret`]).
    #[cfg(test)]
    fn split(&self) -> (&str, &str) {
        self.text.split_at(self.caret)
    }

    /// Where the caret is, as a byte offset.
    pub(crate) fn caret(&self) -> usize {
        self.caret
    }

    /// The selected range (start, end), if anything is selected.
    pub(crate) fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        (anchor != self.caret).then(|| (anchor.min(self.caret), anchor.max(self.caret)))
    }

    pub(crate) fn selected_text(&self) -> Option<&str> {
        self.selection().map(|(start, end)| &self.text[start..end])
    }

    pub(crate) fn select_all(&mut self) {
        self.anchor = Some(0);
        self.caret = self.text.len();
    }

    /// Select the word at byte offset `at` (the run of non-spaces round it).
    pub(crate) fn select_word_at(&mut self, at: usize) {
        let at = self.boundary_at(at);
        let start = self.text[..at]
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(i, c)| i + c.len_utf8());
        let end = self.text[at..]
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map_or(self.text.len(), |(i, _)| at + i);
        self.anchor = Some(start);
        self.caret = end;
    }

    /// Put the caret at byte offset `at`, or the character boundary just
    /// before it (and no further than the end), dropping any selection.
    pub(crate) fn set_caret(&mut self, at: usize) {
        self.anchor = None;
        self.caret = self.boundary_at(at);
    }

    /// Move the caret to `at`, selecting from where the selection began (or
    /// from the caret, if nothing was selected), as a shift-click does.
    pub(crate) fn extend_to(&mut self, at: usize) {
        self.anchor.get_or_insert(self.caret);
        self.caret = self.boundary_at(at);
    }

    /// Type `s` at the caret, in place of the selection if there is one.
    pub(crate) fn insert(&mut self, s: &str) {
        self.delete_selection();
        self.text.insert_str(self.caret, s);
        self.caret += s.len();
    }

    /// Take the selection out, returning it (`None`, changing nothing, if
    /// nothing is selected).
    pub(crate) fn cut(&mut self) -> Option<String> {
        let taken = self.selected_text()?.to_string();
        self.delete_selection();
        Some(taken)
    }

    pub(crate) fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        if let Some(start) = self.prev_boundary(self.caret) {
            self.text.replace_range(start..self.caret, "");
            self.caret = start;
        }
    }

    pub(crate) fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        if let Some(end) = self.next_boundary(self.caret) {
            self.text.replace_range(self.caret..end, "");
        }
    }

    pub(crate) fn delete_word_back(&mut self) {
        if self.delete_selection() {
            return;
        }
        let start = self.word_start(self.caret);
        self.text.replace_range(start..self.caret, "");
        self.caret = start;
    }

    pub(crate) fn left(&mut self) {
        self.caret = self.prev_boundary(self.caret).unwrap_or(0);
    }

    pub(crate) fn right(&mut self) {
        self.caret = self.next_boundary(self.caret).unwrap_or(self.text.len());
    }

    pub(crate) fn word_left(&mut self) {
        self.caret = self.word_start(self.caret);
    }

    pub(crate) fn word_right(&mut self) {
        let rest = &self.text[self.caret..];
        let skip_space = rest.len() - rest.trim_start().len();
        let word = rest[skip_space..]
            .find(char::is_whitespace)
            .unwrap_or(rest.len() - skip_space);
        self.caret += skip_space + word;
    }

    /// The start of the caret's line (the text may hold several lines).
    pub(crate) fn home(&mut self) {
        self.caret = self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1);
    }

    /// The end of the caret's line.
    pub(crate) fn end(&mut self) {
        self.caret += self.text[self.caret..]
            .find('\n')
            .unwrap_or(self.text.len() - self.caret);
    }

    /// Handle a key press: `key` is GPUI's key name, `typed` the character it
    /// types, if any, and `mods` the modifiers held. Returns false for keys
    /// it doesn't use. (Copy, cut and paste need the clipboard, so the caller
    /// handles those.)
    pub(crate) fn key(&mut self, key: &str, typed: Option<&str>, mods: KeyMods) -> bool {
        let KeyMods {
            alt,
            secondary,
            shift,
        } = mods;
        if matches!(key, "left" | "right" | "home" | "end") {
            self.move_caret(key, alt, secondary, shift);
            return true;
        }
        match key {
            "a" if secondary => self.select_all(),
            "backspace" if alt => self.delete_word_back(),
            "backspace" => self.backspace(),
            "delete" => self.delete_forward(),
            "space" if !secondary => self.insert(" "),
            _ => match typed {
                Some(s) if !secondary && !s.is_empty() && !s.chars().any(char::is_control) => {
                    self.insert(s)
                }
                _ => return false,
            },
        }
        true
    }

    /// An arrow, Home or End: move the caret, selecting as it goes with
    /// shift. Without shift, a plain ← or → first collapses a selection to
    /// its start or end.
    fn move_caret(&mut self, key: &str, alt: bool, secondary: bool, shift: bool) {
        if shift {
            self.anchor.get_or_insert(self.caret);
        } else if let Some((start, end)) = self.selection() {
            self.anchor = None;
            if !alt && !secondary && matches!(key, "left" | "right") {
                self.caret = if key == "left" { start } else { end };
                return;
            }
        } else {
            self.anchor = None;
        }
        match key {
            "left" if secondary => self.home(),
            "right" if secondary => self.end(),
            "left" if alt => self.word_left(),
            "right" if alt => self.word_right(),
            "left" => self.left(),
            "right" => self.right(),
            "home" => self.home(),
            _ => self.end(),
        }
    }

    /// Remove the selection, if any, leaving the caret where it was.
    /// Returns whether there was one. Either way nothing is selected after.
    fn delete_selection(&mut self) -> bool {
        let selection = self.selection();
        self.anchor = None;
        match selection {
            Some((start, end)) => {
                self.text.replace_range(start..end, "");
                self.caret = start;
                true
            }
            None => false,
        }
    }

    /// `at`, kept within the text and moved back onto a character boundary.
    fn boundary_at(&self, at: usize) -> usize {
        let mut at = at.min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn prev_boundary(&self, i: usize) -> Option<usize> {
        self.text[..i].char_indices().next_back().map(|(j, _)| j)
    }

    fn next_boundary(&self, i: usize) -> Option<usize> {
        self.text[i..].chars().next().map(|c| i + c.len_utf8())
    }

    /// Where the word before `i` starts, skipping any spaces first.
    fn word_start(&self, i: usize) -> usize {
        let before = self.text[..i].trim_end();
        before.rfind(char::is_whitespace).map_or(0, |j| j + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, caret: usize) -> TextEdit {
        TextEdit {
            text: text.to_string(),
            caret,
            anchor: None,
        }
    }

    const PLAIN: KeyMods = KeyMods {
        alt: false,
        secondary: false,
        shift: false,
    };
    const SHIFT: KeyMods = KeyMods {
        shift: true,
        ..PLAIN
    };
    const COMMAND: KeyMods = KeyMods {
        secondary: true,
        ..PLAIN
    };

    #[test]
    fn typing_goes_in_at_the_caret() {
        let mut edit = TextEdit::new("R1");
        edit.left();
        edit.insert("X");
        assert_eq!(edit.text(), "RX1");
        assert_eq!(edit.split(), ("RX", "1"));
    }

    #[test]
    fn arrows_stop_at_the_ends_and_respect_characters() {
        let mut edit = at("µΩ", 0);
        edit.left();
        assert_eq!(edit.caret, 0);
        edit.right();
        assert_eq!(edit.split(), ("µ", "Ω"));
        edit.right();
        edit.right();
        assert_eq!(edit.caret, "µΩ".len());
    }

    #[test]
    fn backspace_and_delete_remove_either_side() {
        let mut edit = at("abc", 1);
        edit.delete_forward();
        assert_eq!(edit.text(), "ac");
        edit.backspace();
        assert_eq!((edit.text(), edit.caret), ("c", 0));
        edit.backspace();
        assert_eq!(edit.text(), "c");
    }

    #[test]
    fn words_skip_spaces() {
        let mut edit = TextEdit::new("pull up  resistor");
        edit.word_left();
        assert_eq!(edit.split().1, "resistor");
        edit.word_left();
        assert_eq!(edit.split().1, "up  resistor");
        edit.word_right();
        assert_eq!(edit.split().0, "pull up");
        edit.delete_word_back();
        assert_eq!(edit.text(), "pull   resistor");
    }

    #[test]
    fn home_and_end_work_per_line() {
        let mut edit = at("1 VCC\n2 GND", 8);
        edit.home();
        assert_eq!(edit.split().1, "2 GND");
        edit.left();
        edit.home();
        assert_eq!(edit.caret, 0);
        edit.end();
        assert_eq!(edit.split().0, "1 VCC");
    }

    #[test]
    fn keys_map_to_moves_and_typing() {
        let mut edit = TextEdit::new("ab");
        assert!(edit.key("left", None, COMMAND));
        assert_eq!(edit.caret, 0);
        assert!(edit.key("x", Some("x"), PLAIN));
        assert_eq!(edit.text(), "xab");
        // Shortcuts and control characters aren't typed.
        assert!(!edit.key("c", Some("c"), COMMAND));
        assert!(!edit.key("escape", Some("\u{1b}"), PLAIN));
        assert!(edit.key("space", None, PLAIN));
        assert_eq!(edit.text(), "x ab");
    }

    #[test]
    fn the_caret_can_be_put_anywhere_on_a_character_boundary() {
        let mut edit = TextEdit::new("aµb");
        edit.set_caret(0);
        assert_eq!(edit.split(), ("", "aµb"));
        edit.set_caret(2); // inside the two bytes of µ
        assert_eq!(edit.split(), ("a", "µb"));
        edit.set_caret(99);
        assert_eq!(edit.split(), ("aµb", ""));
    }

    #[test]
    fn shift_with_the_arrows_selects_and_plain_arrows_collapse() {
        let mut edit = at("pull up", 0);
        edit.key("right", None, SHIFT);
        edit.key("right", None, SHIFT);
        assert_eq!(edit.selected_text(), Some("pu"));
        edit.key("right", None, KeyMods { alt: true, ..SHIFT });
        assert_eq!(edit.selected_text(), Some("pull"));
        edit.key("left", None, PLAIN);
        assert_eq!((edit.caret, edit.selection()), (0, None));
        edit.key("end", None, SHIFT);
        edit.key("right", None, PLAIN);
        assert_eq!((edit.caret, edit.selection()), (7, None));
    }

    #[test]
    fn typing_or_deleting_replaces_the_selection() {
        let mut edit = TextEdit::new("10k 1%");
        edit.select_word_at(1);
        assert_eq!(edit.selected_text(), Some("10k"));
        edit.insert("4k7");
        assert_eq!(edit.text(), "4k7 1%");
        edit.key("a", None, COMMAND);
        assert_eq!(edit.selected_text(), Some("4k7 1%"));
        edit.backspace();
        assert_eq!((edit.text(), edit.selection()), ("", None));
    }

    #[test]
    fn cut_takes_the_selection_and_shift_click_extends_it() {
        let mut edit = TextEdit::new("VCC_3V3");
        assert_eq!(edit.cut(), None);
        edit.set_caret(3);
        edit.extend_to(99);
        assert_eq!(edit.cut().as_deref(), Some("_3V3"));
        assert_eq!(edit.text(), "VCC");
        edit.set_caret(1);
        edit.extend_to(0);
        edit.extend_to(3);
        assert_eq!(edit.selected_text(), Some("CC"));
    }

    #[test]
    fn a_word_ends_at_spaces_either_side() {
        let mut edit = TextEdit::new("a µΩ b");
        edit.select_word_at(3);
        assert_eq!(edit.selected_text(), Some("µΩ"));
        edit.select_word_at(0);
        assert_eq!(edit.selected_text(), Some("a"));
    }
}
