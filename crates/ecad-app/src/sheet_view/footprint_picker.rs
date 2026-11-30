//! Choosing a part's footprint, from its details on the schematic or its
//! placement's details on the PCB: a dialog lists the library's footprints,
//! narrowed by what is typed in its search box. Either way the choice goes to
//! both, so the schematic part and its placement always agree
//! ([`ecad_core::Drawing::set_footprint`]).
//!
//! In the dialog, typing searches, a click or ↑ and ↓ move the highlight (and
//! its preview), and Save (or Enter, or a double-click) gives the part the
//! highlighted footprint. Cancel or Esc closes it unchanged.

use super::caret::click_text;
use super::panels::field_label;
use super::segmented::action_button;
use super::*;

const EDGE: u32 = 0xcccccc;
const PICKED_BG: u32 = 0xe3ecff;
const HOVER_BG: u32 = 0xebebeb;
const QUIET: u32 = 0x707070;

/// The open footprint dialog.
pub(crate) struct FootprintDialog {
    /// Whose footprint is being chosen, and what to call it in the title.
    part: Uuid,
    title: String,
    /// The footprint it has now, and the library's to choose from.
    current: String,
    names: Vec<String>,
    search: TextEdit,
    /// The highlighted row of [`FootprintDialog::rows`].
    highlight: usize,
    /// The list's scrolling, kept so the highlighted row stays in view.
    scroll: ScrollHandle,
}

/// The height of a row of the list, and of the list (in window pixels).
const ROW_H: f32 = 22.0;
const LIST_H: f32 = 300.0;
/// The list's padding above its first row and below its last.
const LIST_PAD: f32 = 2.0;

/// Scroll the list so row `index` shows: in the middle of the list when
/// `centre` (on opening), otherwise as little as it takes (moving with ↑ ↓).
/// Worked out from the rows' fixed height, so it works before the list has
/// been laid out; the list keeps it within what it can scroll.
fn reveal_row(scroll: &ScrollHandle, index: usize, centre: bool) {
    let top = LIST_PAD + index as f32 * ROW_H;
    // Less the padding and the list's border.
    let view = LIST_H - 2.0 * LIST_PAD - 2.0;
    let shown: f32 = scroll.offset().y.into();
    let shown = -shown;
    let wanted = if centre {
        top - (view - ROW_H) / 2.0
    } else if top < shown {
        top
    } else if top + ROW_H > shown + view {
        top + ROW_H - view
    } else {
        return;
    };
    scroll.set_offset(point(px(0.0), px(-wanted.max(0.0))));
}

/// Whether footprint `name` (from the library) is `current` (a part's): a
/// KiCad-style `Library:Name` is `Name`, and case is ignored.
fn same_footprint(name: &str, current: &str) -> bool {
    fn base(s: &str) -> String {
        let last = s.trim().rsplit([':', '/']).next().unwrap_or("");
        last.trim().to_lowercase()
    }
    !name.trim().is_empty() && base(name) == base(current)
}

impl FootprintDialog {
    /// The rows shown for the search, as (label, footprint): "None" first
    /// while nothing is typed, then every footprint that matches.
    fn rows(&self) -> Vec<(String, String)> {
        let none = self
            .search
            .text()
            .trim()
            .is_empty()
            .then(|| ("None".to_string(), String::new()));
        none.into_iter()
            .chain(
                ecad_core::footprints::matching(&self.names, self.search.text())
                    .into_iter()
                    .map(|name| (name.clone(), name.clone())),
            )
            .collect()
    }
}

