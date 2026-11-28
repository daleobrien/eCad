//! The text being typed into a field, and where the caret is.
//!
//! Every editable place (labels on the sheet, the inspector's fields, the
//! title block, the find box and the New IC dialog) keeps one of these, so
//! they all move the caret and delete the same way:
//!
//! | Key                     | Does                                  |
//! | ----------------------- | ------------------------------------- |
//! | ← / →                   | one character                         |
//! | ⌥← / ⌥→ (Alt on Linux)  | one word                              |
//! | ⌘← / ⌘→, Home / End     | start or end of the line              |
//! | Backspace / Delete      | the character before / after          |
//! | ⌥Backspace              | the word before                       |
//!
//! A click in the text puts the caret at the nearest gap ([`TextEdit::set_caret`]).

/// A field's text and caret (a byte offset on a character boundary).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextEdit {
    text: String,
    caret: usize,
}

impl TextEdit {
    /// Start editing `text` with the caret at the end.
    pub(crate) fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let caret = text.len();
        Self { text, caret }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn into_text(self) -> String {
        self.text
    }

    /// The text before and after the caret.
    pub(crate) fn split(&self) -> (&str, &str) {
        self.text.split_at(self.caret)
    }

    /// Put the caret at byte offset `at`, or the character boundary just
    /// before it (and no further than the end).
    pub(crate) fn set_caret(&mut self, at: usize) {
        let mut at = at.min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        self.caret = at;
    }

    pub(crate) fn insert(&mut self, s: &str) {
        self.text.insert_str(self.caret, s);
        self.caret += s.len();
    }

    pub(crate) fn backspace(&mut self) {
        if let Some(start) = self.prev_boundary(self.caret) {
            self.text.replace_range(start..self.caret, "");
            self.caret = start;
        }
    }

    pub(crate) fn delete_forward(&mut self) {
        if let Some(end) = self.next_boundary(self.caret) {
            self.text.replace_range(self.caret..end, "");
        }
    }

    pub(crate) fn delete_word_back(&mut self) {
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
    /// types, if any. `alt` and `secondary` (⌘ on macOS, Ctrl elsewhere) are
    /// the modifiers held. Returns false for keys it doesn't use.
    pub(crate) fn key(
        &mut self,
        key: &str,
        typed: Option<&str>,
        alt: bool,
        secondary: bool,
    ) -> bool {
        match key {
            "left" if secondary => self.home(),
            "right" if secondary => self.end(),
            "left" if alt => self.word_left(),
            "right" if alt => self.word_right(),
            "left" => self.left(),
            "right" => self.right(),
            "home" => self.home(),
            "end" => self.end(),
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
        }
    }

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
        assert!(edit.key("left", None, false, true));
        assert_eq!(edit.caret, 0);
        assert!(edit.key("x", Some("x"), false, false));
        assert_eq!(edit.text(), "xab");
        // Shortcuts and control characters aren't typed.
        assert!(!edit.key("c", Some("c"), false, true));
        assert!(!edit.key("escape", Some("\u{1b}"), false, false));
        assert!(edit.key("space", None, false, false));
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
}
