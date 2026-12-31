//! Drawing the toolbar: one row of rounded groups of icon buttons, like the
//! Swift app's unified toolbar, with the line width, colour well and copper
//! layer drawn as controls.

use super::help::help_tip;
use super::segmented::{chooser, layer_choices_with_colours};
use super::*;
use crate::focus::chip_text;
use crate::settings::ui::{
    TOOLBAR_BUTTON_H, TOOLBAR_BUTTON_W, TOOLBAR_ICON_SIZE, TOOLBAR_PILL_HEIGHT, TOOLBAR_WIDTHS,
};
use crate::toolbar::{format_width, Segment, ToolbarContext, ToolbarItem};

const INK: u32 = palette::INK;
const DISABLED: u32 = palette::DISABLED;
const ACTIVE: u32 = palette::ACCENT;
const ACTIVE_BG: u32 = palette::ACTIVE_BG;
const HOVER_BG: u32 = palette::HOVER_BG;
const EDGE: u32 = palette::BORDER_TOOLBAR;

/// Whether `item` is an Aa button, the sheet's or the board's, which has a
/// menu.
fn is_text(item: ToolbarItem) -> bool {
    matches!(
        item,
        ToolbarItem::Place(PrimitiveKind::Text) | ToolbarItem::BoardText
    )
}

/// Which toolbar pop-up is open.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarPopup {
    LineWidth,
    LineStyle,
    Colour,
    /// The kinds of text the Aa button places (`text_menu.rs`).
    TextShape,
}

/// The colours offered by the colour well.
pub(crate) fn palette() -> [RGBA; 8] {
    [
        RGBA::INK,
        RGBA::new(0.45, 0.45, 0.45, 1.0),
        RGBA::new(0.85, 0.20, 0.20, 1.0),
        RGBA::new(0.95, 0.55, 0.10, 1.0),
        RGBA::new(0.20, 0.60, 0.30, 1.0),
        RGBA::new(0.20, 0.40, 0.85, 1.0),
        RGBA::new(0.65, 0.35, 0.75, 1.0),
        RGBA::new(0.55, 0.35, 0.20, 1.0),
    ]
}

pub(crate) fn to_rgba(color: RGBA) -> Rgba {
    Rgba {
        r: color.r as f32,
        g: color.g as f32,
        b: color.b as f32,
        a: color.a as f32,
    }
}

/// An icon drawn in code, `ICON_SIZE` square.
pub(crate) fn icon_canvas(icon: Icon, color: u32) -> impl IntoElement {
    let color: Rgba = rgb(color);
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| {
            crate::render::paint_icon(icon, bounds, color, window, cx);
        },
    )
    .w(px(TOOLBAR_ICON_SIZE))
    .h(px(TOOLBAR_ICON_SIZE))
}

fn pill(children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .px(px(4.0))
        .h(px(TOOLBAR_PILL_HEIGHT))
        .rounded(px(TOOLBAR_PILL_HEIGHT / 2.0))
        .bg(rgb(palette::WHITE))
        .border_1()
        .border_color(rgb(EDGE))
        .children(children)
}

