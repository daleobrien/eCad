//! Making a group of drawing into a part (the button at the foot of a group's
//! details), and saving the selection to the library as a new part (the
//! toolbar's Save Part…).

use super::segmented::action_button;
use super::*;
use ecad_core::part_library::{file_name, library_definition, make_part};

impl SheetView {
    /// A group's details: how many items it has, and a button to make it a
    /// part.
    pub(crate) fn group_details(&self, id: Uuid, part: &Part, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_sm()
                    .child(format!("Group of {} items", part.items.len())),
            )
            .child(div().text_sm().text_color(rgb(palette::TEXT_MUTED)).child(
                "Make it a part to give it a reference, value and footprint, \
                 and to save it to the library.",
            ))
            .child(div().flex().child(action_button(
                cx,
                "make-part",
                "Make Part",
                true,
                move |this, cx| this.make_part_of(id, cx),
            )))
    }

    /// Give group `id` a part's details, numbered with the next free "U".
    pub(crate) fn make_part_of(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut used = self.drawing.used_indices();
        self.edit(|this| {
            this.page_mut()
                .and_then(|page| page.parts.iter_mut().find(|p| p.id == id))
                .is_some_and(|part| {
                    if !make_part(part) {
                        return false;
                    }
                    number_parts(std::slice::from_mut(part), &mut used);
                    part.sync_labels();
                    true
                })
        });
        cx.notify();
    }

    /// Save the selection as a library part in one go: group it if it's more
    /// than one part, give it a part's details if it has none, then ask
    /// where to save it.
    pub(crate) fn save_selection_as_part(&mut self, cx: &mut Context<Self>) {
        if self.selection.len() > 1 {
            self.group_selection();
        }
        let mut ids = self.selection.iter();
        let (Some(&id), None) = (ids.next(), ids.next()) else {
            return;
        };
        let has_details = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == id))
            .is_some_and(|part| part.info.is_some());
        if !has_details {
            self.make_part_of(id, cx);
        }
        self.save_part_to_library(id, cx);
    }

    /// Ask where to save part `id` (the library folder to start with) and
    /// save its definition there. Saved inside the library, the part on the
    /// sheet becomes a copy of the saved part, and the library list shows it.
    pub(crate) fn save_part_to_library(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(part) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == id))
            .cloned()
        else {
            return;
        };
        let (definition, origin) = library_definition(&part, GRID_PITCH);
        let root = crate::library_location::library_root();
        let directory = root
            .clone()
            .unwrap_or_else(|| crate::file_dialogs::folder_of(None));
        let suggested = format!("{}.ecadpart", file_name(&part));
        let receiver = crate::file_dialogs::save_as(&directory, &suggested, cx);
        cx.spawn(async move |this, cx| {
            let Some(path) = receiver.await else {
                return;
            };
            let path = if path.extension().is_some() {
                path
            } else {
                path.with_extension("ecadpart")
            };
            if let Err(error) = ecad_core::document::save_part(&definition, &path) {
                this.update(cx, |view, cx| {
                    view.problem(format!("Could not save {}: {error:#}", path.display()));
                    cx.notify();
                })
                .ok();
                return;
            }
            let rel = root
                .as_ref()
                .and_then(|root| path.strip_prefix(root).ok())
                .map(|rel| rel.to_string_lossy().replace('\\', "/"));
            cx.update(|app| {
                this.update(app, |view, cx| {
                    if let Some(rel) = rel {
                        view.link_part(id, rel, origin);
                    }
                    view.library.entries = None;
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Make part `id` a copy of library part `rel`, whose origin is at
    /// `origin` on the sheet.
    fn link_part(&mut self, id: Uuid, rel: String, origin: Pt) {
        self.push_undo();
        if let Some(part) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == id))
        {
            part.link = Some(LibraryLink::new(rel, origin));
        }
    }
}
