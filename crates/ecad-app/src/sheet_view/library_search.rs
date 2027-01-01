//! Searching the library sidebar: the magnifier beside the Parts / Footprints
//! switch (or ⌥⌘F) opens a search box under it that narrows the list showing
//! to the items that hold every word typed, ignoring case, with the matches
//! lit and their folders open: footprints by name, parts by what they are
//! too (`ecad_core::part_search`). A value typed (`4.7k 0603`) offers the
//! plain parts that could have it at the top, with it filled in as they're
//! dragged out. Esc, or the magnifier again, closes it.

use std::ops::Range;

use ecad_core::part_search::{fold, fold_char, Entry, Offer, Query};

use super::caret::{click_text, clipboard_key, edit_text, key_mods, FieldSpot, FIELD_FONT};
use super::*;
use crate::render::paint_icon;
use crate::text_edit::TextEdit;

const EDGE: u32 = palette::BORDER;
const FOCUS_EDGE: u32 = palette::ACCENT;
const QUIET: u32 = palette::TEXT_QUIET;
const HOVER_BG: u32 = palette::HOVER_BG_SEARCH;
/// The highlight behind the matching letters of a name.
const LIT: u32 = palette::SEARCH_HIGHLIGHT;

/// The open search box.
pub(crate) struct LibrarySearch {
    pub(crate) edit: TextEdit,
    /// Typing goes to the box (until a click elsewhere).
    pub(crate) focused: bool,
}

/// The words of `search`, folded.
fn words(search: &str) -> Vec<String> {
    search.split_whitespace().map(fold).collect()
}

/// Whether `name` holds every word of `search`, ignoring case. An empty
/// search matches everything.
pub(crate) fn matches_search(name: &str, search: &str) -> bool {
    let name = fold(name);
    words(search)
        .iter()
        .all(|word| name.contains(word.as_str()))
}

