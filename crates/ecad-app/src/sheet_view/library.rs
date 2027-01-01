//! The library sidebar: a switch between the library's parts and its
//! footprints, each shown as a folder tree of rows with a small drawing and a
//! pencil to edit, and the library's folder at the foot. Parts can be dragged
//! onto the sheet; while dragging, the part's symbol follows the pointer. A
//! search (`library_search.rs`) can put plain parts at the top to be given the
//! value typed.

use std::borrow::Cow;

use super::library_rows::{
    edit_pencil, library_row, named_row, part_thumb, LibraryTab, LIBRARY_ROW_H,
};
use super::library_search::matches_search;
use super::segmented::{chooser, Choice};
use super::*;
use crate::render::draw_primitive;
use crate::sheet_theme::SheetColours;

/// One part found in the parts library.
#[derive(Clone)]
pub(crate) struct LibraryEntry {
    pub(crate) rel: String,
    pub(crate) path: PathBuf,
}

/// A part being dragged from the library to the sheet.
#[derive(Clone)]
pub(crate) struct LibraryDrag {
    /// Library-relative path, used to link the placed copy.
    pub(crate) rel: String,
    pub(crate) path: PathBuf,
    /// Display name, without the file extension.
    pub(crate) name: String,
    /// Which unit of a multi-unit part is being dragged (1 for an ordinary
    /// part).
    pub(crate) unit: usize,
    /// The value it's to have, rather than the library's.
    pub(crate) value: Option<String>,
}

impl LibraryDrag {
    /// The part as the library has it, but for the value it's to have.
    pub(crate) fn read(&self) -> anyhow::Result<Part> {
        let mut part = ecad_core::document::load_part(&self.path)?;
        if let Some(value) = &self.value {
            ecad_core::part_search::give_value(&mut part, value);
        }
        Ok(part)
    }

    fn new(entry: &LibraryEntry, unit: usize) -> Self {
        Self {
            rel: entry.rel.clone(),
            path: entry.path.clone(),
            name: part_name(&entry.rel),
            unit,
            value: None,
        }
    }
}

/// The file name of a library part without its `.ecadpart` extension.
pub(super) fn part_name(rel: &str) -> String {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    file.strip_suffix(".ecadpart").unwrap_or(file).to_string()
}

#[derive(Default)]
struct Folder {
    name: String,
    /// Library-relative path of this folder (the collapse key).
    rel: String,
    folders: Vec<Folder>,
    /// Indices into the scanned library entries.
    parts: Vec<usize>,
}

/// The folder tree of library items named by `rels`, their paths within the
/// library: an item's index in `rels` is filed in its folder, if `keep` keeps
/// it (a search, say), given its index and path. `inside` is the folder they
/// are all in, for the folders' own paths.
fn build_tree(inside: &str, rels: &[&str], keep: impl Fn(usize, &str) -> bool) -> Folder {
    let mut root = Folder::default();
    for (index, rel) in rels.iter().enumerate() {
        if !keep(index, rel) {
            continue;
        }
        let segments: Vec<&str> = rel.split('/').collect();
        let mut node = &mut root;
        for (depth, segment) in segments.iter().enumerate() {
            if depth + 1 == segments.len() {
                node.parts.push(index);
                break;
            }
            let rel = format!("{inside}{}", segments[..=depth].join("/"));
            let pos = match node.folders.iter().position(|f| f.name == *segment) {
                Some(pos) => pos,
                None => {
                    node.folders.push(Folder {
                        name: (*segment).to_string(),
                        rel,
                        ..Folder::default()
                    });
                    node.folders.len() - 1
                }
            };
            node = &mut node.folders[pos];
        }
    }
    root
}

