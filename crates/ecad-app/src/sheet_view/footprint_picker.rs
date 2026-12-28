//! Choosing a part's footprint, from its details on the schematic or its
//! placement's details on the PCB, in the library sidebar: clicking the
//! Footprint field turns the sidebar's Footprints list into a chooser, with a
//! strip at the top naming the part, **Cancel** and **Save**, a None row, and
//! a large drawing of the one picked at the foot. The part's own footprint
//! starts picked and scrolled into view; search narrows the list as ever.
//!
//! A click or ↑ ↓ picks; Save, Enter or a double-click gives the part the
//! footprint picked, on the schematic and the board alike
//! ([`ecad_core::Drawing::set_footprint`]); Cancel or Esc leaves it as it
//! was. Either way the sidebar goes back to how it was.

use super::help::{help_tip, part_field_help};
use super::library_rows::{
    footprint_card, footprint_thumb, library_row, row_name, LibraryTab, LIBRARY_ROW_H,
};
use super::segmented::action_button;
use super::*;
use crate::render::paint_icon;

const EDGE: u32 = palette::BORDER;
const PICKED_BG: u32 = palette::ACTIVE_BG_ALT;
const HOVER_BG: u32 = palette::HOVER_BG;
const CARD_EDGE: u32 = palette::BORDER_CARD;
const QUIET: u32 = palette::TEXT_MUTED;
const BANNER_BG: u32 = palette::BANNER_BG;
/// The gap between the sidebar's rows, and its padding above the first.
const ROW_GAP: f32 = 1.0;
const ROWS_PAD: f32 = 6.0;
/// How far below the top of the list a row scrolled to lands.
const REVEAL_MARGIN: f32 = 60.0;

/// A footprint being chosen for a part in the library sidebar.
pub(crate) struct FootprintChoice {
    /// Whose footprint is being chosen (one part, or several at once), and
    /// what to call them.
    parts: Vec<Uuid>,
    title: String,
    /// The footprint they have now (`None` when they differ), and the one
    /// picked (empty for none).
    current: Option<String>,
    picked: String,
    /// The sidebar as it was, put back afterwards.
    was_shown: bool,
    was_tab: LibraryTab,
    was_activity: Activity,
    was_collapsed: HashSet<String>,
}

impl FootprintChoice {
    /// The name of the footprint picked.
    pub(crate) fn picked(&self) -> &String {
        &self.picked
    }
}

/// The footprint drawing's size in the Footprint row, in window pixels.
const CARD_W: f32 = 64.0;
const CARD_H: f32 = 44.0;

/// The Footprint row's pencil, saying the footprint can be changed. The row
/// itself takes the click.
fn pencil() -> Div {
    div().flex_none().w(px(20.0)).h(px(20.0)).p(px(3.0)).child(
        canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, cx| {
                paint_icon(Icon::Pencil, bounds, rgb(QUIET), window, cx)
            },
        )
        .size_full(),
    )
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

/// Where row `index` of the list starts, below the top of its scrolling.
fn row_top(index: usize) -> f32 {
    ROWS_PAD + index as f32 * (LIBRARY_ROW_H + ROW_GAP)
}

