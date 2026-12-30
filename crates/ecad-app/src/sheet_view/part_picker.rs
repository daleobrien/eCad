//! Changing a placed part for another in its place
//! ([`ecad_core::part_change`]): **Change Part…** in its details turns the
//! library sidebar's Parts list into a chooser, as choosing a footprint does
//! (`footprint_picker.rs`), with a strip naming the part, **Cancel** and
//! **Change**. The foot shows the part picked and what changing to it would
//! do: how many pins match, and which that are wired or can swap don't.
//!
//! A click or ↑ ↓ picks; Change, Enter or a double-click makes the change, as
//! one undo step; Cancel or Esc leaves the part as it was. Either way the
//! sidebar goes back to how it was.

use ecad_core::part_change::{change, Changed, Lost, Refused};

use super::footprint_picker::PREVIEW_H;
use super::library::part_name;
use super::library_rows::{library_row, named_row, part_thumb, LibraryTab};
use super::library_state::SidebarWas;
use super::messages::counted;
use super::segmented::action_button;
use super::*;
use crate::render::paint_part_thumbnail;

const QUIET: u32 = palette::TEXT_MUTED;
/// The most room what the change would do takes, before it scrolls.
const FACTS_H: f32 = 190.0;

/// Another part being chosen for a placed one, in the library sidebar.
pub(crate) struct PartChoice {
    part: Uuid,
    /// Its reference.
    whose: String,
    /// The library part it is now, if it's from the library.
    current: Option<String>,
    picked: Option<Picked>,
    pub(super) was: SidebarWas,
}

/// The library part picked, and what changing to it would do.
struct Picked {
    rel: String,
    path: PathBuf,
    /// None for the one it is already.
    would: Option<Result<Changed, Refused>>,
}

impl SheetView {
    /// Start changing the one part selected, from the command palette.
    pub(crate) fn change_selected_part(&mut self, cx: &mut Context<Self>) {
        let mut parts = self
            .selected_parts()
            .into_iter()
            .filter(|p| p.info.is_some());
        let one = match (parts.next(), parts.next()) {
            (Some(part), None) => Some(part.id),
            _ => None,
        };
        match one {
            Some(id) => self.start_part_choice(id, cx),
            None => self.notice("Select the one part to change first."),
        }
        cx.notify();
    }