/// The rows showing of `folder`, in the order they're listed: `None` for a
/// folder's own, and the index of an item in one that isn't `collapsed`.
fn shown_rows(folder: &Folder, collapsed: &HashSet<String>, out: &mut Vec<Option<usize>>) {
    for child in &folder.folders {
        out.push(None);
        if !collapsed.contains(&child.rel) {
            shown_rows(child, collapsed, out);
        }
    }
    out.extend(folder.parts.iter().copied().map(Some));
}

/// What the folders of footprints are kept as, being beside the parts' own.
const IN_FOOTPRINTS: &str = "Footprints/";

/// Draws one item's row, given its index and folder depth.
type RowOf<'a> = &'a dyn Fn(&SheetView, usize, usize) -> AnyElement;

impl SheetView {
    pub(super) fn ensure_library(&mut self) {
        if self.library.entries.is_some() {
            return;
        }
        let root = crate::library_location::library_root();
        self.library.footprints = root
            .as_deref()
            .map(ecad_core::footprints::list)
            .unwrap_or_default();
        self.library.thumbs.clear();
        self.library.searched = None;
        self.library.footprints_kept.clear();
        self.library.entries = Some(scan_library(root));
        if self.library.default_collapsed {
            self.fold_library_categories();
        } else if self.library.fold_footprints {
            self.fold_footprint_folders();
        }
    }

    /// Fold every folder of footprints.
    pub(super) fn fold_footprint_folders(&mut self) {
        for listed in &self.library.footprints {
            for (at, _) in listed.rel.match_indices('/') {
                let folder = format!("{IN_FOOTPRINTS}{}", &listed.rel[..at]);
                self.library.collapsed.insert(folder);
            }
        }
        self.library.fold_footprints = false;
    }

    /// Open the folders the footprint called `name` is in.
    pub(super) fn open_folders_of(&mut self, name: &str) {
        let listed = self.library.footprints.iter().find(|f| f.name == name);
        let Some(rel) = listed.map(|listed| listed.rel.clone()) else {
            return;
        };
        for (at, _) in rel.match_indices('/') {
            let folder = format!("{IN_FOOTPRINTS}{}", &rel[..at]);
            self.library.collapsed.remove(&folder);
        }
    }

