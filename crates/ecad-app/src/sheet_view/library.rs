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
            column = column.child(self.part_row(index, depth, entries));
        }
        column.into_any_element()
    }

    fn part_row(&self, index: usize, depth: usize, entries: &[LibraryEntry]) -> AnyElement {
        let Some(entry) = entries.get(index) else {
            return div().into_any_element();
        };
        let drag = LibraryDrag::new(entry);
        let label = drag.name.clone();
        div()
            .id(("library-part", index))
            .text_sm()
            .pl(px(16.0 + depth as f32 * 12.0))
            .py(px(2.0))
            .rounded(px(3.0))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(0xeeeeee)))
            .child(label)
            .on_drag(drag, |drag: &LibraryDrag, _offset, _window, cx| {
                cx.new(|_| LibraryDragPreview::new(drag))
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

const PREVIEW_SYMBOL: f32 = 86.0;
const PREVIEW_PAD: f32 = 6.0;
const PREVIEW_INK: Rgba = Rgba {
    r: 0.13,
    g: 0.13,
    b: 0.15,
    a: 1.0,
};

/// The part's symbol that follows the pointer while a part is dragged to the
/// sheet. Only the symbol is drawn, centred on the pointer.
pub(crate) struct LibraryDragPreview {
    symbol: Option<Part>,
}

impl LibraryDragPreview {
    fn new(drag: &LibraryDrag) -> Self {
        Self {
            symbol: ecad_core::document::load_part(&drag.path).ok(),
        }
    }
}

impl Render for LibraryDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let symbol = self.symbol.clone();
        div()
            .w(px(PREVIEW_SYMBOL))
            .h(px(PREVIEW_SYMBOL))
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |_bounds, _state, window, cx| {
                        let Some(symbol) = symbol.as_ref() else {
                            return;
                        };
                        let Some(view) = preview_view(symbol, PREVIEW_SYMBOL) else {
                            return;
                        };
                        let pointer = window.mouse_position();
                        let view =
                            centred_on(view, PREVIEW_SYMBOL, (pointer.x.into(), pointer.y.into()));
                        for item in symbol.visible_items() {
                            let color = if item.color.luminance() > 0.7 {
                                PREVIEW_INK
                            } else {
                                to_gpui(item.color)
                            };
                            draw_primitive(item, color, &view, window, cx);
                        }
                    },
                )
                .w(px(PREVIEW_SYMBOL))
                .h(px(PREVIEW_SYMBOL)),
            )
            .into_any_element()
    }
}

/// Move a preview transform so its `size`-pixel box sits centred on `centre`, a
/// point in window pixels.
fn centred_on(mut view: View, size: f32, centre: (f32, f32)) -> View {
    view.ox += centre.0 - size / 2.0;
    view.oy += centre.1 - size / 2.0;
    view
}

/// A transform that fits the part's items into a `size` pixel square, with the
/// symbol's bounding box centred in that square.
fn preview_view(part: &Part, size: f32) -> Option<View> {
    let mut min = Pt::new(f64::INFINITY, f64::INFINITY);
    let mut max = Pt::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut include = |p: Pt| {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    };
    for item in part.visible_items() {
        for point in &item.points {
            include(*point);
        }
        if matches!(item.kind, PrimitiveKind::Pin) {
            for (a, b) in item.pin_segments() {
                include(a);
                include(b);
            }
        }
    }
    if !min.x.is_finite() || max.x < min.x || max.y < min.y {
        return None;
    }

    let avail = (size - PREVIEW_PAD * 2.0).max(1.0);
    let w = ((max.x - min.x) as f32).max(0.5);
    let h = ((max.y - min.y) as f32).max(0.5);
    let zoom = (avail / w).min(avail / h);
    Some(View {
        zoom,
        ox: PREVIEW_PAD + (avail - w * zoom) / 2.0 - min.x as f32 * zoom,
        oy: PREVIEW_PAD + (avail - h * zoom) / 2.0,
        sheet_h: max.y as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::{build_tree, centred_on, part_name, preview_view, LibraryEntry, PREVIEW_PAD};
    use ecad_core::{Part, Primitive, PrimitiveKind, Pt};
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
    fn the_preview_fits_the_symbol_inside_its_box() {
        let mut item = Primitive::template(PrimitiveKind::Line);
        item.points = vec![Pt::new(0.0, 0.0), Pt::new(10.0, 10.0)];
        let part = Part::new(vec![item], None);

        let view = preview_view(&part, 100.0).expect("a view for one line");
        for p in [Pt::new(0.0, 0.0), Pt::new(10.0, 10.0)] {
            let screen = view.sp(p);
            let x: f32 = screen.x.into();
            let y: f32 = screen.y.into();
            assert!((PREVIEW_PAD..=100.0 - PREVIEW_PAD).contains(&x), "x {x}");
            assert!((PREVIEW_PAD..=100.0 - PREVIEW_PAD).contains(&y), "y {y}");
        }
    }

    #[test]
    fn an_empty_part_has_no_preview() {
        assert!(preview_view(&Part::new(Vec::new(), None), 100.0).is_none());
    }

    #[test]
    fn the_preview_is_centred_on_the_pointer() {
        let mut item = Primitive::template(PrimitiveKind::Line);
        item.points = vec![Pt::new(0.0, 0.0), Pt::new(10.0, 10.0)];
        let part = Part::new(vec![item], None);

        let view = preview_view(&part, 100.0).expect("a view for one line");
        let view = centred_on(view, 100.0, (300.0, 200.0));

        // The middle of the symbol's bounding box lands on the pointer.
        let a = view.sp(Pt::new(0.0, 0.0));
        let b = view.sp(Pt::new(10.0, 10.0));
        let (ax, bx): (f32, f32) = (a.x.into(), b.x.into());
        let (ay, by): (f32, f32) = (a.y.into(), b.y.into());
        assert!(((ax + bx) / 2.0 - 300.0).abs() < 0.01, "x centre");
        assert!(((ay + by) / 2.0 - 200.0).abs() < 0.01, "y centre");
    }
}
