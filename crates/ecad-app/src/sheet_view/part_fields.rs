//! The Parameters card's Supply and Fields sections, and a power pin's
//! current in the Pins list.
//!
//! - **Supply:** what the part draws from its supply, and what it can
//!   supply as a source (a regulator's output, a connector), kept in its
//!   Current and Output current fields, which a rail adds up (see
//!   [`ecad_core::rails`]).
//! - **Fields:** the part's own fields (Tolerance, Voltage rating…) and any
//!   it came with from KiCad, each a name and a value typed in place; **+**
//!   adds one, the bin removes one.
//! - **A pin's current:** what the part draws through that power pin, for a
//!   part on more than one rail; once any pin says, its pins are counted one
//!   by one instead of the part-wide figure.
//!
//! The units of a multi-unit part share their fields; the changes are in
//! `part_fields_edit`.

use super::cards::icon_button;
use super::help::help_tip;
use super::*;
use ecad_core::rails::{DRAW_FIELD, SUPPLY_FIELD};
use ecad_core::rules::amps_text;
use ecad_core::PinType;

/// The labels' column, as the card's other rows.
const LABEL_WIDTH: f32 = 80.0;

impl SheetView {
    /// The Supply section: what part `id` draws and can supply.
    pub(super) fn supply_section(&self, id: Uuid, info: &PartInfo, cx: &mut Context<Self>) -> Div {
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(heading("Supply"));
        for (label, gives, field) in [
            ("Draws", false, DRAW_FIELD),
            ("Can supply", true, SUPPLY_FIELD),
        ] {
            let target = EditTarget::Supply { part: id, gives };
            let shown = info.field(field).unwrap_or("—").to_string();
            let value = self.edit_box(
                if gives {
                    "supply-gives"
                } else {
                    "supply-draws"
                },
                target,
                shown,
                cx,
                move |this, cx| this.start_part_extra_edit(target, cx),
            );
            section = section.child(row(label, value));
        }
        section
    }

    /// The Fields section: part `id`'s own fields besides its supply ones,
    /// with **+** to add one.
    pub(super) fn fields_section(&self, id: Uuid, info: &PartInfo, cx: &mut Context<Self>) -> Div {
        let add = icon_button(
            "part-field-add",
            Icon::Plus,
            false,
            "Add a field",
            cx,
            move |this, cx| this.add_part_field(id, cx),
        );
        let mut section = div().flex().flex_col().gap(px(3.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(heading("Fields"))
                .child(add),
        );
        for (index, field) in info.fields.iter().enumerate() {
            if is_supply_field(&field.name) {
                continue;
            }
            let name_target = EditTarget::PartField {
                part: id,
                index,
                value: false,
            };
            let value_target = EditTarget::PartField {
                part: id,
                index,
                value: true,
            };
            let name = self
                .edit_box(
                    "name",
                    name_target,
                    field.name.clone(),
                    cx,
                    move |this, cx| this.start_part_extra_edit(name_target, cx),
                )
                .w(px(LABEL_WIDTH));
            let value = self.edit_box(
                "value",
                value_target,
                if field.value.is_empty() {
                    "—".to_string()
                } else {
                    field.value.clone()
                },
                cx,
                move |this, cx| this.start_part_extra_edit(value_target, cx),
            );
            let remove = icon_button(
                "remove",
                Icon::Trash,
                false,
                "Remove this field",
                cx,
                move |this, _cx| this.remove_part_field(id, index),
            );
            section = section.child(
                div()
                    .id(("part-field", index))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(name)
                    .child(div().flex_1().min_w(px(0.0)).flex().child(value))
                    .child(remove),
            );
        }
        section
    }

    /// What power pin `item` of part `part` draws, typed in its Pins row;
    /// `None` for other pins.
    pub(super) fn pin_current_box(
        &self,
        part: Uuid,
        item: usize,
        pin: &Primitive,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if pin.pin_type != Some(PinType::Power) {
            return None;
        }
        let target = EditTarget::PinCurrent { part, item };
        let shown = pin.current.map_or("—".to_string(), amps_text);
        Some(
            self.edit_box("pin-current", target, shown, cx, move |this, cx| {
                this.start_part_extra_edit(target, cx)
            })
            .tooltip(help_tip(
                "Current",
                "What the part draws through this pin, for a part on more than one rail. \
                 Once any pin says, the part's pins are counted one by one.",
            )),
        )
    }
}

/// Whether a field is one of the Supply section's.
pub(super) fn is_supply_field(name: &str) -> bool {
    [DRAW_FIELD, SUPPLY_FIELD]
        .iter()
        .any(|field| field.eq_ignore_ascii_case(name.trim()))
}

fn heading(text: &'static str) -> Div {
    div()
        .mt(px(4.0))
        .text_xs()
        .text_color(rgb(palette::TEXT_QUIET))
        .child(text)
}

fn row(label: &'static str, value: Stateful<Div>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .text_sm()
                .text_color(rgb(palette::TEXT_QUIET))
                .child(label),
        )
        .child(div().flex_1().min_w(px(0.0)).flex().child(value))
}
