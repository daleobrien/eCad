//! The pieces of the library sidebar's rows: which list it shows (parts or
//! footprints), the small drawing at the start of each row, and the pencil at
//! the end that opens the item in a sheet of its own for editing.

use super::library_search::lit_name;
use super::*;
use crate::board_theme::BoardTheme;
use crate::render::{paint_footprint_preview, paint_icon, paint_part_thumbnail};

/// Which list the library sidebar shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LibraryTab {
    #[default]
    Parts,
    Footprints,
}

impl From<LibraryTab> for ecad_core::LibraryList {
    fn from(tab: LibraryTab) -> Self {
        match tab {
            LibraryTab::Parts => Self::Parts,
            LibraryTab::Footprints => Self::Footprints,
        }
    }
}

impl From<ecad_core::LibraryList> for LibraryTab {
    fn from(list: ecad_core::LibraryList) -> Self {
        match list {
            ecad_core::LibraryList::Parts => Self::Parts,
            ecad_core::LibraryList::Footprints => Self::Footprints,
        }
    }
}

/// The drawings behind the rows' thumbnails, read when a row is first shown
/// and forgotten whenever the library is scanned again (after a save, say).
#[derive(Default)]
pub(crate) struct LibraryThumbs {
    parts: HashMap<PathBuf, Option<Arc<Part>>>,
    footprints: HashMap<String, Option<Arc<Footprint>>>,
}

impl LibraryThumbs {
    pub(crate) fn clear(&mut self) {
        self.parts.clear();
        self.footprints.clear();
    }

    /// Read the part in `path`, unless it has been read already.
    pub(crate) fn load_part(&mut self, path: &Path) {
        if !self.parts.contains_key(path) {
            let part = ecad_core::document::load_part(path).ok().map(Arc::new);
            self.parts.insert(path.to_path_buf(), part);
        }
    }

    /// Read the footprint called `name` from `file`, unless it has been read
    /// already.
    pub(crate) fn load_footprint(&mut self, name: &str, file: Option<&Path>) {
        if !self.footprints.contains_key(name) {
            let footprint = file
                .and_then(|file| ecad_core::document::load_footprint(file).ok())
                .map(Arc::new);
            self.footprints.insert(name.to_string(), footprint);
        }
    }

    pub(crate) fn part(&self, path: &Path) -> Option<Arc<Part>> {
        self.parts.get(path).cloned().flatten()
    }

    pub(crate) fn footprint(&self, name: &str) -> Option<Arc<Footprint>> {
        self.footprints.get(name).cloned().flatten()
    }

    /// Whether the footprint called `name` has been looked for, found or not.
    pub(crate) fn has_footprint(&self, name: &str) -> bool {
        self.footprints.contains_key(name)
    }
}

/// The thumbnail's size, in window pixels.
const THUMB_W: f32 = 30.0;
const THUMB_H: f32 = 20.0;
/// Text and hover colours of the rows.
const QUIET: u32 = palette::TEXT_QUIET;
const ROW_HOVER: u32 = palette::HOVER_BG_PALE;
const PENCIL_HOVER: u32 = palette::THUMB_HOVER;

/// The frame every thumbnail sits in.
fn thumb_frame() -> Div {
    div()
        .flex_none()
        .w(px(THUMB_W))
        .h(px(THUMB_H))
        .rounded(px(2.0))
        .border_1()
        .border_color(rgb(palette::BORDER_SOFT))
        .overflow_hidden()
}

/// A part's symbol, small, on white. An empty frame if it couldn't be read.
pub(crate) fn part_thumb(part: Option<Arc<Part>>) -> Div {
    let frame = thumb_frame().bg(rgb(palette::WHITE));
    match part {
        Some(part) => frame.child(
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, cx| paint_part_thumbnail(&part, bounds, window, cx),
            )
            .size_full(),
        ),
        None => frame,
    }
}

/// A footprint's pads and silkscreen, small, on solder mask as on the board.
/// An empty frame if it couldn't be read.
pub(crate) fn footprint_thumb(footprint: Option<Arc<Footprint>>, theme: BoardTheme) -> Div {
    footprint_drawn(thumb_frame().bg(rgb(palette::THUMB_BG)), footprint, theme)
}

/// A footprint drawn `w` by `h` pixels on solder mask, rounded: the Footprint
/// row's picture. Bare solder mask if it couldn't be read.
pub(crate) fn footprint_card(
    footprint: Option<Arc<Footprint>>,
    theme: BoardTheme,
    w: f32,
    h: f32,
) -> Div {
    let frame = div()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(px(5.0))
        .overflow_hidden()
        .bg(theme.colours().board);
    footprint_drawn(frame, footprint, theme)
}

