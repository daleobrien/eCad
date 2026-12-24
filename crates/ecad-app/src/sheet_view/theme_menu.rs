//! The Colours row of the board's settings: a button naming the board's
//! colour theme, which drops down the themes with, beside them, an info
//! panel on the one pointed at: what it's like and a small board drawn in it.

use super::*;
use crate::board_theme::BoardTheme;
use crate::layer_look::LayerLook;
use crate::render::{paint_theme_sample, CopperLook, SAMPLE_SHAPE};
use crate::sheet_view::pours::PourShade;

/// The themes' names, and the info panel's picture, in pixels.
const NAMES_W: f32 = 100.0;
const PICTURE_W: f32 = 320.0;

/// The menu while it's down, with the theme pointed at (at first the one in
/// use).
#[derive(Copy, Clone, Debug)]
pub(crate) struct ThemeMenu {
    pointed: BoardTheme,
}

impl SheetView {
    /// The "Colours" row: the theme in use, and its menu when it's down.
    pub(crate) fn theme_row(&self, cx: &mut Context<Self>) -> Div {
        let current = self.layer_look.theme;
        let open = self.theme_menu.is_some();
        let button = div()
            .id("board-theme")
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(rgb(palette::BORDER_LIGHT))
            .bg(rgb(palette::WHITE))
            .hover(|style| style.bg(rgb(palette::HOVER_BG)))
            .text_sm()
            .child(current.name())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child("▾"),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    // By what was drawn: a click here while it's down has
                    // already put it away, as one outside it.
                    this.theme_menu = (!open).then_some(ThemeMenu { pointed: current });
                    cx.notify();
                }),
            );
        let menu = self.theme_menu.map(|menu| self.theme_list(menu, cx));
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child("Colours"))
            // Beside the button rather than under it: near the window's foot
            // the menu moves up, and would cover the button.
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(4.0))
                    .child(button)
                    // In a box of its own, as what floats takes no place in
                    // a row.
                    .child(div().children(menu)),
            )
    }

    /// The themes to pick from, with the info panel beside them.
    fn theme_list(&self, menu: ThemeMenu, cx: &mut Context<Self>) -> impl IntoElement {
        let mut names = div().flex_none().w(px(NAMES_W)).flex().flex_col();
        for (row, theme) in BoardTheme::ALL.into_iter().enumerate() {
            let mut item = div()
                .id(("board-theme-choice", row))
                .px(px(10.0))
                .py(px(3.0))
                .text_sm()
                .child(theme.name())
                .on_mouse_move(cx.listener(move |this, _ev: &MouseMoveEvent, _window, cx| {
                    if let Some(menu) = &mut this.theme_menu {
                        if menu.pointed != theme {
                            menu.pointed = theme;
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        // The rest of a double click on the button isn't a
                        // choice, should the menu have come up under it.
                        if ev.click_count > 1 {
                            return;
                        }
                        this.theme_menu = None;
                        let look = this.layer_look;
                        this.set_layer_look(LayerLook { theme, ..look }, cx);
                    }),
                );
            if theme == self.layer_look.theme {
                item = item.bg(rgb(palette::ACTIVE_BG));
            } else if theme == menu.pointed {
                item = item.bg(rgb(palette::HOVER_BG));
            }
            names = names.child(item);
        }
        let list = div()
            .flex()
            .py(px(4.0))
            .bg(rgb(palette::WHITE))
            .border_1()
            .border_color(rgb(palette::BORDER_LIGHT))
            .rounded(px(6.0))
            .text_color(rgb(palette::INK))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                this.theme_menu = None;
                cx.notify();
            }))
            .child(names)
            .child(self.theme_info(menu.pointed));
        deferred(
            anchored()
                .anchor(gpui::Anchor::TopLeft)
                .snap_to_window()
                .child(list),
        )
        .with_priority(1)
    }

    /// What `theme` is like: its name, a sentence on it, and the sample board
    /// from above with copper and pours shown as the user has them.
    fn theme_info(&self, theme: BoardTheme) -> Div {
        let look = CopperLook {
            flipped: false,
            opaque: self.layer_look.opaque,
            theme,
        };
        let pours = (
            self.pour_shade.strength(false),
            self.pour_shade == PourShade::Hatched,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(4.0))
            .border_l_1()
            .border_color(rgb(palette::BORDER_LIGHT))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(theme.name()),
            )
            .child(
                canvas(
                    |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| {
                        paint_theme_sample(look, pours, bounds, window, cx)
                    },
                )
                .w(px(PICTURE_W))
                .h(px(PICTURE_W * SAMPLE_SHAPE)),
            )
            .child(
                div()
                    .w(px(PICTURE_W))
                    // Room for two lines, so the menu doesn't change size.
                    .min_h(px(34.0))
                    .text_xs()
                    .text_color(rgb(palette::TEXT_MUTED))
                    .child(theme.help()),
            )
    }
}