    /// The folders to list as folded: none while searching, so every one
    /// holding a match is open.
    fn folded(&self) -> Cow<'_, HashSet<String>> {
        match self.library_query() {
            Some(_) => Cow::Owned(HashSet::new()),
            None => Cow::Borrowed(&self.library.collapsed),
        }
    }

    /// The rows of the Footprints list: `None` for a folder's.
    pub(super) fn footprint_rows(&self) -> Vec<Option<&str>> {
        let tree = self.library_tree(LibraryTab::Footprints, None);
        let mut rows = Vec::new();
        shown_rows(&tree, &self.folded(), &mut rows);
        let name = |index: usize| self.library.footprints[index].name.as_str();
        rows.into_iter().map(|row| row.map(name)).collect()
    }

    /// The rows of the Parts list, by index: `None` for a folder's.
    pub(super) fn part_rows(&self) -> Vec<Option<usize>> {
        let found = self.part_matches().map(|(found, _)| found);
        let tree = self.library_tree(LibraryTab::Parts, found.as_ref());
        let mut rows = Vec::new();
        shown_rows(&tree, &self.folded(), &mut rows);
        rows
    }

    /// The Library activity's body: the parts and footprints, with their
    /// search box and the library's folder, filling the left panel.
    pub(crate) fn library_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_library();
        let tab = self.library.tab;
        let choosing_part = self.library.part_choice.is_some();
        let matches = match tab {
            LibraryTab::Parts => {
                self.read_for_search();
                self.part_matches()
            }
            LibraryTab::Footprints => None,
        };
        let (found, offers) = matches.map_or((None, Vec::new()), |(f, o)| (Some(f), o));
        // A part keeps its value when it's changed: none is offered with one.
        let offers = if choosing_part { Vec::new() } else { offers };
        let tree = self.library_tree(tab, found.as_ref());
        let searching = self.library_query().is_some();
        let mut shown = Vec::new();
        shown_rows(&tree, &self.folded(), &mut shown);
        let shown: Vec<usize> = shown.into_iter().flatten().collect();
        self.load_thumbs(tab, &shown);

        let cx: &Context<Self> = cx;
        let rows = match tab {
            _ if searching && shown.is_empty() && !offers.is_empty() => div().into_any_element(),
            _ if searching && shown.is_empty() => div()
                .p(px(6.0))
                .text_sm()
                .text_color(rgb(palette::TEXT_SUBTLE))
                .child("No matches")
                .into_any_element(),
            LibraryTab::Parts => self.folder_rows(
                &tree,
                0,
                &|this, index, depth| this.part_row(index, depth, None, cx),
                cx,
            ),
            LibraryTab::Footprints => self.folder_rows(
                &tree,
                0,
                &|this, index, depth| this.library_footprint_row(index, depth, cx),
                cx,
            ),
        };
        let parts = self.library.entries.as_ref().map_or(0, Vec::len);
        let footprints = self.library.footprints.len();
        let switch = chooser(
            cx,
            "library-tab",
            vec![
                Choice::text(format!("Parts ({parts})"), LibraryTab::Parts),
                Choice::text(format!("Footprints ({footprints})"), LibraryTab::Footprints),
            ],
            tab,
            |this, tab, _cx| this.library.tab = tab,
        );

        // The switch (and the search box) stay put above the rows, which
        // scroll, and the library's folder below them.
        // While a footprint or part is being chosen, its strip stands in for the
        // switch: the list stays as it is.
        let banner = self
            .footprint_choice_banner(cx)
            .or_else(|| self.part_choice_banner(cx));
        let switch = banner.is_none().then_some(switch);
        let switch_row = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(div().flex_1().flex().justify_center().children(switch))
            .child(self.library_search_button(cx));
        let header = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(6.0))
            .border_b_1()
            .border_color(rgb(palette::BORDER_PANEL))
            .children(banner)
            .child(switch_row)
            .children(self.library_search_field(cx));
        // Not while choosing: the list picks then.
        let only_here = (!self.choosing_in_library())
            .then(|| self.only_in_drawing_note(tab))
            .flatten();
        let rows = div()
            .flex()
            .flex_col()
            .gap(px(1.0))
            .children(only_here)
            .children(self.footprint_choice_none_row(cx))
            .children(
                offers
                    .iter()
                    .map(|offer| self.part_row(offer.index, 0, Some(&offer.value), cx)),
            )
            .child(rows);
        div()
            .id("ecad-library")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("ecad-library-rows")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.library.scroll)
                    .p(px(6.0))
                    .child(rows),
            )
            .children(self.footprint_choice_preview())
            .children(self.part_choice_preview())
            .child(self.library_folder_footer(cx))
            .into_any_element()
    }

    /// The folder tree of the list `tab` shows: the items matching the
    /// search, if there is one (`found`, for the parts).
    fn library_tree(&self, tab: LibraryTab, found: Option<&HashSet<usize>>) -> Folder {
        let search = self.library_query().unwrap_or_default();
        match tab {
            LibraryTab::Parts => {
                let entries = self.library.entries.as_deref().unwrap_or_default();
                let rels: Vec<&str> = entries.iter().map(|e| e.rel.as_str()).collect();
                build_tree("", &rels, |index, _| {
                    found.is_none_or(|f| f.contains(&index))
                })
            }
            LibraryTab::Footprints => {
                let listed = self.library.footprints.iter();
                let rels: Vec<&str> = listed.map(|f| f.rel.as_str()).collect();
                build_tree(IN_FOOTPRINTS, &rels, |_, rel| matches_search(rel, search))
            }
        }
    }

    /// Read the drawings for the thumbnails of the `shown` rows of `tab`.
    fn load_thumbs(&mut self, tab: LibraryTab, shown: &[usize]) {
        match tab {
            LibraryTab::Parts => {
                let paths: Vec<PathBuf> = shown
                    .iter()
                    .filter_map(|&i| self.library.entries.as_ref()?.get(i))
                    .map(|entry| entry.path.clone())
                    .collect();
                for path in paths {
                    self.library.thumbs.load_part(&path);
                }
            }
            LibraryTab::Footprints => {
                let library = &mut self.library;
                // The footprint picked too, for the large drawing.
                let picked = library.footprint_choice.as_ref().map(|c| c.picked());
                for (i, listed) in library.footprints.iter().enumerate() {
                    if picked == Some(&listed.name) || shown.contains(&i) {
                        let file = Some(listed.path.as_path());
                        library.thumbs.load_footprint(&listed.name, file);
                    }
                }
            }
        }
    }

    fn folder_rows(
        &self,
        folder: &Folder,
        depth: usize,
        row: RowOf<'_>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(px(1.0));
        for child in &folder.folders {
            let collapsed =
                self.library_query().is_none() && self.library.collapsed.contains(&child.rel);
            let marker = if collapsed { "▸" } else { "▾" };
            let rel = child.rel.clone();
            let folder_row = div()
                .id(ElementId::Name(
                    format!("library-folder:{}", child.rel).into(),
                ))
                .flex()
                .flex_none()
                .items_center()
                .h(px(LIBRARY_ROW_H))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .pl(px(4.0 + depth as f32 * 12.0))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette::HOVER_BG_PALE)))
                .child(format!("{marker} {}", child.name))
                .on_click(cx.listener(move |this, _ev: &ClickEvent, _window, cx| {
                    this.toggle_folder(&rel, cx)
                }));
            column = column.child(folder_row);
            if !collapsed {
                column = column.child(self.folder_rows(child, depth + 1, row, cx));
            }
        }
        for &index in &folder.parts {
            column = column.child(row(self, index, depth));
        }
        column.into_any_element()
    }

    /// One part of the library: its symbol, its name, what it is and a
    /// pencil. The row can be dragged onto the sheet. With a `value`, it's the
    /// part offered with that value, which is its name here.
    fn part_row(
        &self,
        index: usize,
        depth: usize,
        value: Option<&str>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(entry) = self.library.entries.as_ref().and_then(|l| l.get(index)) else {
            return div().into_any_element();
        };
        let definition = self.library.thumbs.part(&entry.path);
        // While another part is being chosen for one, rows pick instead.
        if let Some(row) = self.part_choice_row(index, depth, cx) {
            return row;
        }
        let multi = definition
            .as_ref()
            .filter(|part| part.is_multi_unit())
            .map(|part| part.unit_count());
        let unit = definition
            .as_ref()
            .map(|part| self.next_unit_number(&entry.rel, part))
            .unwrap_or(1);
        let mut drag = LibraryDrag::new(entry, unit);
        if let Some(value) = value {
            drag.name = value.to_string();
            drag.value = Some(value.to_string());
        }
        let label = drag.name.clone();
        let about = definition.as_ref().and_then(|part| part.info.as_ref());
        let about = about.map(|info| info.description.clone());
        let sheet = self.view();
        let colours = self.looks.sheet().colours();
        // The pencil and Update are for the library's part, as it is.
        let as_it_is = self.library_edit.is_none() && value.is_none();
        let edit = as_it_is.then(|| {
            let rel = entry.rel.clone();
            edit_pencil(("library-edit", index), "Edit", cx, move |this, cx| {
                this.edit_library_part(&rel, cx)
            })
        });
        // Copies the library file would redraw: Update brings them up.
        let update = (as_it_is && self.copies_behind(entry) > 0).then(|| {
            let entry = entry.clone();
            super::library_behind::row_action(
                ("library-part-update", index),
                "Update copies",
                "Copies in this drawing are from an older version: redraw them from the library",
                cx,
                move |this, cx| this.update_copies_from_library(&entry, cx),
            )
        });
        let id = match value {
            Some(_) => "library-offer",
            None => "library-part",
        };
        library_row((id, index), depth)
            .child(part_thumb(definition))
            .child(named_row(
                label,
                about.unwrap_or_default(),
                self.library_query(),
            ))
            .children(multi.map(|count| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child(format!("{count} units"))
            }))
            .children(update)
            .children(edit)
            .on_drag(drag, move |drag: &LibraryDrag, _offset, _window, cx| {
                cx.new(|_| LibraryDragPreview::new(drag, sheet, colours))
            })
            .into_any_element()
    }

    fn toggle_folder(&mut self, rel: &str, cx: &mut Context<Self>) {
        if !self.library.collapsed.remove(rel) {
            self.library.collapsed.insert(rel.to_string());
        }
        cx.notify();
    }
}