impl SheetView {
    /// The "Footprint" row for part `part`: its footprint, which opens the
    /// footprint dialog when clicked.
    pub(crate) fn footprint_row(&self, part: Uuid, current: &str, cx: &mut Context<Self>) -> Div {
        let shown = if current.is_empty() {
            "None".to_string()
        } else {
            current.to_string()
        };
        let current = current.to_string();
        let face = div()
            .id("footprint-choice")
            .flex_1()
            .min_w(px(0.0))
            .gap(px(4.0))
            .flex()
            .items_center()
            .px(px(4.0))
            .py(px(2.0))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(0xffffff))
            .text_size(px(FIELD_FONT))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(div().flex_1().min_w(px(0.0)).truncate().child(shown))
            .child(div().text_xs().text_color(rgb(QUIET)).child("▾"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.open_footprint_dialog(part, &current, window, cx)
                }),
            );
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_label("Footprint"))
            .child(face)
    }

    /// Open the footprint dialog for part `part`, whose footprint is
    /// `current`, with that one highlighted.
    pub(crate) fn open_footprint_dialog(
        &mut self,
        part: Uuid,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let names = crate::library_location::library_root()
            .map(|root| ecad_core::footprints::names(&root))
            .unwrap_or_default();
        let reference = self
            .drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .find(|p| p.id == part)
            .and_then(|p| p.info.as_ref())
            .map(|info| info.reference())
            .unwrap_or_default();
        let mut dialog = FootprintDialog {
            part,
            title: format!("Footprint for {reference}").trim().to_string(),
            current: current.to_string(),
            names,
            search: TextEdit::default(),
            highlight: 0,
            scroll: ScrollHandle::new(),
        };
        // The part's footprint starts highlighted, scrolled into view.
        dialog.highlight = dialog
            .rows()
            .iter()
            .position(|(_, name)| same_footprint(name, current))
            .unwrap_or(0);
        reveal_row(&dialog.scroll, dialog.highlight, true);
        self.commit_edit(cx);
        self.footprint_dialog = Some(dialog);
        window.focus(&self.focus);
        cx.notify();
    }

    /// A key press while the dialog is open.
    pub(crate) fn footprint_dialog_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        let Some(dialog) = self.footprint_dialog.as_mut() else {
            return;
        };
        let count = dialog.rows().len();
        match key.as_str() {
            "escape" => self.footprint_dialog = None,
            "enter" | "return" => {
                let chosen = dialog.rows().get(dialog.highlight).map(|(_, n)| n.clone());
                let part = dialog.part;
                match chosen {
                    Some(name) => self.choose_footprint(part, &name, cx),
                    None => self.footprint_dialog = None,
                }
            }
            "up" => {
                dialog.highlight = dialog.highlight.saturating_sub(1);
                reveal_row(&dialog.scroll, dialog.highlight, false);
            }
            "down" => {
                dialog.highlight = (dialog.highlight + 1).min(count.saturating_sub(1));
                reveal_row(&dialog.scroll, dialog.highlight, false);
            }
            _ => {
                let before = dialog.search.text().to_string();
                if !clipboard_key(&key, modifiers.secondary(), &mut dialog.search, cx) {
                    let typed = ev.keystroke.key_char.as_deref();
                    dialog.search.key(&key, typed, key_mods(modifiers));
                }
                if dialog.search.text() != before {
                    dialog.highlight = 0;
                    reveal_row(&dialog.scroll, 0, false);
                }
            }
        }
        self.caret_on = true;
        cx.notify();
    }

    /// Give part `part` footprint `name`, on the schematic and the board, and
    /// close the dialog.
    pub(crate) fn choose_footprint(&mut self, part: Uuid, name: &str, cx: &mut Context<Self>) {
        self.footprint_dialog = None;
        self.push_undo();
        if !Arc::make_mut(&mut self.drawing).set_footprint(part, name) {
            self.undo.pop();
        }
        cx.notify();
    }

    /// The dialog, over everything else, or nothing when it is closed.
    /// Look up the footprint highlighted in the dialog, for its preview.
    pub(crate) fn cache_dialog_footprint(&mut self) {
        let Some(name) = self
            .footprint_dialog
            .as_ref()
            .and_then(|d| d.rows().get(d.highlight).map(|(_, name)| name.clone()))
            .filter(|name| !name.is_empty())
        else {
            return;
        };
        if self.footprint_cache.contains_key(&name) {
            return;
        }
        let found = crate::library_location::library_root()
            .and_then(|root| ecad_core::footprints::find(&root, &name));
        self.footprint_cache.insert(name, found);
    }

    /// The highlighted footprint drawn, with its size and description.
    fn footprint_preview(&self, name: &str) -> Div {
        let column = div().w(px(220.0)).flex().flex_col().gap(px(6.0));
        let Some(Some(footprint)) = self.footprint_cache.get(name) else {
            return column.child(
                div()
                    .h(px(220.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(rgb(EDGE))
                    .text_sm()
                    .text_color(rgb(QUIET))
                    .child(if name.is_empty() {
                        "No footprint"
                    } else {
                        "Not in the library"
                    }),
            );
        };
        let shown = footprint.clone();
        let b = footprint.bounds();
        let pads = footprint.pads.iter().filter(|p| !p.unplated).count();
        let holes = footprint.pads.len() - pads;
        let mut facts = format!("{pads} pads · {:.2} × {:.2} mm", b.w, b.h);
        if holes > 0 {
            facts.push_str(&format!(" · {holes} holes"));
        }
        let mut column = column
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, _cx| {
                        crate::render::paint_footprint_preview(&shown, bounds, window)
                    },
                )
                .w(px(220.0))
                .h(px(220.0)),
            )
            .child(div().text_xs().text_color(rgb(QUIET)).child(facts));
        if !footprint.description.is_empty() {
            column = column.child(
                div()
                    .text_xs()
                    .text_color(rgb(QUIET))
                    .child(footprint.description.clone()),
            );
        }
        column
    }

    pub(crate) fn footprint_dialog_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(dialog) = self.footprint_dialog.as_ref() else {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        };
        let part = dialog.part;
        let rows = dialog.rows();

        let spot = FieldSpot::default();
        // A magnifier says it's a search box.
        let magnifier = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, cx| {
                crate::render::paint_icon(Icon::Search, bounds, rgb(QUIET), window, cx)
            },
        )
        .flex_none()
        .w(px(14.0))
        .h(px(14.0));
        let search_box = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(4.0))
            .py(px(2.0))
            .border_1()
            .border_color(rgb(0x0a64e6))
            .bg(rgb(0xffffff))
            .text_size(px(FIELD_FONT))
            .child(magnifier)
            .child(edit_text(
                Some(&dialog.search),
                String::new(),
                self.caret_on,
                &spot,
            ))
            .child(spot.tracker())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    if let Some(dialog) = this.footprint_dialog.as_mut() {
                        if let Some(at) = spot.caret_at(dialog.search.text(), ev.position, window) {
                            click_text(&mut dialog.search, at, ev);
                        }
                    }
                    this.caret_on = true;
                    cx.notify();
                }),
            );

        let mut list = div()
            .id("footprint-list")
            .h(px(LIST_H))
            .overflow_y_scroll()
            .track_scroll(&dialog.scroll)
            .flex()
            .flex_col()
            .py(px(LIST_PAD))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(0xffffff));
        if rows.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .text_sm()
                    .text_color(rgb(QUIET))
                    .child(if dialog.names.is_empty() {
                        "No footprints in the library."
                    } else {
                        "No footprint matches."
                    }),
            );
        }
        for (index, (label, name)) in rows.iter().cloned().enumerate() {
            let current = same_footprint(&name, &dialog.current);
            let mut row = div()
                .id(("footprint", index))
                .flex()
                .flex_none()
                .items_center()
                .h(px(ROW_H))
                .px(px(10.0))
                .text_size(px(13.0))
                .child(div().flex_1().child(label))
                .children(current.then(|| div().text_color(rgb(QUIET)).child("current")))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                        // A click picks it; a double-click saves it too.
                        if ev.click_count >= 2 {
                            this.choose_footprint(part, &name, cx);
                        } else if let Some(dialog) = this.footprint_dialog.as_mut() {
                            dialog.highlight = index;
                            cx.notify();
                        }
                    }),
                );
            row = if index == dialog.highlight {
                row.bg(rgb(PICKED_BG))
            } else {
                row.hover(|style| style.bg(rgb(HOVER_BG)))
            };
            list = list.child(row);
        }

        let found = rows.iter().filter(|(_, name)| !name.is_empty()).count();
        let highlighted = rows
            .get(dialog.highlight)
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        let preview = self.footprint_preview(&highlighted);
        let panel = div()
            .w(px(640.0))
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded(px(8.0))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(dialog.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(search_box)
                            .child(list),
                    )
                    .child(preview),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(QUIET))
                            .child(format!(
                                "{found} of {} · ↑↓ to pick, Enter to save",
                                dialog.names.len()
                            )),
                    )
                    .child(action_button(
                        cx,
                        "footprint-cancel",
                        "Cancel",
                        false,
                        |this, _cx| this.footprint_dialog = None,
                    ))
                    .child(action_button(
                        cx,
                        "footprint-save",
                        "Save",
                        true,
                        move |this, cx| this.choose_footprint(part, &highlighted, cx),
                    )),
            );

        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000040))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(panel)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::same_footprint;

    #[test]
    fn a_parts_footprint_is_found_by_its_last_name_ignoring_case() {
        assert!(same_footprint("SOT-23", "SOT-23"));
        assert!(same_footprint("sot-23", "Package_TO_SOT_SMD:SOT-23"));
        assert!(same_footprint("R_0603", " r_0603 "));
        assert!(!same_footprint("SOT-23-5", "SOT-23"));
        assert!(!same_footprint("", ""));
    }
}
