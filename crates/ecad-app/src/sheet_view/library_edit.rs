//! Editing a library part or footprint in a sheet of its own. **Edit** in a
//! part's details (for a copy of a library part) or by its Footprint opens
//! it as a drawing of its own in place of yours: a part on a sheet, with the
//! schematic tools; a footprint as loose pads and drawing on a small board,
//! with the footprint tools. A bar along the bottom says what's being
//! edited, with **Save** (once something has changed) and **Close**.
//!
//! Save (or ⌘S) writes it back to the library, and redraws the copies of a
//! part in your drawing (one undo step there) or the placements of a
//! footprint. Close puts your drawing back as it was, asking first if there
//! are changes not saved. Your drawing is saved before an edit starts, and
//! isn't autosaved or touched while it's put aside.
//!
//! A part file opened by its path (from Finder, the command line or File ▸
//! Open) is edited the same way, in the library or not.

use std::path::{Path, PathBuf};

use super::segmented::action_button;
use super::*;
use ecad_core::draft::{drafts_of, DraftItem};
use ecad_core::part_library::{
    for_editing_units, library_definition, library_definition_units, merge_parts, refresh_copies,
};
use ecad_core::{Board, Size};

/// What is being edited, and where it saves to.
pub(crate) enum EditKind {
    /// A library part: its file, and its path in the library (as copies
    /// link to it), or its whole path when it isn't in the library, which no
    /// copy links to.
    Part { file: PathBuf, rel: String },
    /// A library footprint: its file, the footprint as last saved (for what
    /// isn't drawn: its text, attributes and description), and where its
    /// origin sits on the editing board.
    Footprint {
        file: PathBuf,
        original: Footprint,
        at: Pt,
    },
}

/// An edit in progress, holding your drawing while it's put aside.
pub(crate) struct LibraryEdit {
    pub(crate) kind: EditKind,
    /// What the bar and the window title call it.
    pub(crate) title: String,
    drawing: Arc<Drawing>,
    path: Option<PathBuf>,
    display_name: String,
    pub(super) dirty: bool,
    history: ecad_core::history::History,
    view: ViewState,
}

impl LibraryEdit {
    /// The files open here: what's edited, and the drawing put aside.
    pub(super) fn files(&self) -> impl Iterator<Item = &Path> {
        let (EditKind::Part { file, .. } | EditKind::Footprint { file, .. }) = &self.kind;
        std::iter::once(file.as_path()).chain(self.path.as_deref())
    }
}

/// Whether `path` is a part's file, by its name.
pub(crate) fn is_part_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("ecadpart"))
}

/// `file`'s path in the library at `root`, as copies link to it, or its whole
/// path when it's somewhere else.
fn path_in(root: Option<&Path>, file: &Path) -> String {
    // Either may be named through a link, or from the current folder.
    let whole = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let file = whole(file);
    let rel = root.and_then(|root| file.strip_prefix(whole(root)).ok());
    rel.unwrap_or(&file).to_string_lossy().into_owned()
}

impl SheetView {
    /// Open library part `rel` (a path in the library) for editing.
    pub(crate) fn edit_library_part(&mut self, rel: &str, cx: &mut Context<Self>) {
        let Some(root) = crate::library_location::library_root() else {
            return;
        };
        let file = root.join(rel);
        match ecad_core::document::load_part(&file) {
            Ok(part) => self.edit_part(&part, file, rel, cx),
            Err(error) => {
                self.problem(format!("Could not open {}: {error:#}", file.display()));
                cx.notify();
            }
        }
    }

    /// Edit `part`, read from `file`, which may be anywhere.
    pub(crate) fn edit_part_file(&mut self, part: &Part, file: PathBuf, cx: &mut Context<Self>) {
        let rel = path_in(crate::library_location::library_root().as_deref(), &file);
        self.edit_part(part, file, &rel, cx);
    }

