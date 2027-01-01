//! Pin tables in the app. **Tools ▸ New Part from Pin Table** reads a table
//! copied from a datasheet or a spreadsheet (number, name and type) and shows
//! the pins it found in the Details panel, with any lines it couldn't read;
//! **Place** puts the new part, a box with its pins down both sides, in the
//! middle of the view. A part's Pins list can copy its pins out as a table,
//! and paste one back over them, renaming and retyping pins by number (all
//! its units' pins, for a multi-unit part).

use super::cards::card;
use super::segmented::action_button;
use super::*;
use ecad_core::pin_table::{parse, symbol, table, update_pins, PinTable};
use ecad_core::units::{group_id, group_of, members};

/// How many unread lines the card lists before just counting the rest.
const SKIPPED_SHOWN: usize = 3;

impl SheetView {
    /// Open the card for a new part from the pin table on the clipboard.
    pub(crate) fn start_pin_table(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.previews.clear_for_pin_table();
        with_clipboard_table(cx, |this, found, cx| {
            this.previews.open_pin_table(found);
            this.panels.show_properties();
            cx.notify();
        });
    }

    /// Put the new part in the middle of the view, numbered and selected.
    fn place_pin_table(&mut self, cx: &mut Context<Self>) {
        let Some(found) = self.previews.close_pin_table() else {
            return;
        };
        if found.rows.is_empty() {
            return;
        }
        let mut part = symbol(&found.rows, "");
        let (x, y) = self.sheet_area_centre();
        let centre = self
            .view()
            .model_at(point(px(x), px(y)))
            .snapped(GRID_PITCH);
        part.move_by(centre);
        let mut used = self.drawing.used_indices();
        let mut one = vec![part];
        number_parts(&mut one, &mut used);
        let Some(mut part) = one.pop() else {
            return;
        };
        part.sync_labels();
        let id = part.id;
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.push(part);
        }
        self.schematic.select_only(id);
        cx.notify();
    }

    /// Copy part `id`'s pins to the clipboard as a table: every unit's, for
    /// a multi-unit part.
    pub(crate) fn copy_pin_table(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(group) = group_of(&self.drawing, id) else {
            return;
        };
        let text = table(&members(&self.drawing, group));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    /// Rename and retype part `id`'s pins from the table on the clipboard:
    /// on every unit, for a multi-unit part.
    pub(crate) fn paste_pin_table(&mut self, id: Uuid, cx: &mut Context<Self>) {
        with_clipboard_table(cx, move |this, found, cx| this.paste_pins(id, found, cx));
    }

    fn paste_pins(&mut self, id: Uuid, found: PinTable, cx: &mut Context<Self>) {
        let Some(group) = group_of(&self.drawing, id) else {
            return;
        };
        if found.rows.is_empty() {
            return;
        }
        self.edit(|this| {
            let mut changed = 0;
            let drawing = Arc::make_mut(&mut this.drawing);
            for part in drawing
                .pages
                .iter_mut()
                .flat_map(|page| page.parts.iter_mut())
            {
                if group_id(part) == group {
                    changed += update_pins(part, &found.rows);
                }
            }
            changed > 0
        });
        cx.notify();
    }

    /// The card for a new part from a pin table, while it's open.
    pub(crate) fn pin_table_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let found = self.previews.pin_table()?;
        let summary = match found.rows.len() {
            0 => "No pins found. Copy a table of pin numbers, names and types \
                  from a datasheet or spreadsheet, then Paste."
                .to_string(),
            1 => "1 pin:".to_string(),
            n => format!("{n} pins:"),
        };
        let mut list = div().flex().flex_col().gap(px(1.0));
        for row in &found.rows {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(4.0))
                    .text_sm()
                    .child(div().w(px(28.0)).flex_none().child(row.number.to_string()))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .child(row.name.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(rgb(if row.pin_type.is_some() {
                                palette::TEXT_QUIET
                            } else {
                                palette::TEXT_SUBTLE
                            }))
                            .child(row.pin_type_or_guess().short()),
                    ),
            );
        }
        let skipped = (!found.skipped.is_empty()).then(|| {
            let mut lines = div()
                .flex()
                .flex_col()
                .text_xs()
                .text_color(rgb(palette::WARNING))
                .child(format!("{} line(s) not read as pins:", found.skipped.len()));
            for (line, text) in found.skipped.iter().take(SKIPPED_SHOWN) {
                lines = lines.child(div().truncate().child(format!("{line}: {text}")));
            }
            if found.skipped.len() > SKIPPED_SHOWN {
                lines = lines.child(format!("and {} more", found.skipped.len() - SKIPPED_SHOWN));
            }
            lines
        });
        let buttons = div()
            .flex()
            .gap(px(6.0))
            .mt(px(4.0))
            .child(action_button(
                cx,
                "pin-table-place",
                "Place",
                true,
                |this, cx| this.place_pin_table(cx),
            ))
            .child(action_button(
                cx,
                "pin-table-paste",
                "Paste",
                false,
                |_this, cx| {
                    with_clipboard_table(cx, |this, found, cx| {
                        this.previews.open_pin_table(found);
                        cx.notify();
                    });
                },
            ))
            .child(action_button(
                cx,
                "pin-table-cancel",
                "Cancel",
                false,
                |this, cx| {
                    this.previews.close_pin_table();
                    cx.notify();
                },
            ));
        Some(
            card()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child("New Part from Pin Table"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(summary),
                )
                .child(list)
                .children(skipped)
                .child(buttons),
        )
    }
}

/// Give `f` the pin table on the clipboard (empty if there's no text there).
/// A browser answers a little later, and may ask the user first.
fn with_clipboard_table(
    cx: &mut Context<SheetView>,
    f: impl FnOnce(&mut SheetView, PinTable, &mut Context<SheetView>) + 'static,
) {
    let text = cx.read_from_clipboard_async();
    cx.spawn(async move |this, cx| {
        let item = text.await.ok().flatten();
        let found = item.and_then(|item| item.text());
        // Nor is it a table if it's parts copied from a sheet.
        let found = found.filter(|text| !ecad_core::clip::is_clip(text));
        let found = found.map(|text| parse(&text)).unwrap_or_default();
        this.update(cx, |view, cx| f(view, found, cx)).ok();
    })
    .detach();
}