    /// Start choosing another part for `part`: the sidebar shows the
    /// library's parts, with the one it is in view.
    pub(crate) fn start_part_choice(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.end_footprint_choice();
        self.end_part_choice();
        let mut parts = self.drawing.pages.iter().flat_map(|page| &page.parts);
        let Some(found) = parts.find(|p| p.id == part) else {
            return;
        };
        let Some(info) = found.info.as_ref() else {
            return;
        };
        let whose = info.reference();
        let current = found.link.as_ref().map(|link| link.path.clone());
        // Folders are folded as the library is read, so read it first.
        self.ensure_library();
        let was = self.sidebar_now();
        self.open_activity(Activity::Library);
        self.library.tab = LibraryTab::Parts;
        self.library.search = None;
        self.library.part_choice = Some(PartChoice {
            part,
            whose,
            current: current.clone(),
            picked: None,
            was,
        });
        // One gone from where it was may be in another folder.
        let entries = self.library.entries.as_deref().unwrap_or_default();
        let found = current.and_then(|rel| {
            let here = entries.iter().position(|e| e.rel == rel);
            let named = |e: &LibraryEntry| file_name(&e.rel) == file_name(&rel);
            here.or_else(|| entries.iter().position(named))
        });
        if let Some(index) = found {
            let rel = entries[index].rel.clone();
            for (at, _) in rel.match_indices('/') {
                self.library.collapsed.remove(&rel[..at]);
            }
            self.pick_part(index, true);
        }
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// Pick part `index` of the library, and work out what changing to it
    /// would do, on a copy of the drawing.
    fn pick_part(&mut self, index: usize, jump: bool) {
        let entry = self.library.entries.as_ref().and_then(|l| l.get(index));
        let Some(entry) = entry.cloned() else {
            return;
        };
        self.library.thumbs.load_part(&entry.path);
        let definition = self.library.thumbs.part(&entry.path);
        let ink = (self.ink_width, self.ink_color);
        let Some(choice) = self.library.part_choice.as_mut() else {
            return;
        };
        let same = choice.current.as_ref() == Some(&entry.rel);
        let would = definition.filter(|_| !same).map(|definition| {
            let mut trial = (*self.drawing).clone();
            change(&mut trial, choice.part, &entry.rel, &definition, ink)
        });
        choice.picked = Some(Picked {
            rel: entry.rel,
            path: entry.path,
            would,
        });
        let row = self.part_rows().iter().position(|row| *row == Some(index));
        if let Some(row) = row {
            self.reveal_row(row, jump);
        }
    }

    /// Pick the part `step` rows above (negative) or below the one picked;
    /// those in folded folders are passed over.
    pub(crate) fn step_part_choice(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(choice) = self.library.part_choice.as_ref() else {
            return;
        };
        let rows: Vec<usize> = self.part_rows().into_iter().flatten().collect();
        let picked = choice.picked.as_ref().map(|picked| &picked.rel);
        let entries = self.library.entries.as_deref().unwrap_or_default();
        let at = rows
            .iter()
            .position(|&i| entries.get(i).map(|e| &e.rel) == picked);
        let to = match at {
            Some(at) => at.saturating_add_signed(step).min(rows.len() - 1),
            None => 0,
        };
        if let Some(&index) = rows.get(to) {
            self.pick_part(index, false);
        }
        cx.notify();
    }

    /// A key the chooser takes while it's open: Esc cancels, Enter changes,
    /// ↑ ↓ pick. False for any other key.
    pub(crate) fn part_choice_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.library.part_choice.is_none() {
            return false;
        }
        match key {
            "escape" => self.end_part_choice(),
            "enter" | "return" => self.save_part_choice(cx),
            "up" => self.step_part_choice(-1, cx),
            "down" => self.step_part_choice(1, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Stop choosing, putting the sidebar back as it was.
    pub(crate) fn end_part_choice(&mut self) {
        if let Some(choice) = self.library.part_choice.take() {
            self.put_sidebar_back(choice.was);
        }
    }

    /// Change the part for the one picked, as one undo step, and stop
    /// choosing. While there's nothing to change to, choosing goes on.
    pub(crate) fn save_part_choice(&mut self, cx: &mut Context<Self>) {
        let Some(choice) = self.library.part_choice.as_ref() else {
            return;
        };
        let Some(picked) = choice
            .picked
            .as_ref()
            .filter(|p| matches!(p.would, Some(Ok(_))))
        else {
            return;
        };
        let (part, whose) = (choice.part, choice.whose.clone());
        let (rel, path) = (picked.rel.clone(), picked.path.clone());
        let Some(definition) = self.library.thumbs.part(&path) else {
            return;
        };
        self.end_part_choice();
        let ink = (self.ink_width, self.ink_color);
        // The drawing may have changed since it was picked.
        let mut said = Err(Refused::NoPart);
        self.edit(|this| {
            said = change(
                Arc::make_mut(&mut this.drawing),
                part,
                &rel,
                &definition,
                ink,
            );
            said.is_ok()
        });
        match said {
            Ok(done) => {
                let whose = done.renamed.unwrap_or(whose);
                self.notice(format!("{whose} is now {}.", part_name(&rel)));
            }
            Err(why) => self.problem(format!("{whose} wasn't changed. {why}")),
        }
        cx.notify();
    }

    /// The strip at the top of the sidebar while choosing: whose part, Cancel
    /// and Change.
    pub(crate) fn part_choice_banner(&self, cx: &Context<Self>) -> Option<Div> {
        let choice = self.library.part_choice.as_ref()?;
        let ready = matches!(&choice.picked, Some(p) if matches!(p.would, Some(Ok(_))));
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .bg(rgb(palette::BANNER_BG))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(format!("Change {}", choice.whose)),
                )
                .child(action_button(
                    cx,
                    "part-cancel",
                    "Cancel",
                    false,
                    |this, _cx| this.end_part_choice(),
                ))
                .child(
                    action_button(cx, "part-change", "Change", true, |this, cx| {
                        this.save_part_choice(cx)
                    })
                    .opacity(if ready { 1.0 } else { 0.4 }),
                ),
        )
    }

    /// Part `index` of the library as a row of the chooser: picked by a
    /// click, changed to by a double-click.
    pub(crate) fn part_choice_row(
        &self,
        index: usize,
        depth: usize,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let choice = self.library.part_choice.as_ref()?;
        let entry = self.library.entries.as_ref()?.get(index)?;
        let definition = self.library.thumbs.part(&entry.path);
        let about = definition.as_ref().and_then(|part| part.info.as_ref());
        let about = about.map(|info| info.description.clone());
        let current = choice.current.as_ref() == Some(&entry.rel);
        let picked = choice.picked.as_ref().is_some_and(|p| p.rel == entry.rel);
        let mut row = library_row(("library-part", index), depth)
            .child(part_thumb(definition))
            .child(named_row(
                part_name(&entry.rel),
                about.unwrap_or_default(),
                self.library_query(),
            ))
            .children(current.then(|| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(QUIET))
                    .child("current")
            }));
        if picked {
            row = row.bg(rgb(palette::ACTIVE_BG_ALT));
        }
        let row = row.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                if ev.click_count >= 2 {
                    this.save_part_choice(cx);
                } else {
                    this.pick_part(index, false);
                }
                cx.notify();
            }),
        );
        Some(row.into_any_element())
    }

    /// The foot of the sidebar while choosing: the part picked, drawn large,
    /// and what changing to it would do.
    pub(crate) fn part_choice_preview(&self) -> Option<Div> {
        let picked = self.library.part_choice.as_ref()?.picked.as_ref()?;
        let symbol = self.library.thumbs.part(&picked.path);
        let footprint = symbol.as_ref().and_then(|part| part.info.as_ref());
        let footprint = footprint.map(|info| info.footprint.clone());
        let footprint = footprint.filter(|name| !name.is_empty());
        let (facts, faults) = match &picked.would {
            Some(Ok(changed)) => said(changed),
            Some(Err(why)) => (Vec::new(), vec![why.to_string()]),
            None if symbol.is_none() => (Vec::new(), vec!["It can't be read.".to_string()]),
            None => (vec!["The part it is now".to_string()], Vec::new()),
        };
        let lines = |lines: Vec<String>| lines.into_iter().map(|line| div().child(line));
        let faults = (!faults.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .p(px(6.0))
                .rounded(px(4.0))
                .bg(rgb(palette::WARNING_BG))
                .border_1()
                .border_color(rgb(palette::WARNING_BORDER))
                .text_color(rgb(palette::INK_SOFT))
                .children(lines(faults))
        });
        let drawing = symbol.map(|symbol| {
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, cx| paint_part_thumbnail(&symbol, bounds, window, cx),
            )
            .size_full()
        });
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(6.0))
                .border_t_1()
                .border_color(rgb(palette::BORDER_PANEL))
                .child(
                    div()
                        .h(px(PREVIEW_H))
                        .bg(rgb(palette::WHITE))
                        .border_1()
                        .border_color(rgb(palette::BORDER))
                        .overflow_hidden()
                        .children(drawing),
                )
                .child(
                    div()
                        .id("part-change-facts")
                        .max_h(px(FACTS_H))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .text_xs()
                        .text_color(rgb(QUIET))
                        .children(footprint.map(|name| format!("Footprint {name}")))
                        .children(lines(facts))
                        .children(faults),
                ),
        )
    }
}

