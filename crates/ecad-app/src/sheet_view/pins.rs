//! A pin's electrical type (passive, input, output, I/O, power, open
//! collector, not connected), chosen in a lone pin's details or in a part's
//! list of pins. The design check uses it to find outputs driving each other,
//! power pins with no supply and so on.

use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::PinType;

impl SheetView {
    /// The chooser for the type of `pin`, item `item` of part `part`. A pin
    /// with no type set counts as passive.
    pub(crate) fn pin_type_chooser(
        &self,
        part: Uuid,
        item: usize,
        pin: &Primitive,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let choices = PinType::ALL
            .into_iter()
            .map(|ty| Choice::text(ty.short(), ty).tip(ty.title()))
            .collect();
        chooser(
            cx,
            "pin-type",
            choices,
            pin.pin_type.unwrap_or(PinType::Passive),
            move |this, ty, cx| this.set_pin_type(part, item, ty, cx),
        )
    }

    /// Part `id`'s pins, each with its number, name and type, the type
    /// chosen in place. `None` for a part without pins.
    pub(crate) fn pin_table(&self, id: Uuid, part: &Part, cx: &mut Context<Self>) -> Option<Div> {
        let pins: Vec<(usize, &Primitive)> = part
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == PrimitiveKind::Pin)
            .collect();
        if pins.is_empty() {
            return None;
        }
        let mut table = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .mt(px(4.0))
            .child(div().text_sm().font_weight(FontWeight::BOLD).child("Pins"));
        for (index, pin) in pins {
            // Each row has its own id, so its chooser's segments are its own.
            table = table.child(
                div()
                    .id(("pin-row", index))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_sm()
                    .child(div().w(px(28.0)).child(pin.number.to_string()))
                    .child(div().flex_1().child(pin.text.clone()))
                    .child(self.pin_type_chooser(id, index, pin, cx)),
            );
        }
        Some(table)
    }

    /// Make item `item` of part `part` (a pin) a pin of type `ty`.
    pub(crate) fn set_pin_type(
        &mut self,
        part: Uuid,
        item: usize,
        ty: PinType,
        cx: &mut Context<Self>,
    ) {
        let unchanged = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.get(item))
            .is_none_or(|pin| pin.pin_type == Some(ty));
        if unchanged {
            return;
        }
        self.push_undo();
        if let Some(pin) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
            .and_then(|p| p.items.get_mut(item))
        {
            pin.pin_type = Some(ty);
        }
        cx.notify();
    }
}
