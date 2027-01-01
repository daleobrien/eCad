//! A pin's electrical type (passive, input, output, I/O, power, ground, open
//! collector, not connected), chosen in a lone pin's details or in a part's
//! list of pins (its Pins card, whose swap boxes are in `swap_column`) from a
//! drop-down that shows each type's icon and name. The
//! design check uses it to find outputs driving each other, power pins with no
//! supply, ground pins on a power net and so on.

use super::cards::{card, eye, eye_chip, fold_heading, summary};
use super::help::help_tip;
use super::segmented::action_button;
use super::*;
use ecad_core::PinType;

const EDGE: u32 = palette::BORDER;
const INK: u32 = palette::INK;
const QUIET: u32 = palette::TEXT_MUTED;
const HOVER_BG: u32 = palette::HOVER_BG;
const PICKED_BG: u32 = palette::ACTIVE_BG;

/// The widths of a row's number and its type's drop-down.
const NUMBER_W: f32 = 22.0;
const TYPE_W: f32 = 36.0;

/// What a pin of type `ty` is, and what the design check makes of it.
pub(crate) fn pin_type_help(ty: PinType) -> &'static str {
    match ty {
        PinType::Passive => {
            "No direction, like a resistor's or capacitor's leg. The check takes it as it comes."
        }
        PinType::Input => "Takes a signal in, from an output on its net.",
        PinType::Output => "Drives its net. Two outputs on one net is an error.",
        PinType::Bidirectional => "Both in and out, like a GPIO or a data bus pin.",
        PinType::Power => "Takes power in (VCC, 3V3). Its net needs a power symbol.",
        PinType::Ground => {
            "The supply's 0 V side (GND, VSS). Its net needs a ground symbol, and no power one."
        }
        PinType::OpenCollector => {
            "Pulls its net low, and needs a pull-up to go high. Several can share a net."
        }
        PinType::NoConnect => "Meant to be left open: the check doesn't report it.",
    }
}

/// `ty`'s icon, `size` pixels square.
fn pin_type_icon(ty: PinType, size: f32) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| {
            crate::render::paint_icon(Icon::PinType(ty), bounds, rgb(INK), window, cx)
        },
    )
    .flex_none()
    .w(px(size))
    .h(px(size))
}

/// The white box a pin's drop-down lists its choices in; a click outside it
/// does `close`.
pub(super) fn drop_list(cx: &Context<SheetView>, close: impl Fn(&mut SheetView) + 'static) -> Div {
    div()
        .w(px(160.0))
        .py(px(4.0))
        .flex()
        .flex_col()
        .bg(rgb(palette::WHITE))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded(px(6.0))
        .text_color(rgb(INK))
        .occlude()
        .on_mouse_down_out(cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
            close(this);
            cx.notify();
        }))
}

/// The pin whose type drop-down is open, if one is: its part and item.
#[derive(Default)]
pub(crate) struct PinMenu(Option<(Uuid, usize)>);

