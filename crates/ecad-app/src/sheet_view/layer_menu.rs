//! The toolbar's layer button: the board edge-on, the copper layer worked on
//! thick and named, turned over when it's looked at from below. A click goes
//! to the other side of a board of two layers, and opens the menu of layers
//! with more; holding it down or right-clicking opens the menu on any board.

use super::help::help_tip;
use super::text_menu::HOLD;
use super::toolbar::{menu_mark, popup_panel, ToolbarPopup};
use super::*;
use crate::settings::ui::TOOLBAR_BUTTON_H;
use crate::toolbar::ToolbarItem;
use ecad_core::BoardLayer;

/// The most layers the picture shows.
const MOST_BARS: usize = 6;
/// The picture's width, and the most it's tall.
const STACK: (f32, f32) = (28.0, 20.0);
/// How thick the layer worked on is, and the others.
const BAR: (f32, f32) = (5.0, 2.0);
/// How strongly the others are coloured.
const OTHERS_ALPHA: f32 = 0.45;
/// The tallest the menu gets; it scrolls beyond.
const MENU_H: f32 = 420.0;

/// The layers the picture shows, as `order` has them: all of them, or on a
/// board of many the two faces and those round the `active` one.
fn shown(order: &[CopperLayer], active: CopperLayer) -> Vec<CopperLayer> {
    if order.len() <= MOST_BARS {
        return order.to_vec();
    }
    let last = order.len() - 1;
    let inside = MOST_BARS - 2;
    let at = order.iter().position(|&l| l == active).unwrap_or(0);
    let start = at.saturating_sub(inside / 2).clamp(1, last - inside);
    let mut out = vec![order[0]];
    out.extend_from_slice(&order[start..start + inside]);
    out.push(order[last]);
    out
}

impl SheetView {
    /// The board's copper layers, the one looked at first.
    fn layers_from_here(&self) -> Vec<CopperLayer> {
        let mut layers = self
            .board_ref()
            .map(|board| board.layers())
            .unwrap_or_else(|| vec![CopperLayer::Top, CopperLayer::Bottom]);
        if self.pcb.seen_from_below() {
            layers.reverse();
        }
        layers
    }

    /// The button clicked: to the other of two layers, or else its menu
    /// opened, or closed again.
    pub(crate) fn click_layer_button(&mut self, cx: &mut Context<Self>) {
        self.menus.let_go_layer();
        let layers = self.layers_from_here();
        if self.menus.shows(ToolbarPopup::Layer) {
            self.menus.close_popup();
        } else if layers.len() == 2 {
            let other = layers.into_iter().find(|&l| l != self.routing.layer());
            if let Some(layer) = other {
                self.pick_layer(BoardLayer::Copper(layer), cx);
            }
        } else {
            self.open_layer_menu(cx);
        }
        cx.notify();
    }

