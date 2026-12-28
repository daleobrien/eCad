//! Where the library has moved on from the drawing (`docs/library.md`,
//! Footprints): the Library activity marks a footprint whose
//! library file differs from the drawing's own copy, with **Update** and
//! **Keep**, and a library part some of whose copies it would redraw, with
//! **Update copies**; each list names what the drawing keeps that the
//! library doesn't have (footprints, or the parts copies are linked to).

use super::*;

impl SheetView {
    /// Whether library footprint `name` differs from the drawing's own copy
    /// of it, and hasn't been kept as it is.
    pub(crate) fn footprint_behind(&self, name: &str) -> bool {
        !self.library.footprints_kept.contains(name)
            && self
                .library
                .thumbs
                .footprint(name)
                .is_some_and(|library| ecad_core::footprints::behind(&self.drawing, name, &library))
    }

    /// How many of the drawing's copies of library part `entry` its library
    /// file would redraw.
    pub(crate) fn copies_behind(&self, entry: &LibraryEntry) -> usize {
        self.library
            .thumbs
            .part(&entry.path)
            .map_or(0, |definition| {
                ecad_core::part_library::copies_behind(&self.drawing, &entry.rel, &definition)
            })
    }

    /// Replace the drawing's copy of footprint `name` with the library's,
    /// as one undo step.
    pub(crate) fn update_footprint_from_library(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(library) = self.library.thumbs.footprint(name) else {
            return;
        };
        self.push_undo();
        ecad_core::footprints::replace(Arc::make_mut(&mut self.drawing), &library);
        self.footprint_cache.clear();
        self.forget_derived();
        cx.notify();
    }

    /// Leave the drawing's copy of footprint `name` as it is: its mark goes
    /// until the library is read again.
    pub(crate) fn keep_footprint(&mut self, name: &str, cx: &mut Context<Self>) {
        self.library.footprints_kept.insert(name.to_string());
        cx.notify();
    }

    /// Redraw the drawing's copies of library part `entry` from its library
    /// file, as one undo step (as editing the part does).
    pub(crate) fn update_copies_from_library(
        &mut self,
        entry: &LibraryEntry,
        cx: &mut Context<Self>,
    ) {
        let Some(definition) = self.library.thumbs.part(&entry.path) else {
            return;
        };
        self.push_undo();
        ecad_core::part_library::refresh_copies(
            Arc::make_mut(&mut self.drawing),
            &entry.rel,
            &definition,
            Uuid::nil(),
        );
        cx.notify();
    }

    /// The note at the head of the list `tab` shows naming what the drawing
    /// keeps that the library doesn't have: footprints, or the library
    /// parts its copies are linked to.
    pub(crate) fn only_in_drawing_note(&self, tab: LibraryTab) -> Option<Div> {
        let (names, what) = match tab {
            LibraryTab::Footprints => {
                let listed = self.library.footprints.iter();
                let library: Vec<String> = listed.map(|f| f.name.clone()).collect();
                (
                    ecad_core::footprints::only_in_drawing(&self.drawing, &library),
                    "Kept in this drawing, not in the library",
                )
            }
            LibraryTab::Parts => {
                let library: Vec<&str> = self
                    .library
                    .entries
                    .iter()
                    .flatten()
                    .map(|entry| entry.rel.as_str())
                    .collect();
                (
                    ecad_core::part_library::links_missing(&self.drawing, &library),
                    "Copies drawn as they are, their library part gone",
                )
            }
        };
        (!names.is_empty()).then(|| {
            div()
                .p(px(6.0))
                .mb(px(4.0))
                .rounded(px(4.0))
                .bg(rgb(palette::WARNING_BG))
                .border_1()
                .border_color(rgb(palette::WARNING_BORDER))
                .text_xs()
                .text_color(rgb(palette::INK_SOFT))
                .child(format!("{what}: {}", names.join(", ")))
        })
    }
}

/// A small button on a library row for what's behind the library: pressing
/// it calls `on`, and nothing else (it doesn't start a drag of the row).
pub(crate) fn row_action(
    id: impl Into<ElementId>,
    label: &'static str,
    tip: &'static str,
    cx: &Context<SheetView>,
    on: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(px(4.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(rgb(palette::WARNING_BORDER))
        .bg(rgb(palette::WARNING_BG))
        .text_xs()
        .text_color(rgb(palette::INK_SOFT))
        .hover(|style| style.bg(rgb(palette::HOVER_BG_STRONG)))
        .tooltip(move |_window, cx| cx.new(|_cx| IconTooltip { text: tip }).into())
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                on(this, cx)
            }),
        )
}