impl SheetView {
    /// The drop-down for the type of `pin`, item `item` of part `part`: a
    /// button showing the type's icon (and its name, when `named`), which
    /// opens a list of every type with its icon and name. A pin with no type
    /// set counts as passive.
    pub(crate) fn pin_type_menu(
        &self,
        part: Uuid,
        item: usize,
        pin: &Primitive,
        named: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let current = pin.pin_type.unwrap_or(PinType::Passive);
        let open = self.pin_menu.0 == Some((part, item));
        let mut button = div()
            .id(("pin-type", item))
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(4.0))
            .py(px(1.0))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(palette::WHITE))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(pin_type_icon(current, 16.0));
        if named {
            button = button.child(div().text_sm().child(current.title()));
        }
        let button = button.tooltip(help_tip(current.title(), pin_type_help(current)));
        let button = button
            .child(div().text_xs().text_color(rgb(QUIET)).child("▾"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.pin_menu.0 = if open { None } else { Some((part, item)) };
                    cx.notify();
                }),
            );
        let menu = open.then(|| {
            let mut list = drop_list(cx, |this| this.pin_menu.0 = None);
            for ty in PinType::ALL {
                let mut row = div()
                    .id(("pin-type-choice", ty as usize))
                    .tooltip(help_tip(ty.title(), pin_type_help(ty)))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(3.0))
                    .text_sm()
                    .hover(|style| style.bg(rgb(HOVER_BG)))
                    .child(pin_type_icon(ty, 16.0))
                    .child(ty.title())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.pin_menu.0 = None;
                            this.set_pin_type(part, item, ty, cx);
                            cx.notify();
                        }),
                    );
                if ty == current {
                    row = row.bg(rgb(PICKED_BG));
                }
                list = list.child(row);
            }
            // Drawn over everything, hanging from the button's bottom edge
            // (on the side it sits, at the left or right of its panel) and
            // kept inside the window.
            let corner = if named {
                gpui::Anchor::TopLeft
            } else {
                gpui::Anchor::TopRight
            };
            deferred(anchored().anchor(corner).snap_to_window().child(list)).with_priority(1)
        });
        let column = div().flex().flex_col();
        let column = if named {
            column.items_start()
        } else {
            column.items_end()
        };
        column.child(button).children(menu)
    }

    /// Part `id`'s pins, as a card whose heading folds them away (as they
    /// start; the count shows meanwhile), with eyes showing or hiding the
    /// pin numbers and names on the sheet; each pin with its number, name and
    /// type, and the set it swaps in ([`Self::swap_column`]), both chosen in
    /// place. `None` for a part without pins.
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
        let numbers = eye(
            "pin-numbers-eye",
            part.shows_pin_numbers(),
            "Pin numbers",
            cx,
            move |this, cx| this.toggle_pin_numbers(id, cx),
        );
        let names = eye(
            "pin-names-eye",
            part.shows_pin_names(),
            "Pin names",
            cx,
            move |this, cx| this.toggle_pin_names(id, cx),
        );
        let eyes = div()
            .flex()
            .gap(px(8.0))
            .child(eye_chip("Numbers", numbers))
            .child(eye_chip("Names", names))
            .into_any_element();
        let swaps = self.swap_column(part);
        let swapping = swaps.as_ref().map_or(0, |s| s.count(&pins));
        let count = match swapping {
            0 => pins.len().to_string(),
            n => format!("{}, {n} can swap", pins.len()),
        };
        let mut table = card().child(fold_heading(
            "pins-heading",
            self.open.pins,
            "Pins",
            Some(summary(count)),
            Some(eyes),
            cx,
            |this| this.open.pins = !this.open.pins,
        ));
        if !self.open.pins {
            return Some(table);
        }
        table = table.children(self.pair_check(part, cx)).child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_xs()
                .text_color(rgb(QUIET))
                .child(div().flex_none().w(px(NUMBER_W)))
                .child(div().flex_1().child("Name"))
                .child(div().flex_none().w(px(TYPE_W)).child("Type"))
                .children(swaps.is_some().then(super::swap_column::heading)),
        );
        for &(index, pin) in &pins {
            // Each row has its own id, so its drop-down is its own.
            table = table.child(
                div()
                    .id(("pin-row", index))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_sm()
                    .child(
                        div()
                            .flex_none()
                            .w(px(NUMBER_W))
                            .child(pin.number.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .child(pin.text.clone()),
                    )
                    .children(self.pin_current_box(id, index, pin, cx))
                    .child(
                        div()
                            .flex_none()
                            .w(px(TYPE_W))
                            .child(self.pin_type_menu(id, index, pin, false, cx)),
                    )
                    .children(
                        swaps
                            .as_ref()
                            .map(|swaps| self.swap_box(swaps, id, index, pin, cx)),
                    ),
            );
        }
        table = table.children(self.swap_facts(part));
        // The pins as a table, out to a spreadsheet and back.
        let buttons = div()
            .flex()
            .gap(px(6.0))
            .mt(px(4.0))
            .child(action_button(
                cx,
                "pins-copy-table",
                "Copy Table",
                false,
                move |this, cx| this.copy_pin_table(id, cx),
            ))
            .child(action_button(
                cx,
                "pins-paste-table",
                "Paste Table",
                false,
                move |this, cx| this.paste_pin_table(id, cx),
            ));
        Some(table.child(buttons))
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