/// `frame` with `footprint` drawn to fill it.
fn footprint_drawn(frame: Div, footprint: Option<Arc<Footprint>>, theme: BoardTheme) -> Div {
    match footprint {
        Some(footprint) => frame.child(
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, _cx| {
                    paint_footprint_preview(&footprint, theme, bounds, window)
                },
            )
            .size_full(),
        ),
        None => frame,
    }
}

/// The height of a row of the sidebar (fixed, so a row can be scrolled to
/// before the list is laid out).
pub(crate) const LIBRARY_ROW_H: f32 = 24.0;

/// One row of the sidebar, indented for its folder `depth`: put a thumbnail,
/// a name and a pencil in it.
pub(crate) fn library_row(id: impl Into<ElementId>, depth: usize) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(LIBRARY_ROW_H))
        .text_sm()
        .pl(px(16.0 + depth as f32 * 12.0))
        .pr(px(2.0))
        .rounded(px(3.0))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(ROW_HOVER)))
}

/// An item's name, cut short with an ellipsis when the sidebar is too narrow,
/// and the words of `search` lit in it.
pub(crate) fn row_name(name: String, search: Option<&str>) -> Div {
    let shown = match search {
        Some(search) => lit_name(name, search),
        None => name.into_any_element(),
    };
    div().flex_1().min_w(px(0.0)).truncate().child(shown)
}

/// A part's `name`, then quietly what it is (`about`), cut short to what room
/// is left, and the words of `search` lit in both.
pub(crate) fn named_row(name: String, about: String, search: Option<&str>) -> Div {
    let shown = |text: String| match search {
        Some(search) => lit_name(text, search),
        None => text.into_any_element(),
    };
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().min_w(px(0.0)).truncate().child(shown(name)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .text_color(rgb(QUIET))
                .child(shown(about)),
        )
}

/// The pencil at the end of a row, `tip` naming what it does: pressing it
/// calls `on`, and nothing else (it doesn't start a drag of the row it sits
/// in).
pub(crate) fn edit_pencil(
    id: impl Into<ElementId>,
    tip: &'static str,
    cx: &Context<SheetView>,
    on: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w(px(20.0))
        .h(px(20.0))
        .p(px(3.0))
        .rounded(px(4.0))
        .hover(|style| style.bg(rgb(PENCIL_HOVER)))
        .tooltip(move |_window, cx| cx.new(|_cx| IconTooltip { text: tip }).into())
        .child(
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, cx| {
                    paint_icon(Icon::Pencil, bounds, rgb(QUIET), window, cx)
                },
            )
            .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                on(this, cx)
            }),
        )
}

impl SheetView {
    /// One footprint of the library: its drawing, its name and a pencil.
    pub(crate) fn library_footprint_row(
        &self,
        index: usize,
        depth: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        // While a part's footprint is being chosen, rows pick instead.
        if let Some(row) = self.footprint_choice_row(index, depth, cx) {
            return row;
        }
        let Some(name) = self.library.footprints.get(index).map(|f| &f.name) else {
            return div().into_any_element();
        };
        let edit = self.library_edit.is_none().then(|| {
            let name = name.clone();
            edit_pencil(
                ("library-footprint-edit", index),
                "Edit",
                cx,
                move |this, cx| this.edit_footprint(&name, cx),
            )
        });
        // The library's differs from the drawing's own copy: Update takes
        // the library's, Keep leaves the drawing's.
        let behind = (self.library_edit.is_none() && self.footprint_behind(name)).then(|| {
            let (update, keep) = (name.clone(), name.clone());
            [
                super::library_behind::row_action(
                    ("library-footprint-update", index),
                    "Update",
                    "The library's footprint differs from this drawing's copy: use the library's",
                    cx,
                    move |this, cx| this.update_footprint_from_library(&update, cx),
                ),
                super::library_behind::row_action(
                    ("library-footprint-keep", index),
                    "Keep",
                    "Keep this drawing's copy as it is",
                    cx,
                    move |this, cx| this.keep_footprint(&keep, cx),
                ),
            ]
        });
        library_row(("library-footprint", index), depth)
            .child(footprint_thumb(
                self.library.thumbs.footprint(name),
                self.looks.copper().theme,
            ))
            .child(row_name(name.clone(), self.library_query()))
            .children(behind.into_iter().flatten())
            .children(edit)
            .into_any_element()
    }
}