impl SheetView {
    pub(crate) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let segments = match self.toolbar_context() {
            ToolbarContext::Schematic => self.schematic_toolbar.segments(),
            ToolbarContext::Pcb => self.pcb_toolbar.segments(),
        };
        let mut row = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(TOOLBAR_HEIGHT))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .bg(rgb(palette::TOOLBAR_BG))
            .border_b_1()
            .border_color(rgb(EDGE))
            .occlude();
        // The tools scroll sideways when the window is too narrow for them
        // all, so the focus chip at the right always shows.
        let mut tools = div()
            .id("toolbar-tools")
            .flex_1()
            .min_w(px(0.0))
            .overflow_x_scroll()
            .flex()
            .items_center()
            .gap(px(8.0));
        row = row.children(self.menu_button(cx));
        for segment in segments {
            tools = match segment {
                Segment::Group(items) => tools.child(self.toolbar_group(&items, cx)),
                Segment::Gap => tools.child(div().flex_none().w(px(6.0))),
                Segment::Flexible => tools.child(div().flex_1()),
            };
        }
        row = row.child(tools);
        // The focus chip and the routing job going, if any, at the far
        // right. (Design Check's counts are on the activity bar.)
        let right = div()
            .ml_auto()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .children(self.focus_chip(cx))
            .children(self.routing_status(cx));
        row.child(right).into_any_element()
    }

    /// Neighbouring buttons share a rounded pill, the copper layers with them;
    /// other controls stand on their own.
    fn toolbar_group(&self, items: &[ToolbarItem], cx: &mut Context<Self>) -> AnyElement {
        let mut group = div().flex_none().flex().items_center().gap(px(6.0));
        let mut buttons: Vec<AnyElement> = Vec::new();
        for &item in items.iter().filter(|&&item| self.item_shown(item)) {
            match item.icon() {
                Some(icon) => buttons.push(self.toolbar_button(item, icon, cx)),
                None if item == ToolbarItem::Layer => buttons.push(self.layer_control(cx)),
                None => {
                    if !buttons.is_empty() {
                        group = group.child(pill(std::mem::take(&mut buttons)));
                    }
                    group = group.child(self.toolbar_control(item, cx));
                }
            }
        }
        if !buttons.is_empty() {
            group = group.child(pill(buttons));
        }
        group.into_any_element()
    }

    fn toolbar_button(&self, item: ToolbarItem, icon: Icon, cx: &mut Context<Self>) -> AnyElement {
        let state = self.item_state(item);
        let label = self.item_label(item);
        let help = self.item_help(item);
        let color = match (state.enabled, state.active) {
            (false, _) => DISABLED,
            (true, true) => ACTIVE,
            (true, false) => INK,
        };
        let menu_open = is_text(item) && self.toolbar_popup == Some(ToolbarPopup::TextShape);
        let mut button = div()
            .id(item.id())
            .w(px(TOOLBAR_BUTTON_W))
            .h(px(TOOLBAR_BUTTON_H))
            .rounded(px(TOOLBAR_BUTTON_H / 2.0))
            .flex()
            .items_center()
            .justify_center()
            // Its tooltip would cover its open menu.
            .when(!menu_open, |button| button.tooltip(help_tip(label, help)))
            // Only an icon shows; say what it is to VoiceOver and the like.
            .role(gpui::Role::Button)
            .aria_label(label)
            .aria_description(help)
            .aria_selected(state.active)
            .child(icon_canvas(icon, color));
        if state.active {
            button = button.bg(rgb(ACTIVE_BG));
        }
        if is_text(item) && state.enabled {
            return self.text_button(item, button, cx);
        }
        if state.enabled {
            let view = cx.entity().downgrade();
            button = button
                .hover(|style| style.bg(rgb(HOVER_BG)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.perform(item, cx)
                    }),
                )
                .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
                    let _ = view.update(cx, |this, cx| this.perform(item, cx));
                });
        }
        button.into_any_element()
    }

    /// The Aa button: a click places text, and holding it down or
    /// right-clicking opens its menu, which the mark in its corner stands for.
    fn text_button(
        &self,
        item: ToolbarItem,
        button: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity().downgrade();
        let button = button
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.press_text_button(item, cx)
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| this.release_text_button()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| this.release_text_button()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| this.open_text_menu(cx)),
            )
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
                let _ = view.update(cx, |this, cx| this.perform(item, cx));
            });
        div()
            .relative()
            .child(button)
            .child(menu_mark())
            .children(self.text_menu(cx))
            .into_any_element()
    }

    fn toolbar_control(&self, item: ToolbarItem, cx: &mut Context<Self>) -> AnyElement {
        match item {
            ToolbarItem::LineWidth => self.width_control(cx),
            ToolbarItem::LineStyle => self.style_control(cx),
            ToolbarItem::Colour => self.colour_control(cx),
            _ => div().into_any_element(),
        }
    }

    /// A button that opens `popup`, with the pop-up beneath it when open.
    fn popup_control(
        &self,
        item: ToolbarItem,
        face: impl IntoElement,
        popup: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = div()
            .id(item.id())
            .h(px(TOOLBAR_BUTTON_H))
            .px(px(8.0))
            .rounded(px(8.0))
            .flex()
            .items_center()
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .tooltip(help_tip(item.label(), item.help()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| this.perform(item, cx)),
            )
            .child(face);
        div()
            .relative()
            .child(button)
            .children(popup)
            .into_any_element()
    }

    fn width_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let face = div()
            .text_size(px(15.0))
            .text_color(rgb(INK))
            .child(format_width(self.ink_width));
        let popup = (self.toolbar_popup == Some(ToolbarPopup::LineWidth)).then(|| {
            let mut list = popup_panel().flex_col().w(px(80.0)).py(px(4.0));
            for width in TOOLBAR_WIDTHS {
                let current = (self.ink_width - width).abs() < 1e-9;
                let mut row = div()
                    .px(px(12.0))
                    .py(px(3.0))
                    .text_size(px(14.0))
                    .hover(|style| style.bg(rgb(HOVER_BG)))
                    .child(format_width(width))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.toolbar_popup = None;
                            this.set_ink_width(width, cx);
                        }),
                    );
                if current {
                    row = row.bg(rgb(ACTIVE_BG));
                }
                list = list.child(row);
            }
            deferred(list).with_priority(1).into_any_element()
        });
        self.popup_control(ToolbarItem::LineWidth, face, popup, cx)
    }

    fn style_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let face = style_sample(self.ink_style, 34.0);
        let popup = (self.toolbar_popup == Some(ToolbarPopup::LineStyle)).then(|| {
            let mut list = popup_panel().flex_col().w(px(132.0)).py(px(4.0));
            for style in LineStyle::ALL {
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .text_size(px(13.0))
                    .text_color(rgb(INK))
                    .hover(|s| s.bg(rgb(HOVER_BG)))
                    .child(style_sample(style, 40.0))
                    .child(style.name())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.toolbar_popup = None;
                            this.set_ink_style(style, cx);
                        }),
                    );
                if style == self.ink_style {
                    row = row.bg(rgb(ACTIVE_BG));
                }
                list = list.child(row);
            }
            deferred(list).with_priority(1).into_any_element()
        });
        self.popup_control(ToolbarItem::LineStyle, face, popup, cx)
    }

    fn colour_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let face = div()
            .w(px(46.0))
            .h(px(22.0))
            .rounded(px(11.0))
            .bg(to_rgba(self.ink_color))
            .border_1()
            .border_color(rgb(palette::BORDER_SWATCH));
        let popup = (self.toolbar_popup == Some(ToolbarPopup::Colour)).then(|| {
            let mut grid = popup_panel()
                .flex_wrap()
                .w(px(132.0))
                .gap(px(6.0))
                .p(px(8.0));
            for color in palette() {
                let current = self.ink_color == color;
                grid = grid.child(
                    div()
                        .w(px(24.0))
                        .h(px(24.0))
                        .rounded(px(12.0))
                        .bg(to_rgba(color))
                        .border_2()
                        .border_color(if current {
                            rgb(ACTIVE)
                        } else {
                            rgb(palette::WHITE)
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                this.toolbar_popup = None;
                                this.set_ink_color(color, cx);
                            }),
                        ),
                );
            }
            deferred(grid).with_priority(1).into_any_element()
        });
        self.popup_control(ToolbarItem::Colour, face, popup, cx)
    }

    /// The focus chip: `(Board: Top)` or `(Schematic)`. Click to switch by
    /// hand. Hidden when the drawing has no board.
    fn focus_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.board_ref()?;
        let text = chip_text(self.focus(), self.active_layer());
        Some(
            div()
                .id("focus-chip")
                .h(px(TOOLBAR_BUTTON_H))
                .px(px(8.0))
                .rounded(px(8.0))
                .flex()
                .items_center()
                .text_size(px(13.0))
                .text_color(rgb(INK))
                .hover(|style| style.bg(rgb(HOVER_BG)))
                .tooltip(help_tip(
                    "Focus",
                    "What the toolbar works on: the schematic or the board. Click to switch.",
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| this.toggle_focus(cx)),
                )
                .child(text)
                .into_any_element(),
        )
    }

    /// The copper layer new tracks go on, in the shared chooser, each with a
    /// dot of its colour on the board: side by side
    /// for up to six layers, a stepper beyond.
    fn layer_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let layers = self
            .board_ref()
            .map(|board| board.layers())
            .unwrap_or_else(|| vec![CopperLayer::Top, CopperLayer::Bottom]);
        chooser(
            cx,
            "route-layer",
            layer_choices_with_colours(&layers, |layer| {
                self.swatch(ecad_core::BoardLayer::Copper(layer))
            }),
            self.routing.layer,
            |this, layer, cx| {
                this.pick_layer(ecad_core::BoardLayer::Copper(layer), cx);
            },
        )
        .into_any_element()
    }
}