/// The part's symbol that follows the pointer while a part is dragged to the
/// sheet, drawn at its size on the sheet, just where a drop would put it.
pub(crate) struct LibraryDragPreview {
    symbol: Option<Part>,
    /// The unit of a multi-unit part being dragged.
    unit: usize,
    /// The sheet's mapping to the screen when the drag began, and its
    /// colours.
    sheet: View,
    colours: &'static SheetColours,
}

impl LibraryDragPreview {
    fn new(drag: &LibraryDrag, sheet: View, colours: &'static SheetColours) -> Self {
        Self {
            symbol: drag.read().ok(),
            unit: drag.unit,
            sheet,
            colours,
        }
    }
}

impl Render for LibraryDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let symbol = self.symbol.clone();
        let unit = self.unit;
        let sheet = self.sheet;
        let colours = self.colours;
        // The symbol is painted at the pointer, wherever this element sits.
        canvas(
            move |_bounds, _window, _cx| (),
            move |_bounds, _state, window, cx| {
                if let Some(symbol) = symbol.as_ref() {
                    paint_preview(symbol, unit, &sheet, colours, window, cx);
                }
            },
        )
        .w(px(1.0))
        .h(px(1.0))
    }
}

/// Where a part dropped at `pointer` lands: its origin, snapped to the grid.
pub(crate) fn landing_point(sheet: &View, pointer: Point<Pixels>) -> Pt {
    sheet.model_at(pointer).snapped(GRID_PITCH)
}