    /// The button went down: open the menu if it's still down in a moment.
    pub(crate) fn press_layer_button(&mut self, cx: &mut Context<Self>) {
        let opens = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            this.update(cx, |this, cx| this.open_layer_menu(cx)).ok();
        });
        self.menus.hold_layer(opens);
    }

    /// The button was let go over itself: a click, unless it was held till
    /// its menu opened.
    pub(crate) fn release_layer_button(&mut self, cx: &mut Context<Self>) {
        if self.menus.holds_layer() {
            self.click_layer_button(cx);
        }
    }

    /// Open the menu, scrolled to the layer worked on.
    pub(crate) fn open_layer_menu(&mut self, cx: &mut Context<Self>) {
        self.menus.let_go_layer();
        let layers = self.layers_from_here();
        if let Some(row) = layers.iter().position(|&l| l == self.routing.layer()) {
            self.menus.layer_scroll().scroll_to_item(row);
        }
        self.menus.open_popup(ToolbarPopup::Layer);
        cx.notify();
    }

    /// Work on `layer`, picked in the menu.
    pub(crate) fn choose_layer(&mut self, layer: CopperLayer, cx: &mut Context<Self>) {
        self.menus.close_popup();
        self.menus.let_go_layer();
        self.pick_layer(BoardLayer::Copper(layer), cx);
    }

    /// The button, with its menu when that's open.
    pub(super) fn layer_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let item = ToolbarItem::Layer;
        let layers = self.layers_from_here();
        let active = self.routing.layer();
        let bars = shown(&layers, active);
        let thick = BAR.0 + BAR.1 * (bars.len() - 1) as f32;
        let gap = (STACK.1 - thick) / (bars.len().max(2) - 1) as f32;
        let stack = div()
            .flex()
            .flex_col()
            .gap(px(gap.min(4.0)))
            .children(bars.into_iter().map(|layer| {
                let on = layer == active;
                let colour = self.swatch(BoardLayer::Copper(layer));
                div()
                    .w(px(STACK.0))
                    .h(px(if on { BAR.0 } else { BAR.1 }))
                    .rounded(px(1.0))
                    .bg(Rgba {
                        a: if on { 1.0 } else { OTHERS_ALPHA },
                        ..colour
                    })
            }));
        let open = self.menus.shows(ToolbarPopup::Layer);
        let view = cx.entity().downgrade();
        let button = div()
            .id(item.id())
            .h(px(TOOLBAR_BUTTON_H))
            .pl(px(10.0))
            .pr(px(12.0))
            .rounded(px(TOOLBAR_BUTTON_H / 2.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(13.0))
            .text_color(rgb(palette::INK))
            .hover(|style| style.bg(rgb(palette::HOVER_BG)))
            // Its tooltip would cover its open menu.
            .when(!open, |button| {
                button.tooltip(help_tip(item.label(), item.help()))
            })
            .role(gpui::Role::Button)
            .aria_label(format!("{}: {}", item.label(), active.title()))
            .aria_description(item.help())
            .child(stack)
            // As wide for every layer, so the toolbar stays put.
            .child(div().w(px(52.0)).child(active.title()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| this.press_layer_button(cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.release_layer_button(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| this.menus.let_go_layer()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| this.open_layer_menu(cx)),
            )
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
                let _ = view.update(cx, |this, cx| this.click_layer_button(cx));
            });
        div()
            .relative()
            .child(button)
            .child(menu_mark())
            .children(open.then(|| self.layer_menu(&layers, cx)))
            .into_any_element()
    }

    /// The menu: every copper layer by name, in the picture's order. A row is
    /// picked by a click, or by letting go over it after holding the button.
    fn layer_menu(&self, layers: &[CopperLayer], cx: &mut Context<Self>) -> AnyElement {
        let mut list = div()
            .id("layer-menu")
            .flex()
            .flex_col()
            .w_full()
            .max_h(px(MENU_H))
            .overflow_y_scroll()
            .track_scroll(self.menus.layer_scroll())
            .py(px(4.0));
        for (index, &layer) in layers.iter().enumerate() {
            let key = match layer {
                CopperLayer::Top => "Page Up",
                CopperLayer::Bottom => "Page Down",
                CopperLayer::Inner(_) => "",
            };
            let view = cx.entity().downgrade();
            let row = div()
                .id(("layer-row", index))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(4.0))
                .text_size(px(13.0))
                .text_color(rgb(palette::INK))
                .when(layer == self.routing.layer(), |row| {
                    row.bg(rgb(palette::ACTIVE_BG))
                })
                .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                .role(gpui::Role::Button)
                .aria_label(layer.title())
                .child(
                    div()
                        .flex_none()
                        .w(px(9.0))
                        .h(px(9.0))
                        .rounded(px(4.5))
                        .bg(self.swatch(BoardLayer::Copper(layer))),
                )
                .child(div().flex_1().child(layer.title()))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(key),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseUpEvent, _window, cx| {
                        this.choose_layer(layer, cx)
                    }),
                )
                .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
                    let _ = view.update(cx, |this, cx| this.choose_layer(layer, cx));
                });
            list = list.child(row);
        }
        deferred(popup_panel().w(px(160.0)).child(list))
            .with_priority(1)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // `super::*` has gpui's `test`.
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn the_picture_has_both_faces_and_the_layer_worked_on() {
        for count in [1, 2, 4, 6, 8, 32] {
            let mut order = ecad_core::Board {
                layer_count: count,
                ..Default::default()
            }
            .layers();
            for _ in 0..2 {
                for &active in &order {
                    let bars = shown(&order, active);
                    assert_eq!(bars.len(), order.len().min(MOST_BARS));
                    assert!(bars.contains(&active));
                    assert_eq!((bars.first(), bars.last()), (order.first(), order.last()));
                    // In order, none twice.
                    let at = |l| order.iter().position(|o| o == l);
                    assert!(bars.windows(2).all(|w| at(&w[0]) < at(&w[1])));
                }
                order.reverse();
            }
        }
    }
}
