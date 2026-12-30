//! The details panel for a lone drawn item (a line, shape, curve, text, pin,
//! net label or wire): its numbers and words, each editable in place, and
//! its line style, colour and fill, for a net label its symbol, and for a
//! text whether it's straight or curved.

use super::panels::field_label;
use super::segmented::{chooser, Choice};
use super::toolbar::{palette, style_sample, to_rgba};
use super::*;
use crate::text_shape::TextShape;

impl SheetView {
    /// The rows for the part `id`, which is the single drawn item `item`.
    pub(crate) fn shape_details(&self, id: Uuid, item: &Primitive, cx: &mut Context<Self>) -> Div {
        let mut content = div().flex().flex_col().gap(px(3.0));
        content = content.child(div().text_sm().child(Icon::for_kind(item.kind).label()));

        for field in ShapeField::for_item(item) {
            let editing = match &self.editing {
                Some(EditState {
                    target: EditTarget::Shape { part, field: f },
                    buffer,
                }) if *part == id && *f == field => Some(buffer.clone()),
                _ => None,
            };
            let bg = if editing.is_some() {
                rgb(palette::EDITING_BG)
            } else {
                rgb(palette::WHITE)
            };
            let spot = FieldSpot::default();
            let shown = edit_text(editing.as_ref(), field.value(item), self.caret_on, &spot);
            self.tab_stop(EditTarget::Shape { part: id, field }, move |this, cx| {
                this.start_shape_edit(id, field, cx)
            });
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(field_label(field.label(item)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .px(px(4.0))
                            .py(px(2.0))
                            .border_1()
                            .border_color(rgb(palette::BORDER))
                            .rounded(px(FIELD_RADIUS))
                            .bg(bg)
                            .relative()
                            .text_size(px(FIELD_FONT))
                            .child(shown)
                            .child(spot.tracker()),
                    )
                    .on_mouse_move({
                        let spot = spot.clone();
                        cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                            this.drag_field(
                                EditTarget::Shape { part: id, field },
                                &spot,
                                ev,
                                window,
                                cx,
                            )
                        })
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.click_field(
                                EditTarget::Shape { part: id, field },
                                &spot,
                                ev,
                                window,
                                cx,
                                |this, cx| this.start_shape_edit(id, field, cx),
                            )
                        }),
                    ),
            );
        }

        if item.kind == PrimitiveKind::Pin {
            content = content
                .child(section("Type"))
                .child(self.pin_type_menu(id, 0, item, true, cx))
                .child(section("Connection"))
                .child(self.no_connect_chooser(id, 0, item, cx));
        }

        if item.kind == PrimitiveKind::Text {
            let shapes = TextShape::ALL
                .into_iter()
                .map(|shape| Choice::text(shape.title(), shape))
                .collect();
            let current = match item.is_straight_text() {
                true => TextShape::Straight,
                false => TextShape::Curved,
            };
            content = content.child(section("Shape")).child(chooser(
                cx,
                "text-shape",
                shapes,
                current,
                move |this, shape, cx| this.set_text_shape(id, shape, cx),
            ));
        }

        if item.kind == PrimitiveKind::NetLabel {
            let angle = item.angle;
            let symbols = NetStyle::ALL
                .into_iter()
                .map(|style| Choice::shown(symbol_icon(style, angle), style).tip(style.title()))
                .collect();
            let current = item.net_style.unwrap_or(NetStyle::Label);
            content = content.child(section("Symbol")).child(chooser(
                cx,
                "net-symbol",
                symbols,
                current,
                move |this, style, cx| this.set_net_style(id, style, cx),
            ));
        }

        if item.can_style() {
            let styles = LineStyle::ALL
                .into_iter()
                .map(|style| Choice::shown(style_sample(style, 28.0), style).tip(style.name()))
                .collect();
            content = content.child(section("Line style")).child(chooser(
                cx,
                "line-style",
                styles,
                item.line_style,
                |this, style, cx| this.set_ink_style(style, cx),
            ));
        }

        let mut swatches = div().flex().flex_wrap().items_center().gap(px(4.0));
        for color in palette() {
            let current = item.color == color;
            swatches = swatches.child(
                div()
                    .w(px(20.0))
                    .h(px(20.0))
                    .rounded(px(10.0))
                    .bg(to_rgba(color))
                    .border_2()
                    .border_color(if current {
                        rgb(palette::ACCENT)
                    } else {
                        rgb(palette::BORDER_PALE)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.set_ink_color(color, cx)
                        }),
                    ),
            );
        }
        content = content.child(section("Colour")).child(swatches);

        if item.can_fill() {
            let filled = item.filled;
            let fills = vec![Choice::text("Outline", false), Choice::text("Filled", true)];
            content = content.child(section("Fill")).child(chooser(
                cx,
                "fill",
                fills,
                filled,
                move |this, fill, _cx| {
                    if fill != filled {
                        this.toggle_fill();
                    }
                },
            ));
        }
        content
    }

    /// Draw the net label in part `part` as `style`: a plain label, or a
    /// power or ground symbol. The name, and so the net, stays the same.
    pub(crate) fn set_net_style(&mut self, part: Uuid, style: NetStyle, cx: &mut Context<Self>) {
        let wanted = (style != NetStyle::Label).then_some(style);
        let changes = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.first())
            .is_some_and(|item| item.kind == PrimitiveKind::NetLabel && item.net_style != wanted);
        if !changes {
            return;
        }
        self.push_undo();
        if let Some(item) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
            .and_then(|p| p.items.first_mut())
        {
            item.net_style = wanted;
        }
        cx.notify();
    }

    /// Start editing one number or text of the lone item in part `part`.
    pub(crate) fn start_shape_edit(
        &mut self,
        part: Uuid,
        field: ShapeField,
        cx: &mut Context<Self>,
    ) {
        let Some(buffer) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.first())
            .map(|item| field.value(item))
        else {
            return;
        };
        self.selection = HashSet::from([part]);
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::Shape { part, field },
            buffer: TextEdit::new(buffer),
        });
        cx.notify();
    }
}

fn section(title: &'static str) -> Div {
    div()
        .mt(px(4.0))
        .text_sm()
        .font_weight(FontWeight::BOLD)
        .child(title)
}

/// A net-label symbol, drawn as it would look on a label turned to `angle`.
fn symbol_icon(style: NetStyle, angle: f64) -> impl IntoElement {
    let ink: Rgba = rgb(palette::INK);
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| {
            crate::render::paint_net_style_icon(style, angle, bounds, ink, window, cx)
        },
    )
    .w(px(22.0))
    .h(px(22.0))
}