/// Draw `symbol` as it looks while being dragged onto the sheet: at its size
/// on the sheet, just where dropping it would put it. Shapes picked up from
/// the toolbar are drawn the same way.
pub(crate) fn paint_preview(
    symbol: &Part,
    unit: usize,
    sheet: &View,
    colours: &SheetColours,
    window: &mut Window,
    cx: &mut App,
) {
    let at = landing_point(sheet, window.mouse_position());
    for item in symbol
        .unit_items(unit)
        .iter()
        .filter(|item| !item.is_hidden())
    {
        let color = colours.of(item);
        let mut item = item.clone();
        item.move_by(at);
        draw_primitive(&item, color, sheet, window, cx);
    }
}

fn scan_library(root: Option<PathBuf>) -> Vec<LibraryEntry> {
    let Some(root) = root else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    collect_parts(&root, &root, &mut entries);
    entries.sort_by(|a, b| a.rel.cmp(&b.rel));
    entries
}

fn collect_parts(root: &Path, dir: &Path, out: &mut Vec<LibraryEntry>) {
    let Ok(paths) = ecad_core::disk::list(dir) else {
        return;
    };
    for path in paths {
        if ecad_core::disk::is_dir(&path) {
            if path.file_name().and_then(|n| n.to_str()) == Some("Footprints") {
                continue;
            }
            collect_parts(root, &path, out);
        } else if path.extension().and_then(|x| x.to_str()) == Some("ecadpart") {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            out.push(LibraryEntry { rel, path });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{build_tree, landing_point, part_name, shown_rows, IN_FOOTPRINTS};
    use crate::render::View;
    use ecad_core::Pt;
    use gpui::point;
    use gpui::px;
    use std::collections::HashSet;

    #[test]
    fn part_names_drop_the_extension_and_folders() {
        assert_eq!(
            part_name("Connectors/JST PH/JST PH 2P.ecadpart"),
            "JST PH 2P"
        );
        assert_eq!(part_name("Resistors/0402/10k.ecadpart"), "10k");
        assert_eq!(part_name("bare.ecadpart"), "bare");
        assert_eq!(part_name("odd.name.ecadpart"), "odd.name");
    }

    #[test]
    fn the_tree_groups_parts_into_their_folders() {
        let tree = build_tree(
            "",
            &[
                "Alpha/one.ecadpart",
                "Alpha/two.ecadpart",
                "Beta/sub/three.ecadpart",
            ],
            |_, _| true,
        );

        assert_eq!(tree.folders.len(), 2);
        assert!(tree.parts.is_empty());

        let alpha = &tree.folders[0];
        assert_eq!(alpha.name, "Alpha");
        assert_eq!(alpha.rel, "Alpha");
        assert!(alpha.folders.is_empty());
        assert_eq!(alpha.parts, vec![0, 1]);

        let beta = &tree.folders[1];
        assert_eq!(beta.name, "Beta");
        assert_eq!(beta.parts.len(), 0);
        assert_eq!(beta.folders.len(), 1);
        assert_eq!(beta.folders[0].rel, "Beta/sub");
        assert_eq!(beta.folders[0].parts, vec![2]);
    }

    #[test]
    fn flat_names_are_all_at_the_top() {
        let tree = build_tree(IN_FOOTPRINTS, &["SOT-23", "R_0603", "MX_1u"], |_, _| true);
        assert!(tree.folders.is_empty());
        assert_eq!(tree.parts, vec![0, 1, 2]);
    }

    #[test]
    fn a_search_keeps_only_matches_in_their_folders() {
        let rels = [
            "Passives/R 0603",
            "Passives/C 0805",
            "ICs/XIAO",
            "R 0603 loose",
        ];
        let tree = build_tree(IN_FOOTPRINTS, &rels, |_, rel| rel.contains("0603"));
        assert_eq!(tree.parts, vec![3]);
        assert_eq!(tree.folders.len(), 1);
        assert_eq!(tree.folders[0].name, "Passives");
        assert_eq!(tree.folders[0].rel, "Footprints/Passives");
        assert_eq!(tree.folders[0].parts, vec![0]);
    }

    #[test]
    fn only_rows_in_open_folders_are_shown() {
        let tree = build_tree("", &["A/one", "A/two", "B/sub/three", "top"], |_, _| true);
        let mut all = Vec::new();
        shown_rows(&tree, &HashSet::new(), &mut all);
        let folder = None;
        let a = [folder, Some(0), Some(1)];
        assert_eq!(all[..3], a);
        assert_eq!(all[3..], [folder, folder, Some(2), Some(3)]);

        let closed: HashSet<String> = ["B".to_string()].into_iter().collect();
        let mut open = Vec::new();
        shown_rows(&tree, &closed, &mut open);
        assert_eq!(open[..3], a);
        assert_eq!(open[3..], [folder, Some(3)]);
    }

    #[test]
    fn a_drop_lands_on_the_grid_point_nearest_the_pointer() {
        let sheet = View {
            zoom: 4.0,
            ox: 100.0,
            oy: 50.0,
            sheet_h: 297.0,
        };
        let pointer = sheet.sp(Pt::new(42.0, 118.0));
        assert_eq!(landing_point(&sheet, pointer), Pt::new(40.0, 120.0));
        let corner = point(px(100.0), px(50.0 + 297.0 * 4.0));
        assert_eq!(landing_point(&sheet, corner), Pt::new(0.0, 0.0));
    }
}