    /// Edit `part`, saved in `file` and linked to as `rel`.
    fn edit_part(&mut self, part: &Part, file: PathBuf, rel: &str, cx: &mut Context<Self>) {
        let mut drawing = Drawing::new_drawing();
        let Size(w, h) = drawing.sheet_size;
        let at = Pt::new(w / 2.0, h / 2.0).snapped(GRID_PITCH);
        let placed = for_editing_units(part, at);
        let area = placed
            .iter()
            .map(|part| part.bounds())
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| Rect::from_corners(at, at));
        drawing.pages[0].parts.extend(placed);
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let name = name.strip_suffix(".ecadpart").unwrap_or(name);
        drawing.pages[0].name = name.to_string();
        self.begin_library_edit(
            EditKind::Part {
                file,
                rel: rel.to_string(),
            },
            format!("part {name}"),
            drawing,
            cx,
        );
        self.viewport.target = Some(area);
    }

    /// Open library footprint `name` for editing.
    pub(crate) fn edit_footprint(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(file) = crate::library_location::library_root()
            .and_then(|root| ecad_core::footprints::path_of(&root, name))
        else {
            self.problem(format!("There's no footprint {name} in the library"));
            cx.notify();
            return;
        };
        let original = match ecad_core::document::load_footprint(&file) {
            Ok(footprint) => footprint,
            Err(error) => {
                self.problem(format!("Could not open {}: {error:#}", file.display()));
                cx.notify();
                return;
            }
        };
        // A square board a little bigger than the footprint, its origin in
        // the middle, the board in the middle of the sheet.
        let b = original.keep_out().union(original.bounds());
        let reach = [b.x, b.y, b.max_x(), b.max_y()]
            .into_iter()
            .fold(5.0_f64, |m, v| m.max(v.abs()));
        let side = (2.0 * reach + 10.0).ceil();
        let at = Pt::new(side / 2.0, side / 2.0);
        let mut drawing = Drawing::new_drawing();
        let Size(w, h) = drawing.sheet_size;
        let scale = (200.0 / side).clamp(1.0, 8.0);
        let board = Board {
            outline: Board::rectangle(Size::new(side, side), Pt::ORIGIN),
            origin: Pt::new(w / 2.0 - side * scale / 2.0, h / 2.0 - side * scale / 2.0)
                .snapped(GRID_PITCH),
            scale,
            drafts: drafts_of(&original, at),
            auto_place: false,
            ..Board::default()
        };
        let frame = board.frame();
        drawing.pages[0].name = original.name.clone();
        drawing.pages[0].board = Some(board);
        let title = format!("footprint {}", original.name);
        self.begin_library_edit(
            EditKind::Footprint { file, original, at },
            title,
            drawing,
            cx,
        );
        self.in_pcb = true;
        self.viewport.target = Some(frame);
    }

    /// Put your drawing aside and show `drawing` for editing.
    fn begin_library_edit(
        &mut self,
        kind: EditKind,
        title: String,
        drawing: Drawing,
        cx: &mut Context<Self>,
    ) {
        if self.library_edit.is_some() {
            self.end_library_edit(cx);
        }
        // Your drawing is saved as it is, before it's put aside.
        if self.file.path.is_some() && self.file.dirty {
            self.autosave();
        }
        self.drawing = self.drawing_to_save();
        let view = self.capture_view();
        let edit = LibraryEdit {
            kind,
            title: title.clone(),
            drawing: std::mem::replace(&mut self.drawing, Arc::new(drawing)),
            path: self.file.path.take(),
            display_name: std::mem::replace(&mut self.display_name, format!("Editing {title}")),
            dirty: std::mem::take(&mut self.file.dirty),
            history: std::mem::take(&mut self.history),
            view,
        };
        self.clear_for_drawing();
        self.viewport.fits = false;
        self.library_edit = Some(Box::new(edit));
        self.edit_close_confirm = false;
        cx.notify();
    }

    /// Whether the board has no edge: while a footprint is edited, it is
    /// drawn on solder mask that fills the view, with no sheet behind it.
    pub(crate) fn board_is_endless(&self) -> bool {
        self.library_edit
            .as_ref()
            .is_some_and(|edit| matches!(edit.kind, EditKind::Footprint { .. }))
    }

    /// The part being edited, while a library part is: the first part on
    /// the sheet with details. Its details stand in for the sheet's.
    pub(crate) fn edited_part(&self) -> Option<Uuid> {
        let edit = self.library_edit.as_ref()?;
        if !matches!(edit.kind, EditKind::Part { .. }) {
            return None;
        }
        self.drawing
            .pages
            .get(self.page_index)?
            .parts
            .iter()
            .find(|part| part.info.is_some())
            .map(|part| part.id)
    }

    /// What the panels show for a footprint being edited when nothing on it
    /// is picked, in place of the sheet's or the board's settings.
    pub(crate) fn footprint_edit_details(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let Some(EditKind::Footprint { original, .. }) =
            self.library_edit.as_ref().map(|e| &e.kind)
        else {
            return None;
        };
        let pads = self.board_ref().map_or(0, |board| {
            board
                .drafts
                .iter()
                .filter(|draft| matches!(draft.item, DraftItem::Pad(_)))
                .count()
        });
        let name = original.name.clone();
        let (card, open) = self.details_card("edited-footprint", name, None, None, cx);
        Some(
            card.children(open.then(|| super::rules_panel::quiet(format!("{pads} pads"))))
                .id("edited-footprint-card")
                .tooltip(super::help::help_tip(
                    "Footprint",
                    "Pick pads or drawing to change them.",
                )),
        )
    }

    /// Put your drawing back, leaving the edit.
    pub(crate) fn end_library_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.library_edit.take() else {
            return;
        };
        let edit = *edit;
        self.drawing = edit.drawing;
        self.file.path = edit.path;
        self.display_name = edit.display_name;
        self.file.dirty = edit.dirty;
        self.history = edit.history;
        self.clear_for_drawing();
        self.apply_view_state(&edit.view);
        self.edit_close_confirm = false;
        self.library.entries = None;
        cx.notify();
    }

    /// Close, asking first if there are changes not saved.
    pub(crate) fn close_library_edit(&mut self, cx: &mut Context<Self>) {
        if self.file.dirty {
            self.edit_close_confirm = true;
            cx.notify();
        } else {
            self.end_library_edit(cx);
        }
    }

    /// Save the edit back to the library.
    pub(crate) fn save_library_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.library_edit.as_mut() else {
            return;
        };
        match &mut edit.kind {
            EditKind::Part { file, rel } => {
                let parts = self
                    .drawing
                    .pages
                    .first()
                    .map(|page| page.parts.clone())
                    .unwrap_or_default();
                let Some(mut definition) = (if parts.iter().any(|part| {
                    part.unit.is_some()
                        || part
                            .exploded_from
                            .as_ref()
                            .is_some_and(|from| from.unit.is_some())
                }) {
                    library_definition_units(&parts, GRID_PITCH)
                } else {
                    merge_parts(&parts).map(|merged| library_definition(&merged, GRID_PITCH).0)
                }) else {
                    self.problem("Nothing to save: no part on the sheet has details");
                    cx.notify();
                    return;
                };
                definition.link = None;
                if let Err(error) = ecad_core::document::save_part(&definition, &*file) {
                    let text = format!("Could not save {}: {error:#}", file.display());
                    self.problem(text);
                    cx.notify();
                    return;
                }
                // Redraw the copies in your drawing, as one undo step there.
                let before = edit.drawing.as_ref().clone();
                let redrawn = refresh_copies(
                    Arc::make_mut(&mut edit.drawing),
                    rel,
                    &definition,
                    Uuid::nil(),
                );
                if redrawn > 0 {
                    edit.history.push(before);
                    // Saved straight away, so quitting mid-edit keeps it.
                    // Not over changes made to it outside meanwhile: those
                    // are asked about when the edit closes.
                    edit.dirty = true;
                    let own = edit.path.as_ref();
                    let safe = own.filter(|p| !ecad_core::file_mark::changed(p, self.file.mark));
                    let saved = safe.and_then(|path| {
                        let drawing = edit.drawing.as_ref();
                        ecad_core::document::save_drawing_as(drawing, path, self.file.as_text).ok()
                    });
                    if saved.is_some() {
                        self.file.mark = saved;
                        edit.dirty = false;
                    }
                }
            }
            EditKind::Footprint { file, original, at } => {
                let Some(board) = self.drawing.pages.first().and_then(|p| p.board.as_ref()) else {
                    return;
                };
                let saved = board.footprint_at(*at, original);
                if let Err(error) = ecad_core::document::save_footprint(&saved, &*file) {
                    let text = format!("Could not save {}: {error:#}", file.display());
                    self.problem(text);
                    cx.notify();
                    return;
                }
                // The drawing being edited from takes the saved footprint
                // in place of its own copy.
                if ecad_core::footprints::keeps(&edit.drawing, &saved.name) {
                    ecad_core::footprints::replace(Arc::make_mut(&mut edit.drawing), &saved);
                    edit.dirty = true;
                }
                self.footprint_cache.remove(&saved.name);
                *original = saved;
            }
        }
        self.file.dirty = false;
        self.library.entries = None;
        cx.notify();
    }

    /// The bar along the bottom while editing: what's being edited, and
    /// Save and Close (or, closing with changes, Discard and Keep Editing).
    pub(crate) fn library_edit_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.library_edit.as_ref()?;
        let state = if self.file.dirty { " (changed)" } else { "" };
        let mut bar = div()
            .absolute()
            .bottom(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(BOTTOM_CHROME))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(10.0))
            .bg(rgb(palette::WARNING_BG))
            .border_t_1()
            .border_color(rgb(palette::WARNING_BORDER))
            .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .child(format!("Editing {}{state}", edit.title)),
            );
        if self.edit_close_confirm {
            bar = bar
                .child(div().text_sm().child("Close without saving?"))
                .child(action_button(
                    cx,
                    "edit-discard",
                    "Discard",
                    true,
                    |this, cx| this.end_library_edit(cx),
                ))
                .child(action_button(
                    cx,
                    "edit-keep",
                    "Keep Editing",
                    false,
                    |this, cx| {
                        this.edit_close_confirm = false;
                        cx.notify();
                    },
                ));
        } else {
            // Save shows only once there is something to save.
            if self.file.dirty {
                bar = bar.child(action_button(cx, "edit-save", "Save", true, |this, cx| {
                    this.save_library_edit(cx)
                }));
            }
            bar = bar.child(action_button(
                cx,
                "edit-close",
                "Close",
                false,
                |this, cx| this.close_library_edit(cx),
            ));
        }
        Some(bar.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use ecad_core::document::{load_part, save_part};
    use gpui::TestAppContext;

    use super::*;

    /// A folder of the test's own.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ecad_part_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A part from the starter library, in a file of its own at `path`.
    fn put_part(path: &Path) -> Part {
        let from = "../../Library/Battery/CR2032 Holder.ecadpart";
        let part = load_part(Path::new(env!("CARGO_MANIFEST_DIR")).join(from)).unwrap();
        save_part(&part, path).unwrap();
        part
    }

    #[test]
    fn part_files_are_told_by_their_names() {
        assert!(is_part_file(Path::new("/a/R.ecadpart")));
        assert!(is_part_file(Path::new("R.ECADPART")));
        assert!(!is_part_file(Path::new("/a/R.ecad")));
        assert!(!is_part_file(Path::new("ecadpart")));
    }

    /// Only a file in the library is one that copies link to.
    #[test]
    fn a_part_is_known_by_its_place_in_the_library() {
        let root = folder("place");
        std::fs::create_dir_all(root.join("Resistors")).unwrap();
        let file = root.join("Resistors/10k.ecadpart");
        put_part(&file);
        assert_eq!(path_in(Some(&root), &file), "Resistors/10k.ecadpart");
        let whole = file.canonicalize().unwrap();
        for elsewhere in [None, Some(root.join("Resistors/none"))] {
            let rel = path_in(elsewhere.as_deref(), &file);
            assert_eq!(rel, whole.to_string_lossy());
        }
    }

    /// Opened by its path, a part is edited over the drawing, saved to its
    /// own file, and the drawing comes back.
    #[gpui::test]
    fn a_part_file_opens_for_editing(cx: &mut TestAppContext) {
        let file = folder("open").join("Holder.ecadpart");
        put_part(&file);
        let view = cx.new(|cx| SheetView::new(Drawing::new_drawing(), "Mine".into(), None, cx));
        view.update(cx, |view, cx| {
            view.load_path(&file, cx);
            assert_eq!(view.display_name, "Editing part Holder");
            assert_eq!(view.file.path, None);

            let id = view.edited_part().expect("the part is on the sheet");
            view.push_undo();
            let parts = &mut Arc::make_mut(&mut view.drawing).pages[0].parts;
            let part = parts.iter_mut().find(|part| part.id == id).unwrap();
            part.info.as_mut().unwrap().value = "changed".into();
            view.save_library_edit(cx);
            assert!(!view.file.dirty);
            let saved = load_part(&file).unwrap();
            assert_eq!(saved.info.unwrap().value, "changed");

            view.close_library_edit(cx);
            assert_eq!(view.display_name, "Mine");
            assert!(view.library_edit.is_none());
        });
    }

    /// One that isn't a part says so, and leaves the drawing showing.
    #[gpui::test]
    fn a_broken_part_file_is_a_problem(cx: &mut TestAppContext) {
        let file = folder("broken").join("Broken.ecadpart");
        std::fs::write(&file, "not a part").unwrap();
        let view = cx.new(|cx| SheetView::new(Drawing::new_drawing(), "Mine".into(), None, cx));
        view.update(cx, |view, cx| {
            view.load_path(&file, cx);
            assert_eq!(view.display_name, "Mine");
            assert!(view.library_edit.is_none());
        });
    }
}
