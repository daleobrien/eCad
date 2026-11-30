//! Choosing a part's footprint, from its details on the schematic or its
//! placement's details on the PCB: a dialog lists the library's footprints,
//! narrowed by what is typed in its search box. Either way the choice goes to
//! both, so the schematic part and its placement always agree
//! ([`ecad_core::Drawing::set_footprint`]).
//!
//! In the dialog, typing searches, ↑ and ↓ move the highlight, Enter or a
//! click chooses, and Esc closes it.

use super::caret::click_text;
use super::library_rows::edit_pencil;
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
        let shown_name = current.clone();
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
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_label("Footprint"))
            .child(face);
        // Edit the footprint itself, in a sheet of its own.
        if !shown_name.is_empty() && self.library_edit.is_none() {
            row = row.child(edit_pencil("edit-footprint", cx, move |this, cx| {
                this.edit_footprint(&shown_name, cx)
            }));
        }
        row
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
        };
        dialog.highlight = dialog
            .rows()
            .iter()
            .position(|(_, name)| name.eq_ignore_ascii_case(current))
            .unwrap_or(0);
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
            "up" => dialog.highlight = dialog.highlight.saturating_sub(1),
            "down" => dialog.highlight = (dialog.highlight + 1).min(count.saturating_sub(1)),
            _ => {
                let before = dialog.search.text().to_string();
                if !clipboard_key(&key, modifiers.secondary(), &mut dialog.search, cx) {
                    let typed = ev.keystroke.key_char.as_deref();
                    dialog.search.key(&key, typed, key_mods(modifiers));
                }
                if dialog.search.text() != before {
                    dialog.highlight = 0;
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

    /// The highlighted footprint drawn, with its size and an Edit button.
    fn footprint_preview(&self, name: &str, cx: &mut Context<Self>) -> Div {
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
        if self.library_edit.is_none() {
            let name = name.to_string();
            column = column.child(action_button(
                cx,
                "footprint-edit",
                "Edit…",
                false,
                move |this, cx| {
                    this.footprint_dialog = None;
                    this.edit_footprint(&name, cx)
                },
            ));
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
        let search_box = div()
            .relative()
            .px(px(4.0))
            .py(px(2.0))
            .border_1()
            .border_color(rgb(0x0a64e6))
            .bg(rgb(0xffffff))
            .text_size(px(FIELD_FONT))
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
            .h(px(300.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .py(px(2.0))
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
            let current = name.eq_ignore_ascii_case(&dialog.current);
            let mut row = div()
                .id(("footprint", index))
                .flex()
                .px(px(10.0))
                .py(px(3.0))
                .text_size(px(13.0))
                .child(div().flex_1().child(label))
                .children(current.then(|| div().text_color(rgb(QUIET)).child("current")))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.choose_footprint(part, &name, cx)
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
        let preview = self.footprint_preview(&highlighted, cx);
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
                                "{found} of {} · ↑↓ and Enter to choose",
                                dialog.names.len()
                            )),
                    )
                    .child(action_button(
                        cx,
                        "footprint-cancel",
                        "Cancel",
                        false,
                        |this, _cx| this.footprint_dialog = None,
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
