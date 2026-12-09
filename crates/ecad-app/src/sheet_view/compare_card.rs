//! Visual diff (S8): **File ▸ Compare With…** opens the Changes card at the
//! top of the Details panel. It lists the commits that changed the drawing's
//! file (when it's in a git repository) and **Another File…**; choosing one
//! compares the drawing as it is now with that version
//! ([`ecad_core::diff::compare`]). The parts and nets added, removed and
//! changed are listed, and marked on the sheet: a box round each part
//! (green added, amber changed), a removed part drawn faintly in red where
//! it was, and changed nets' wires in amber. Click a row, or **Previous** /
//! **Next**, to go to it. The list follows edits.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Weak;

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::action_button;
use super::*;
use crate::render::ChangeMarks;
use crate::settings::canvas::{DIFF_ADDED, DIFF_CHANGED, DIFF_REMOVED};
use ecad_core::diff::{self, Diff, Kind, Version};
use ecad_core::netlist::ItemRef;
use ecad_core::Extent;

/// How many commits are offered.
const VERSIONS: usize = 12;

/// The Changes card's state.
pub(crate) struct Compare {
    /// Commits that changed the file, newest first.
    versions: Vec<Version>,
    /// What's compared with: its name, and the drawing.
    against: Option<(String, Arc<Drawing>)>,
    /// Why the last choice couldn't be read.
    note: Option<String>,
    /// The diff, for the drawing it was worked out on.
    cache: RefCell<Option<(Weak<Drawing>, Rc<Diff>)>>,
    /// The change gone to last (parts first, then nets).
    at: Option<usize>,
}

/// One row of the list.
enum Entry<'a> {
    Part(&'a diff::PartDiff),
    Net(&'a diff::NetDiff),
}

fn colour(kind: Kind) -> Rgba {
    match kind {
        Kind::Added => DIFF_ADDED,
        Kind::Removed => DIFF_REMOVED,
        Kind::Changed => DIFF_CHANGED,
    }
}

fn entry(diff: &Diff, i: usize) -> Option<Entry<'_>> {
    match diff.parts.get(i) {
        Some(p) => Some(Entry::Part(p)),
        None => diff.nets.get(i - diff.parts.len()).map(Entry::Net),
    }
}

impl Compare {
    /// The diff against the drawing as it is now.
    fn diff(&self, now: &Arc<Drawing>) -> Option<Rc<Diff>> {
        let (_, old) = self.against.as_ref()?;
        let mut cache = self.cache.borrow_mut();
        if let Some((made_from, diff)) = cache.as_ref() {
            if made_from.upgrade().is_some_and(|d| Arc::ptr_eq(&d, now)) {
                return Some(diff.clone());
            }
        }
        let diff = Rc::new(diff::compare(old, now));
        *cache = Some((Arc::downgrade(now), diff.clone()));
        Some(diff)
    }
}

impl SheetView {
    /// Open the Changes card, listing the versions to compare with.
    pub(crate) fn open_compare(&mut self, cx: &mut Context<Self>) {
        let versions = self
            .path
            .as_deref()
            .map(|p| diff::versions(p, VERSIONS))
            .unwrap_or_default();
        self.compare = Some(Compare {
            versions,
            against: None,
            note: None,
            cache: RefCell::new(None),
            at: None,
        });
        self.show_right = true;
        self.right_tab = RightTab::Details;
        cx.notify();
    }

    fn compare_with(&mut self, name: String, old: Result<Drawing, String>, cx: &mut Context<Self>) {
        let Some(compare) = self.compare.as_mut() else {
            return;
        };
        match old {
            Ok(old) => {
                compare.against = Some((name, Arc::new(old)));
                compare.note = None;
                compare.at = None;
                *compare.cache.borrow_mut() = None;
            }
            Err(error) => compare.note = Some(error),
        }
        cx.notify();
    }

    fn compare_with_version(&mut self, index: usize, cx: &mut Context<Self>) {
        let (Some(path), Some(version)) = (
            self.path.clone(),
            self.compare
                .as_ref()
                .and_then(|c| c.versions.get(index))
                .cloned(),
        ) else {
            return;
        };
        let old = diff::read_at_commit(&path, &version.rev).map_err(|e| format!("{e:#}"));
        let name = format!("{} ({})", version.rev, version.when);
        self.compare_with(name, old, cx);
    }