/// A short horizontal line drawn in `style`, `width` pixels long.
pub(crate) fn style_sample(style: LineStyle, width: f32) -> impl IntoElement {
    let color: Rgba = rgb(INK);
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, _cx| {
            let x: f32 = bounds.origin.x.into();
            let y: f32 = bounds.origin.y.into();
            let h: f32 = bounds.size.height.into();
            let w: f32 = bounds.size.width.into();
            let mid = f64::from(y + h / 2.0);
            let line = [Pt::new(f64::from(x), mid), Pt::new(f64::from(x + w), mid)];
            // Pattern lengths in pixels, as for a 1.5 px line.
            for run in ecad_core::line_style::dash(&line, false, &style.pattern(1.5)) {
                let mut pb = PathBuilder::stroke(px(2.0));
                pb.move_to(point(px(run[0].x as f32), px(run[0].y as f32)));
                for p in &run[1..] {
                    pb.line_to(point(px(p.x as f32), px(p.y as f32)));
                }
                if let Ok(path) = pb.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .w(px(width))
    .h(px(12.0))
}

/// A small triangle in a button's bottom right corner: it has a menu.
fn menu_mark() -> impl IntoElement {
    let color: Rgba = rgb(INK);
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, _cx| {
            let mut path = PathBuilder::fill();
            path.move_to(bounds.bottom_right());
            path.line_to(bounds.top_right());
            path.line_to(bounds.bottom_left());
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .right(px(3.0))
    .bottom(px(3.0))
    .w(px(4.0))
    .h(px(4.0))
}

/// The floating panel a pop-up's contents sit in, just below its button.
pub(crate) fn popup_panel() -> Div {
    div()
        .absolute()
        .top(px(TOOLBAR_BUTTON_H + 8.0))
        .left(px(0.0))
        .flex()
        .bg(rgb(palette::WHITE))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded(px(8.0))
        .occlude()
}
