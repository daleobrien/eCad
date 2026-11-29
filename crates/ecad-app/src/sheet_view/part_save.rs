//! Making a group of drawing into a part, and saving a part to the library:
//! the buttons at the foot of a group's or a part's details.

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
            .child(div().text_sm().text_color(rgb(0x707070)).child(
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

    /// The buttons at the foot of a part's details: Save to Library…, and for
    /// a copy of a library part, Update Library Part, which asks first.
    pub(crate) fn library_buttons(&self, id: Uuid, part: &Part, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().gap(px(6.0)).child(action_button(
            cx,
            "save-part",
            "Save to Library…",
            false,
            move |this, cx| this.save_part_to_library(id, cx),
        ));
        let mut column = div().flex().flex_col().gap(px(6.0)).mt(px(8.0));
        let Some(link) = part.link.as_ref() else {
            return column.child(row);
        };
        row = row.child(action_button(
            cx,
            "update-library",
            "Update Library Part",
            false,
            move |this, _cx| this.confirm_update = Some(id),
        ));
        let rel = link.path.clone();
        row = row.child(action_button(
            cx,
            "edit-library-part",
            "Edit…",
            false,
            move |this, cx| this.edit_library_part(&rel, cx),
        ));
        column = column.child(row);
        if self.confirm_update == Some(id) {
            column = column
                .child(div().text_sm().child(format!(
                    "Replace {} in the library with this part? \
                     Its other copies on the schematic are redrawn too.",
                    link.path
                )))
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(action_button(
                            cx,
                            "update-confirm",
                            "Replace",
                            true,
                            move |this, cx| this.update_library_part(id, cx),
                        ))
                        .child(action_button(
                            cx,
                            "update-cancel",
                            "Cancel",
                            false,
                            |this, _cx| this.confirm_update = None,
                        )),
                );
        }
        column
    }

    /// Save part `id` over the library part it is a copy of, so the library
    /// has its changes, and redraw the other copies of it; the part stays a
    /// copy of it. One ⌘Z puts the schematic back (not the file).
    pub(crate) fn update_library_part(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.confirm_update = None;
        let Some(part) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == id))
            .cloned()
        else {
            return;
        };
        let Some(link) = part.link.clone() else {
            return;
        };
        let Some(root) = crate::library_location::library_root() else {
            eprintln!("no library folder found");
            return;
        };
        let path = root.join(&link.path);
        let (definition, origin) = library_definition(&part, GRID_PITCH);
        if let Err(error) = ecad_core::document::save_part(&definition, &path) {
            eprintln!("could not save {}: {error:#}", path.display());
            return;
        }
        self.link_part(id, link.path.clone(), origin);
        // Every other copy on the schematic is redrawn from the new part.
        ecad_core::part_library::refresh_copies(
            Arc::make_mut(&mut self.drawing),
            &link.path,
            &definition,
            id,
        );
        self.library = None;
        cx.notify();
    }

    /// Give group `id` a part's details, numbered with the next free "U".
    pub(crate) fn make_part_of(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut used = self.drawing.used_indices();
        self.push_undo();
        let made = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == id))
            .is_some_and(|part| {
                if !make_part(part) {
                    return false;
                }
                number_parts(std::slice::from_mut(part), &mut used);
                part.sync_labels();
                true
            });
        if !made {
            self.undo.pop();
        }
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
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}.ecadpart", file_name(&part));
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            let path = if path.extension().is_some() {
                path
            } else {
                path.with_extension("ecadpart")
            };
            if let Err(error) = ecad_core::document::save_part(&definition, &path) {
                eprintln!("could not save {}: {error:#}", path.display());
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
                    view.library = None;
                    cx.notify();
                })
                .ok();
            })
            .ok();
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
