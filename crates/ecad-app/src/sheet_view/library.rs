//! The library sidebar: a folder tree of parts that can be dragged onto the
//! sheet. While dragging, the part's symbol follows the pointer.

use super::*;
use crate::render::{draw_primitive, to_gpui};

/// A part being dragged from the library to the sheet.
#[derive(Clone)]
pub(crate) struct LibraryDrag {
    /// Library-relative path, used to link the placed copy.
    pub(crate) rel: String,
    pub(crate) path: PathBuf,
    /// Display name, without the file extension.
    pub(crate) name: String,
}

impl LibraryDrag {
    fn new(entry: &LibraryEntry) -> Self {
        Self {
            rel: entry.rel.clone(),
            path: entry.path.clone(),
            name: part_name(&entry.rel),
        }
    }
}

/// The file name of a library part without its `.ecadpart` extension.
fn part_name(rel: &str) -> String {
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

fn build_tree(entries: &[LibraryEntry]) -> Folder {
    let mut root = Folder::default();
    for (index, entry) in entries.iter().enumerate() {
        let segments: Vec<&str> = entry.rel.split('/').collect();
        let mut node = &mut root;
        for (depth, segment) in segments.iter().enumerate() {
            if depth + 1 == segments.len() {
                node.parts.push(index);
                break;
            }
            let rel = segments[..=depth].join("/");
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

impl SheetView {
    pub(crate) fn library_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_library {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        self.ensure_library();
        let entries = self.library.clone().unwrap_or_default();
        let count = entries.len();
        let tree = build_tree(&entries);
        let rows = self.folder_rows(&tree, 0, &entries, cx);

        div()
            .id("ecad-library")
            .absolute()
            .top(px(TOOLBAR_HEIGHT))
            .bottom(px(34.0))
            .left(px(0.0))
            .w(px(LIBRARY_WIDTH))
            .bg(rgb(0xfafafa))
            .border_1()
            .border_color(rgb(0xcccccc))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .p(px(6.0))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Library ({count})")),
                    )
                    .child(rows),
            )
            .into_any_element()
    }

    fn folder_rows(
        &self,
        folder: &Folder,
        depth: usize,
        entries: &[LibraryEntry],
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(px(1.0));
        for child in &folder.folders {
            let collapsed = self.library_collapsed.contains(&child.rel);
            let marker = if collapsed { "▸" } else { "▾" };
            let rel = child.rel.clone();
            let row = div()
                .id(ElementId::Name(
                    format!("library-folder:{}", child.rel).into(),
                ))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .pl(px(4.0 + depth as f32 * 12.0))
                .py(px(3.0))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(0xeeeeee)))
                .child(format!("{marker} {}", child.name))
                .on_click(cx.listener(move |this, _ev: &ClickEvent, _window, cx| {
                    this.toggle_folder(&rel, cx)
                }));
            column = column.child(row);
            if !collapsed {
                column = column.child(self.folder_rows(child, depth + 1, entries, cx));
            }
        }
        for &index in &folder.parts {
            column = column.child(self.part_row(index, depth, entries, cx));
        }
        column.into_any_element()
    }

    fn part_row(
        &self,
        index: usize,
        depth: usize,
        entries: &[LibraryEntry],
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(entry) = entries.get(index) else {
            return div().into_any_element();
        };
        let drag = LibraryDrag::new(entry);
        let label = drag.name.clone();
        let sheet = self.view();
        // Edit, beside each part, opens it in a sheet of its own.
        let rel = entry.rel.clone();
        let edit = div()
            .id(("library-edit", index))
            .px(px(4.0))
            .text_xs()
            .text_color(rgb(0x8a8a8a))
            .hover(|style| style.text_color(rgb(0x0a64e6)))
            .child("Edit")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.edit_library_part(&rel, cx)
                }),
            );
        div()
            .id(("library-part", index))
            .flex()
            .items_center()
            .text_sm()
            .pl(px(16.0 + depth as f32 * 12.0))
            .py(px(2.0))
            .rounded(px(3.0))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(0xeeeeee)))
            .child(div().flex_1().child(label))
            .children(self.library_edit.is_none().then_some(edit))
            .on_drag(drag, move |drag: &LibraryDrag, _offset, _window, cx| {
                cx.new(|_| LibraryDragPreview::new(drag, sheet))
            })
            .into_any_element()
    }

    fn toggle_folder(&mut self, rel: &str, cx: &mut Context<Self>) {
        if !self.library_collapsed.remove(rel) {
            self.library_collapsed.insert(rel.to_string());
        }
        cx.notify();
    }
}

const PREVIEW_INK: Rgba = Rgba {
    r: 0.13,
    g: 0.13,
    b: 0.15,
    a: 1.0,
};

/// The part's symbol that follows the pointer while a part is dragged to the
/// sheet, drawn at its size on the sheet, just where a drop would put it.
pub(crate) struct LibraryDragPreview {
    symbol: Option<Part>,
    /// The sheet's mapping to the screen when the drag began.
    sheet: View,
}

impl LibraryDragPreview {
    fn new(drag: &LibraryDrag, sheet: View) -> Self {
        Self {
            symbol: ecad_core::document::load_part(&drag.path).ok(),
            sheet,
        }
    }
}

impl Render for LibraryDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let symbol = self.symbol.clone();
        let sheet = self.sheet;
        // The symbol is painted at the pointer, wherever this element sits.
        canvas(
            move |_bounds, _window, _cx| (),
            move |_bounds, _state, window, cx| {
                if let Some(symbol) = symbol.as_ref() {
                    paint_preview(symbol, &sheet, window, cx);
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
pub(crate) fn paint_preview(symbol: &Part, sheet: &View, window: &mut Window, cx: &mut App) {
    let at = landing_point(sheet, window.mouse_position());
    for item in symbol.visible_items() {
        let color = if item.color.luminance() > 0.7 {
            PREVIEW_INK
        } else {
            to_gpui(item.color)
        };
        let mut item = item.clone();
        item.move_by(at);
        draw_primitive(&item, color, sheet, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{build_tree, landing_point, part_name, LibraryEntry};
    use crate::render::View;
    use ecad_core::Pt;
    use gpui::point;
    use gpui::px;
    use std::path::PathBuf;

    fn entry(rel: &str) -> LibraryEntry {
        LibraryEntry {
            rel: rel.to_string(),
            path: PathBuf::from("/tmp").join(rel),
        }
    }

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
        let entries = vec![
            entry("Alpha/one.ecadpart"),
            entry("Alpha/two.ecadpart"),
            entry("Beta/sub/three.ecadpart"),
        ];
        let tree = build_tree(&entries);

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