/// The file at library path `rel`, without its folders.
fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// What a change would do, in lines: what's plain, and what's lost by it.
fn said(changed: &Changed) -> (Vec<String>, Vec<String>) {
    let mut facts = Vec::new();
    facts.push(if changed.matched == changed.pins {
        format!("All {} match", counted(changed.pins, "pin"))
    } else {
        format!(
            "{} of {} match",
            changed.matched,
            counted(changed.pins, "pin")
        )
    });
    if changed.moved > 0 {
        let how = if changed.labelled {
            "joined by net labels, as there's no room for wires"
        } else {
            "their wires following"
        };
        facts.push(format!(
            "{} moved, {how}",
            counted(changed.moved, "wired pin")
        ));
    }
    if let Some(name) = &changed.renamed {
        facts.push(format!("Its reference becomes {name}"));
    }
    if !changed.by_number.is_empty() {
        let pairs = changed.by_number.iter();
        let pairs: Vec<String> = pairs.map(|(was, is)| format!("{was} to {is}")).collect();
        facts.push(format!("Matched by number alone: {}", pairs.join(", ")));
    }

    let mut faults = Vec::new();
    let pins = |which: &dyn Fn(&Lost) -> bool| {
        let pins = changed.lost.iter().filter(|lost| which(lost));
        let pins: Vec<&str> = pins.map(|lost| lost.pin.as_str()).collect();
        (!pins.is_empty()).then(|| pins.join(", "))
    };
    if let Some(pins) = pins(&|lost| lost.wired) {
        faults.push(format!(
            "Wired pins it doesn't have, left unconnected: {pins}"
        ));
    }
    if let Some(pins) = pins(&|lost| lost.swaps && !lost.wired) {
        faults.push(format!(
            "Pins it doesn't have, out of their swap sets: {pins}"
        ));
    }
    if !changed.fields.is_empty() {
        let fields = changed.fields.join(", ");
        faults.push(format!("Fields it doesn't have: {fields}"));
    }
    (facts, faults)
}

#[cfg(test)]
mod tests;