impl SheetView {
    /// The "Footprint" card for `parts`: [`Self::footprint_line`], and `eye`
    /// if given.
    pub(crate) fn footprint_row_for(
        &self,
        parts: Vec<Uuid>,
        current: Option<&str>,
        eye: Option<Stateful<Div>>,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .p(px(6.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(rgb(CARD_EDGE))
            .bg(rgb(palette::WHITE))
            .child(self.footprint_line(parts, current, cx))
            .children(eye)
    }

    /// The footprint `parts` have: a small drawing of the one they share, its
    /// name (*Mixed* when theirs differ) and pad count, and a pencil.
    /// Clicking it starts choosing one for all of them in the library
    /// sidebar; the word Footprint and its help are in the tooltip.
    pub(crate) fn footprint_line(
        &self,
        parts: Vec<Uuid>,
        current: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = match current {
            None => div().italic().child("Mixed"),
            Some("") => div().child("None"),
            Some(name) => div()
                .font_family(crate::fonts::MONO)
                .child(name.to_string()),
        };
        let drawing = current
            .filter(|name| !name.is_empty())
            .and_then(|name| self.footprint_drawing(name, cx));
        let pads = drawing
            .as_ref()
            .map(|footprint| match footprint.pads.len() {
                1 => "1 pad".to_string(),
                n => format!("{n} pads"),
            });
        let current = current.map(str::to_string);
        let words = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .child(name.min_w(px(0.0)).truncate().text_sm())
            .children(pads.map(|pads| div().text_xs().text_color(rgb(QUIET)).child(pads)));
        div()
            .id("footprint-choice")
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(6.0))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .tooltip(help_tip(
                "Footprint",
                part_field_help(InspectorField::Footprint),
            ))
            .child(footprint_card(
                drawing,
                self.layer_look.theme,
                CARD_W,
                CARD_H,
            ))
            .child(words)
            .child(pencil())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.start_footprint_choice(parts.clone(), current.as_deref(), window, cx)
                }),
            )
    }

    /// The drawing of library footprint `name`, if it has been read; if not,
    /// it's read straight after this frame and the panel drawn again.
    fn footprint_drawing(&self, name: &str, cx: &mut Context<Self>) -> Option<Arc<Footprint>> {
        if let Some(found) = self.library.thumbs.footprint(name) {
            return Some(found);
        }
        if !self.library.thumbs.has_footprint(name) {
            let (name, view) = (name.to_string(), cx.entity());
            cx.defer(move |cx| {
                view.update(cx, |this, cx| {
                    let root = crate::library_location::library_root();
                    let file = root.and_then(|r| ecad_core::footprints::path_of(&r, &name));
                    this.library.thumbs.load_footprint(&name, file.as_deref());
                    cx.notify();
                })
            });
        }
        None
    }

    /// Start choosing a footprint for `parts`, whose footprint is `current`
    /// (`None` when theirs differ): the sidebar shows the library's
    /// footprints, all of them, with theirs (or the first part's) picked and
    /// in view.
    pub(crate) fn start_footprint_choice(
        &mut self,
        parts: Vec<Uuid>,
        current: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        let infos: Vec<&PartInfo> = parts
            .iter()
            .filter_map(|id| {
                self.drawing
                    .pages
                    .iter()
                    .flat_map(|page| page.parts.iter())
                    .find(|p| p.id == *id)
                    .and_then(|p| p.info.as_ref())
            })
            .collect();
        let whose = match infos.as_slice() {
            [one] => one.reference(),
            _ => format!("{} parts", parts.len()),
        };
        let first = infos
            .first()
            .map(|info| info.footprint.clone())
            .unwrap_or_default();
        let current = current.map(str::to_string);
        let pick_from = current.clone().unwrap_or(first);
        // Folders are folded as the library is read, so read it first.
        self.ensure_library();
        let (was_shown, was_tab, was_activity, was_collapsed) =
            match self.library.footprint_choice.take() {
                Some(choice) => (
                    choice.was_shown,
                    choice.was_tab,
                    choice.was_activity,
                    choice.was_collapsed,
                ),
                None => (
                    self.show_left,
                    self.library.tab,
                    self.activity,
                    self.library.collapsed.clone(),
                ),
            };
        self.open_activity(Activity::Library);
        self.library.tab = LibraryTab::Footprints;
        self.library.search = None;
        let picked = self
            .library
            .footprints
            .iter()
            .find(|listed| same_footprint(&listed.name, &pick_from))
            .map(|listed| listed.name.clone())
            .unwrap_or_default();
        self.open_folders_of(&picked);
        self.library.footprint_choice = Some(FootprintChoice {
            parts,
            title: format!("Footprint for {whose}").trim().to_string(),
            current,
            picked,
            was_shown,
            was_tab,
            was_activity,
            was_collapsed,
        });
        self.reveal_picked(true);
        self.update_caret_blink(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The chooser's rows, in order: the empty name for no footprint (while
    /// nothing is searched for), then the list's, `None` for a folder's.
    fn choice_rows(&self) -> Vec<Option<String>> {
        let none = self.library_query().is_none();
        let none = none.then(|| Some(String::new()));
        let rows = self.footprint_rows().into_iter();
        let rows = rows.map(|row| row.map(str::to_string));
        none.into_iter().chain(rows).collect()
    }

    /// Scroll the sidebar's list to the picked footprint: near the top when
    /// `jump` (on starting), otherwise only as far as it takes to show it.
    fn reveal_picked(&self, jump: bool) {
        let Some(choice) = self.library.footprint_choice.as_ref() else {
            return;
        };
        let rows = self.choice_rows();
        let picked = Some(&choice.picked);
        let Some(index) = rows.iter().position(|row| row.as_ref() == picked) else {
            return;
        };
        let top = row_top(index);
        let scroll = &self.library.scroll;
        let shown: f32 = scroll.offset().y.into();
        let shown = -shown;
        let height: f32 = scroll.bounds().size.height.into();
        let wanted = if jump || height <= 0.0 {
            top - REVEAL_MARGIN
        } else if top < shown {
            top - ROWS_PAD
        } else if top + LIBRARY_ROW_H > shown + height {
            top + LIBRARY_ROW_H + ROWS_PAD - height
        } else {
            return;
        };
        scroll.set_offset(point(px(0.0), px(-wanted.max(0.0))));
    }

    /// Pick the footprint `step` rows above (negative) or below the one
    /// picked, in the chooser's list; those in folded folders are passed over.
    pub(crate) fn step_footprint_choice(&mut self, step: isize) {
        let rows: Vec<String> = self.choice_rows().into_iter().flatten().collect();
        let Some(choice) = self.library.footprint_choice.as_mut() else {
            return;
        };
        if rows.is_empty() {
            return;
        }
        let at = rows.iter().position(|n| *n == choice.picked).unwrap_or(0);
        let to = at.saturating_add_signed(step).min(rows.len() - 1);
        choice.picked = rows[to].clone();
        self.reveal_picked(false);
    }

    /// A key that the chooser takes while it is open: Esc cancels, Enter
    /// saves, ↑ ↓ pick. False for any other key.
    pub(crate) fn footprint_choice_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.library.footprint_choice.is_none() {
            return false;
        }
        match key {
            "escape" => self.end_footprint_choice(),
            "enter" | "return" => self.save_footprint_choice(cx),
            "up" => self.step_footprint_choice(-1),
            "down" => self.step_footprint_choice(1),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The library's folded folders, as they are to be saved with the
    /// drawing: as they were before choosing a footprint.
    pub(crate) fn collapsed_to_save(&self) -> &HashSet<String> {
        let choice = self.library.footprint_choice.as_ref();
        choice.map_or(&self.library.collapsed, |choice| &choice.was_collapsed)
    }

    /// Whether the library sidebar is open, and on which list, as it is to
    /// be saved with the drawing: as it was before choosing a footprint.
    pub(crate) fn library_to_save(&self) -> (bool, LibraryTab, Activity) {
        match self.library.footprint_choice.as_ref() {
            Some(choice) => (choice.was_shown, choice.was_tab, choice.was_activity),
            None => (self.show_left, self.library.tab, self.activity),
        }
    }

    /// Stop choosing, putting the sidebar back as it was.
    pub(crate) fn end_footprint_choice(&mut self) {
        if let Some(choice) = self.library.footprint_choice.take() {
            self.show_left = choice.was_shown;
            self.activity = choice.was_activity;
            self.library.tab = choice.was_tab;
            self.library.collapsed = choice.was_collapsed;
            self.library.search = None;
        }
    }

    /// Give the part the footprint picked, and stop choosing.
    pub(crate) fn save_footprint_choice(&mut self, cx: &mut Context<Self>) {
        let Some(choice) = self.library.footprint_choice.as_ref() else {
            return;
        };
        let (parts, picked) = (choice.parts.clone(), choice.picked.clone());
        self.end_footprint_choice();
        self.choose_footprint(&parts, &picked, cx);
    }

    /// Give `parts` footprint `name`, on the schematic and the board, as one
    /// undo step.
    pub(crate) fn choose_footprint(&mut self, parts: &[Uuid], name: &str, cx: &mut Context<Self>) {
        self.edit(|this| {
            let mut changed = false;
            for &part in parts {
                changed |= Arc::make_mut(&mut this.drawing).set_footprint(part, name);
            }
            changed
        });
        cx.notify();
    }

    /// The strip at the top of the sidebar while choosing: whose footprint,
    /// Cancel and Save.
    pub(crate) fn footprint_choice_banner(&self, cx: &Context<Self>) -> Option<Div> {
        let choice = self.library.footprint_choice.as_ref()?;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(rgb(BANNER_BG))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(choice.title.clone()),
                )
                .child(action_button(
                    cx,
                    "footprint-cancel",
                    "Cancel",
                    false,
                    |this, cx| {
                        this.end_footprint_choice();
                        cx.notify();
                    },
                ))
                .child(action_button(
                    cx,
                    "footprint-save",
                    "Save",
                    true,
                    |this, cx| this.save_footprint_choice(cx),
                )),
        )
    }

    /// The None row at the top of the chooser's list (while nothing is
    /// searched for).
    pub(crate) fn footprint_choice_none_row(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let choice = self.library.footprint_choice.as_ref()?;
        if self.library_query().is_some() {
            return None;
        }
        let picked = choice.picked.is_empty();
        let current = choice
            .current
            .as_deref()
            .is_some_and(|c| c.trim().is_empty());
        let row = library_row("library-footprint-none", 0)
            .child(div().w(px(30.0)).h(px(20.0)).flex_none())
            .child(row_name("None".to_string(), None))
            .children(current.then(|| div().text_xs().text_color(rgb(QUIET)).child("current")));
        Some(self.choice_row_actions(row, String::new(), picked, cx))
    }

    /// Footprint `index` of the library as a row of the chooser: picked by a
    /// click, saved by a double-click.
    pub(crate) fn footprint_choice_row(
        &self,
        index: usize,
        depth: usize,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let choice = self.library.footprint_choice.as_ref()?;
        let name = &self.library.footprints.get(index)?.name;
        let current = choice
            .current
            .as_deref()
            .is_some_and(|c| same_footprint(name, c));
        let row = library_row(("library-footprint", index), depth)
            .child(footprint_thumb(
                self.library.thumbs.footprint(name),
                self.layer_look.theme,
            ))
            .child(row_name(name.clone(), self.library_query()))
            .children(current.then(|| div().text_xs().text_color(rgb(QUIET)).child("current")));
        Some(self.choice_row_actions(row, name.clone(), *name == choice.picked, cx))
    }

    /// A chooser row lit if it is `picked`, which picks `name` when clicked
    /// and saves it when double-clicked.
    fn choice_row_actions(
        &self,
        row: Stateful<Div>,
        name: String,
        picked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let row = if picked { row.bg(rgb(PICKED_BG)) } else { row };
        row.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                if let Some(choice) = this.library.footprint_choice.as_mut() {
                    choice.picked = name.clone();
                }
                if ev.click_count >= 2 {
                    this.save_footprint_choice(cx);
                }
                cx.notify();
            }),
        )
        .into_any_element()
    }

    /// The name of the footprint picked, while choosing.
    pub(crate) fn picked_footprint(&self) -> Option<&str> {
        self.library
            .footprint_choice
            .as_ref()
            .map(|choice| choice.picked.as_str())
    }

    /// The foot of the sidebar while choosing: the picked footprint drawn
    /// large, with its pad count, size and description.
    pub(crate) fn footprint_choice_preview(&self) -> Option<Div> {
        let name = self.picked_footprint()?;
        let column = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(6.0))
            .border_t_1()
            .border_color(rgb(palette::BORDER_PANEL));
        let Some(footprint) = self.library.thumbs.footprint(name) else {
            return Some(
                column.child(
                    div()
                        .h(px(PREVIEW_H))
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
                ),
            );
        };
        let b = footprint.bounds();
        let pads = footprint.pads.iter().filter(|p| !p.unplated).count();
        let holes = footprint.pads.len() - pads;
        let mut facts = format!("{pads} pads · {:.2} × {:.2} mm", b.w, b.h);
        if holes > 0 {
            facts.push_str(&format!(" · {holes} holes"));
        }
        let description = footprint.description.clone();
        let shown = footprint.clone();
        let theme = self.layer_look.theme;
        let mut column = column
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, _cx| {
                        crate::render::paint_footprint_preview(&shown, theme, bounds, window)
                    },
                )
                .w_full()
                .h(px(PREVIEW_H)),
            )
            .child(div().text_xs().text_color(rgb(QUIET)).child(facts));
        if !description.is_empty() {
            column = column.child(div().text_xs().text_color(rgb(QUIET)).child(description));
        }
        Some(column)
    }
}

/// The height of the large drawing at the foot of the sidebar.
const PREVIEW_H: f32 = 180.0;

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
