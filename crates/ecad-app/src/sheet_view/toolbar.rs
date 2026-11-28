//! Drawing the toolbar: one row of rounded groups of icon buttons, like the
//! Swift app's unified toolbar, with the line width, colour well and copper
//! layer drawn as controls.

use super::*;
use crate::toolbar::{format_width, Segment, ToolbarContext, ToolbarItem};

const PILL_HEIGHT: f32 = 38.0;
const BUTTON_W: f32 = 36.0;
const BUTTON_H: f32 = 30.0;
const ICON_SIZE: f32 = 22.0;

/// Line widths offered by the width control, in millimetres.
const WIDTHS: [f64; 8] = [0.1, 0.25, 0.35, 0.5, 0.7, 1.0, 1.5, 2.0];

const INK: u32 = 0x1d1d1f;
const DISABLED: u32 = 0xb4b4b4;
const ACTIVE: u32 = 0x0a64e6;
const ACTIVE_BG: u32 = 0xe3ecff;
const HOVER_BG: u32 = 0xebebeb;
const EDGE: u32 = 0xdedede;

/// Which toolbar pop-up is open.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarPopup {
    LineWidth,
    LineStyle,
    Colour,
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
    .w(px(ICON_SIZE))
    .h(px(ICON_SIZE))
}

fn pill(children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .px(px(4.0))
        .h(px(PILL_HEIGHT))
        .rounded(px(PILL_HEIGHT / 2.0))
        .bg(rgb(0xffffff))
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
            .bg(rgb(0xf6f6f6))
            .border_b_1()
            .border_color(rgb(EDGE))
            .occlude();
        for segment in segments {
            row = match segment {
                Segment::Group(items) => row.child(self.toolbar_group(&items, cx)),
                Segment::Gap => row.child(div().w(px(6.0))),
                Segment::Flexible => row.child(div().flex_1()),
            };
        }
        row.into_any_element()
    }

    /// Neighbouring buttons share a rounded pill; controls stand on their own.
    fn toolbar_group(&self, items: &[ToolbarItem], cx: &mut Context<Self>) -> AnyElement {
        let mut group = div().flex().items_center().gap(px(6.0));
        let mut buttons: Vec<AnyElement> = Vec::new();
        for &item in items {
            match item.icon() {
                Some(icon) => buttons.push(self.toolbar_button(item, icon, cx)),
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
        let color = match (state.enabled, state.active) {
            (false, _) => DISABLED,
            (true, true) => ACTIVE,
            (true, false) => INK,
        };
        let mut button = div()
            .id(item.id())
            .w(px(BUTTON_W))
            .h(px(BUTTON_H))
            .rounded(px(BUTTON_H / 2.0))
            .flex()
            .items_center()
            .justify_center()
            .tooltip(move |_window, cx| cx.new(|_cx| IconTooltip { text: item.label() }).into())
            .child(icon_canvas(icon, color));
        if state.active {
            button = button.bg(rgb(ACTIVE_BG));
        }
        if state.enabled {
            button = button.hover(|style| style.bg(rgb(HOVER_BG))).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| this.perform(item, cx)),
            );
        }
        button.into_any_element()
    }

    fn toolbar_control(&self, item: ToolbarItem, cx: &mut Context<Self>) -> AnyElement {
        match item {
            ToolbarItem::LineWidth => self.width_control(cx),
            ToolbarItem::LineStyle => self.style_control(cx),
            ToolbarItem::Colour => self.colour_control(cx),
            ToolbarItem::Layer => self.layer_control(cx),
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
            .h(px(BUTTON_H))
            .px(px(8.0))
            .rounded(px(8.0))
            .flex()
            .items_center()
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .tooltip(move |_window, cx| cx.new(|_cx| IconTooltip { text: item.label() }).into())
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
            for width in WIDTHS {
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
            .border_color(rgb(0xc8c8c8));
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
                        .border_color(if current { rgb(ACTIVE) } else { rgb(0xffffff) })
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

    /// One segment per copper layer of the board; the chosen one is where new
    /// tracks go.
    fn layer_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let layers = self
            .board_ref()
            .map(|board| board.layers())
            .unwrap_or_else(|| vec![CopperLayer::Top, CopperLayer::Bottom]);
        if layers.len() > 6 {
            return self.layer_stepper(cx);
        }
        let mut control = div()
            .flex()
            .items_center()
            .h(px(28.0))
            .p(px(2.0))
            .rounded(px(8.0))
            .bg(rgb(0xe6e6e6));
        for layer in layers {
            let mut segment = div()
                .h_full()
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(6.0))
                .text_size(px(13.0))
                .text_color(rgb(INK))
                .child(layer_short_name(layer))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.route_layer = layer;
                        cx.notify();
                    }),
                );
            if layer == self.route_layer {
                segment = segment.bg(rgb(0xffffff));
            }
            control = control.child(segment);
        }
        control.into_any_element()
    }

    /// With more than six layers: the routing layer between
    /// buttons that step up and down the stack.
    fn layer_stepper(&self, cx: &mut Context<Self>) -> AnyElement {
        let step = |label: &'static str, forward: bool, cx: &mut Context<Self>| {
            div()
                .h_full()
                .px(px(8.0))
                .flex()
                .items_center()
                .rounded(px(6.0))
                .text_size(px(13.0))
                .text_color(rgb(INK))
                .hover(|style| style.bg(rgb(HOVER_BG)))
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.step_route_layer(forward, cx)
                    }),
                )
        };
        div()
            .flex()
            .items_center()
            .h(px(28.0))
            .p(px(2.0))
            .rounded(px(8.0))
            .bg(rgb(0xe6e6e6))
            .child(step("‹", false, cx))
            .child(
                div()
                    .h_full()
                    .w(px(64.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .bg(rgb(0xffffff))
                    .text_size(px(13.0))
                    .text_color(rgb(INK))
                    .child(self.route_layer.title()),
            )
            .child(step("›", true, cx))
            .into_any_element()
    }
}

/// A layer's name in the side-by-side chooser: inner layers by number alone.
fn layer_short_name(layer: CopperLayer) -> String {
    match layer {
        CopperLayer::Inner(n) => n.to_string(),
        other => other.title(),
    }
}

/// A short horizontal line drawn in `style`, `width` pixels long.
fn style_sample(style: LineStyle, width: f32) -> impl IntoElement {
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

/// The floating panel a pop-up's contents sit in, just below its button.
fn popup_panel() -> Div {
    div()
        .absolute()
        .top(px(BUTTON_H + 8.0))
        .left(px(0.0))
        .flex()
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded(px(8.0))
        .occlude()
}