    fn compare_with_file(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Compare with a drawing".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file")
                .to_string();
            let old = ecad_core::document::load_drawing(&path).map_err(|e| format!("{e:#}"));
            cx.update(|app| {
                this.update(app, |view, cx| view.compare_with(name, old, cx))
                    .ok();
            })
            .ok();
        })
        .detach();
    }

    /// Go to change `index`: its sheet, centred on it, a part selected.
    fn go_to_change(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(compare) = self.compare.as_ref() else {
            return;
        };
        let Some(diff) = compare.diff(&self.drawing) else {
            return;
        };
        let Some(old) = compare.against.as_ref().map(|(_, d)| d.clone()) else {
            return;
        };
        let find = |drawing: &Drawing, page: usize, id: Uuid| {
            drawing
                .pages
                .get(page)
                .and_then(|p| p.parts.iter().find(|part| part.id == id))
                .map(|part| part.bounds())
        };
        let (page, place, part) = match entry(&diff, index) {
            None => return,
            Some(Entry::Part(p)) if p.kind == Kind::Removed => {
                (p.page, find(&old, p.page, p.id), None)
            }
            Some(Entry::Part(p)) => (p.page, find(&self.drawing, p.page, p.id), Some(p.id)),
            Some(Entry::Net(n)) => {
                let page = n.page.unwrap_or(self.page_index);
                let bounds = n
                    .items
                    .iter()
                    .filter_map(|r| find(&self.drawing, page, r.part))
                    .reduce(|a, b| a.union(b));
                (page, bounds, None)
            }
        };
        let page = page.min(self.drawing.pages.len().saturating_sub(1));
        // Nothing to centre on: where the view is now.
        let centre = place.map(|r| r.center()).unwrap_or_else(|| {
            let (x, y) = self.sheet_area_centre();
            Pt::new(
                ((x - self.ox) / self.zoom) as f64,
                (self.sheet_h - (y - self.oy) / self.zoom) as f64,
            )
        });
        if let Some(c) = self.compare.as_mut() {
            c.at = Some(index);
        }
        self.reveal(page, centre, part, cx);
    }

    fn step_change(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(compare) = self.compare.as_ref() else {
            return;
        };
        let Some(diff) = compare.diff(&self.drawing) else {
            return;
        };
        let count = diff.parts.len() + diff.nets.len();
        if count == 0 {
            return;
        }
        let next = match compare.at {
            None if by < 0 => count - 1,
            None => 0,
            Some(at) => (at as isize + by).rem_euclid(count as isize) as usize,
        };
        self.go_to_change(next, cx);
    }

    /// What to mark on sheet `page`: parts boxed or drawn where they were,
    /// and changed nets' wires and labels in colour.
    pub(crate) fn change_marks(&self, page: usize) -> (ChangeMarks, HashMap<ItemRef, Rgba>) {
        let mut marks = ChangeMarks::default();
        let mut nets = HashMap::new();
        let Some(compare) = self.compare.as_ref() else {
            return (marks, nets);
        };
        let Some(diff) = compare.diff(&self.drawing) else {
            return (marks, nets);
        };
        let old = compare.against.as_ref().map(|(_, d)| d.clone());
        for p in diff.parts.iter().filter(|p| p.page == page) {
            if p.kind == Kind::Removed {
                let was = old.as_ref().and_then(|d| {
                    d.pages
                        .get(page)
                        .and_then(|pg| pg.parts.iter().find(|part| part.id == p.id))
                });
                marks.removed.extend(was.cloned());
            } else {
                marks.parts.insert(p.id, colour(p.kind));
            }
        }
        for n in &diff.nets {
            for item in &n.items {
                nets.insert(*item, colour(n.kind));
            }
        }
        (marks, nets)
    }

    /// The Changes card, while comparing.
    pub(crate) fn compare_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let compare = self.compare.as_ref()?;
        let mut out = card().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Changes"),
                )
                .child(action_button(
                    cx,
                    "compare-done",
                    "Done",
                    false,
                    |this, cx| {
                        this.compare = None;
                        cx.notify();
                    },
                )),
        );
        if let Some(note) = &compare.note {
            out = out.child(
                div()
                    .text_sm()
                    .text_color(rgb(palette::ERROR))
                    .child(note.clone()),
            );
        }
        let Some((name, _)) = compare.against.as_ref() else {
            // Choosing what to compare with.
            out = out.child(quiet(if compare.versions.is_empty() {
                "Compare this drawing with another file (its file isn't in a git \
                 repository, or has no commits)."
                    .into()
            } else {
                "Compare this drawing with a commit, or another file:".into()
            }));
            for (i, version) in compare.versions.iter().enumerate() {
                out = out.child(
                    div()
                        .id(("compare-version", i))
                        .flex()
                        .flex_col()
                        .px(px(4.0))
                        .py(px(2.0))
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
                        .child(div().text_sm().child(version.summary.clone()))
                        .child(quiet(format!("{} · {}", version.rev, version.when)))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.compare_with_version(i, cx)),
                        ),
                );
            }
            out = out.child(action_button(
                cx,
                "compare-file",
                "Another File…",
                false,
                |this, cx| this.compare_with_file(cx),
            ));
            return Some(out);
        };
        let diff = compare.diff(&self.drawing)?;
        out = out.child(quiet(format!(
            "Since {name}: {}.",
            diff.summary().to_lowercase()
        )));
        if !diff.is_empty() {
            out = out.child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(action_button(
                        cx,
                        "compare-prev",
                        "Previous",
                        false,
                        |this, cx| this.step_change(-1, cx),
                    ))
                    .child(action_button(
                        cx,
                        "compare-next",
                        "Next",
                        true,
                        |this, cx| this.step_change(1, cx),
                    )),
            );
        }
        let count = diff.parts.len() + diff.nets.len();
        for i in 0..count {
            let (kind, text, heading) = match entry(&diff, i) {
                Some(Entry::Part(p)) => (p.kind, p.text(), (i == 0).then_some("Parts")),
                Some(Entry::Net(n)) => {
                    (n.kind, n.text(), (i == diff.parts.len()).then_some("Nets"))
                }
                None => continue,
            };
            if let Some(heading) = heading {
                out = out.child(
                    div()
                        .pt(px(4.0))
                        .text_xs()
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(heading),
                );
            }
            let mut row = div()
                .id(("change", i))
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(4.0))
                .py(px(2.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
                .child(
                    div()
                        .size(px(8.0))
                        .rounded(px(4.0))
                        .flex_none()
                        .bg(colour(kind)),
                )
                .child(div().text_sm().child(text))
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_change(i, cx)));
            if compare.at == Some(i) {
                row = row.bg(rgb(palette::ACTIVE_BG));
            }
            out = out.child(row);
        }
        out = out.child(action_button(
            cx,
            "compare-again",
            "Compare With Another…",
            false,
            |this, cx| this.open_compare(cx),
        ));
        Some(out)
    }
}