/// Where the words of `search` appear in `name` (byte ranges, in order and
/// not overlapping), for lighting them.
pub(crate) fn match_ranges(name: &str, search: &str) -> Vec<Range<usize>> {
    let mut lower = String::new();
    // For each byte of `lower`, the letter of `name` it's from.
    let mut from_letter: Vec<Range<usize>> = Vec::new();
    for (at, c) in name.char_indices() {
        lower.extend(fold_char(c));
        from_letter.resize(lower.len(), at..at + c.len_utf8());
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for word in words(search) {
        let mut from = 0;
        while let Some(at) = lower[from..].find(word.as_str()) {
            let start = from + at;
            let last = start + word.len() - 1;
            ranges.push(from_letter[start].start..from_letter[last].end);
            from = start + word.len();
        }
    }
    ranges.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// `name`, with the words of `search` lit.
pub(crate) fn lit_name(name: String, search: &str) -> AnyElement {
    let ranges = match_ranges(&name, search);
    if ranges.is_empty() {
        return name.into_any_element();
    }
    let lit = HighlightStyle {
        background_color: Some(rgb(LIT).into()),
        ..HighlightStyle::default()
    };
    StyledText::new(name)
        .with_highlights(ranges.into_iter().map(|range| (range, lit)))
        .into_any_element()
}

impl SheetView {
    /// Read what the parts say about themselves, if a search needs it and it
    /// hasn't been since the library was scanned.
    pub(crate) fn read_for_search(&mut self) {
        if self.library.searched.is_some() || self.library_query().is_none() {
            return;
        }
        let entries = self.library.entries.as_deref().unwrap_or_default();
        let thumbs = &mut self.library.thumbs;
        let read = entries.iter().map(|entry| {
            thumbs.load_part(&entry.path);
            let path = entry.rel.strip_suffix(".ecadpart").unwrap_or(&entry.rel);
            Entry::new(path, thumbs.part(&entry.path).as_deref())
        });
        self.library.searched = Some(read.collect());
    }

    /// The parts matching the search, by index, and the plain ones to offer
    /// with the value typed filled in. `None` when there's no search.
    pub(crate) fn part_matches(&self) -> Option<(HashSet<usize>, Vec<Offer>)> {
        let query = Query::new(self.library_query()?);
        let entries = self.library.searched.as_deref()?;
        let offers = query.offers(entries);
        let mut found: HashSet<usize> = (0..entries.len())
            .filter(|&i| query.matches(&entries[i]))
            .collect();
        // One that has that value already is at the top, not listed twice.
        // Changing a part, none is offered: they're where they are.
        for offer in &offers {
            if self.library.part_choice.is_some() {
                found.insert(offer.index);
            } else {
                found.remove(&offer.index);
            }
        }
        Some((found, offers))
    }

    /// The search typed, if the box is open with something in it.
    pub(crate) fn library_query(&self) -> Option<&str> {
        self.library
            .search
            .as_ref()
            .map(|search| search.edit.text())
            .filter(|text| !text.trim().is_empty())
    }

    /// Whether typing goes to the search box.
    pub(crate) fn library_search_focused(&self) -> bool {
        self.library
            .search
            .as_ref()
            .is_some_and(|search| search.focused)
    }

    /// Open the search box (showing the library if it's hidden) and type into
    /// it, or close it if it's open.
    pub(crate) fn toggle_library_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library.search.is_some() && self.panels.is_open(Activity::Library) {
            self.library.search = None;
        } else {
            self.open_activity(Activity::Library);
            self.commit_edit(cx);
            self.library.search = Some(LibrarySearch {
                edit: TextEdit::default(),
                focused: true,
            });
            window.focus(&self.focus, cx);
        }
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// A key press while the search box has the typing.
    pub(crate) fn library_search_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        match key.as_str() {
            "escape" => self.library.search = None,
            // Choosing a footprint or part, ↑ ↓ pick among the matches.
            "up" if self.choosing_in_library() => self.step_library_choice(-1, cx),
            "down" if self.choosing_in_library() => self.step_library_choice(1, cx),
            "enter" | "return" => {
                if let Some(search) = self.library.search.as_mut() {
                    search.focused = false;
                }
            }
            _ => {
                if let Some(search) = self.library.search.as_mut() {
                    if !clipboard_key(&key, modifiers.secondary(cx), &mut search.edit, cx) {
                        let typed = ev.keystroke.key_char.as_deref();
                        search.edit.key(&key, typed, key_mods(modifiers, cx));
                    }
                }
            }
        }
        self.typing.show_caret();
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// The magnifier beside the switch, lit while the search box is open.
    pub(crate) fn library_search_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let open = self.library.search.is_some();
        let mut button = div()
            .id("library-search")
            .flex_none()
            .w(px(26.0))
            .h(px(24.0))
            .p(px(4.0))
            .rounded(px(5.0))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .tooltip(|_window, cx| {
                cx.new(|_cx| IconTooltip {
                    text: "Search (⌥⌘F)",
                })
                .into()
            })
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| {
                        paint_icon(Icon::Search, bounds, rgb(QUIET), window, cx)
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.toggle_library_search(window, cx)
                }),
            );
        if open {
            button = button.bg(rgb(palette::SEARCH_ACTIVE_BG));
        }
        button
    }

    /// The search box under the switch, while it's open.
    pub(crate) fn library_search_field(&self, cx: &Context<Self>) -> Option<Div> {
        let search = self.library.search.as_ref()?;
        let spot = FieldSpot::default();
        let edge = if search.focused { FOCUS_EDGE } else { EDGE };
        let shown = edit_text(
            search.focused.then_some(&search.edit),
            search.edit.text().to_string(),
            self.typing.caret_on(),
            &spot,
        );
        let field = div()
            .flex_1()
            .min_w(px(0.0))
            .relative()
            .overflow_hidden()
            .px(px(4.0))
            .py(px(2.0))
            .border_1()
            .border_color(rgb(edge))
            .rounded(px(FIELD_RADIUS))
            .bg(rgb(palette::WHITE))
            .text_size(px(FIELD_FONT))
            .child(shown)
            .child(spot.tracker())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(search) = this.library.search.as_mut() {
                        search.focused = true;
                        if let Some(at) = spot.caret_at(search.edit.text(), ev.position, window) {
                            click_text(&mut search.edit, at, ev);
                        }
                    }
                    window.focus(&this.focus, cx);
                    this.typing.show_caret();
                    this.update_caret_blink(cx);
                    cx.notify();
                }),
            );
        let clear = div()
            .id("library-search-close")
            .flex_none()
            .px(px(4.0))
            .rounded(px(4.0))
            .text_color(rgb(QUIET))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child("✕")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.library.search = None;
                    this.update_caret_blink(cx);
                    cx.notify();
                }),
            );
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(field)
                .child(clear),
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{match_ranges, matches_search};

    #[test]
    fn every_word_must_appear_in_any_order_and_case() {
        assert!(matches_search("SOT-23-5", "sot 5"));
        assert!(matches_search("XIAO-nRF54L15", "nrf xiao"));
        assert!(matches_search("Anything", ""));
        assert!(matches_search("Anything", "   "));
        assert!(!matches_search("R_0603", "0805"));
        assert!(!matches_search("R_0603", "r 0805"));
    }

    #[test]
    fn matches_are_lit_in_order_without_overlap() {
        assert_eq!(match_ranges("SOT-23-5", "sot"), vec![0..3]);
        assert_eq!(match_ranges("R_0603_0603", "0603"), vec![2..6, 7..11]);
        assert_eq!(match_ranges("abcdef", "cde bcd"), vec![1..5]);
        // A micro sign is two bytes, and is found by a u.
        assert_eq!(match_ranges("4.7µF.0805", "7uf 0805"), vec![2..6, 7..11]);
        assert_eq!(
            match_ranges("XIAO", "nope"),
            Vec::<std::ops::Range<usize>>::new()
        );
    }
}
