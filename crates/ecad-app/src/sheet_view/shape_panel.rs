//! The details panel for a lone drawn item (a line, shape, curve, text, pin,
//! net label or wire): its numbers and words, each editable in place, and
//! its line style, colour and fill, and for a net label its symbol.

use super::toolbar::{palette, to_rgba};
use super::*;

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
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            let spot = FieldSpot::default();
            let shown = edit_text(editing.as_ref(), field.value(item), self.caret_on);
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(84.0)).text_sm().child(field.label(item)))
                    .child(
                        div()
                            .flex_1()
                            .px(px(4.0))
                            .py(px(2.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(bg)
                            .relative()
                            .text_size(px(FIELD_FONT))
                            .child(shown)
                            .child(spot.tracker()),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.click_field(
                                EditTarget::Shape { part: id, field },
                                &spot,
                                ev.position,
                                window,
                                cx,
                                |this, cx| this.start_shape_edit(id, field, cx),
                            )
                        }),
                    ),
            );
        }

        if item.kind == PrimitiveKind::NetLabel {
            let current = item.net_style.unwrap_or(NetStyle::Label);
            let mut row = div().flex().items_center().gap(px(4.0));
            for (index, style) in NetStyle::ALL.into_iter().enumerate() {
                row = row.child(symbol_button(
                    cx,
                    id,
                    index,
                    style,
                    item.angle,
                    current == style,
                ));
            }
            content = content.child(section("Symbol")).child(row);
        }

        if item.can_style() {
            let mut row = div().flex().flex_wrap().items_center().gap(px(4.0));
            for style in LineStyle::ALL {
                row = row.child(tool_button(
                    cx,
                    style.name(),
                    item.line_style == style,
                    move |this, cx| this.set_ink_style(style, cx),
                ));
            }
            content = content.child(section("Line style")).child(row);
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
                        rgb(0x0a64e6)
                    } else {
                        rgb(0xdddddd)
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
            content = content
                .child(section("Fill"))
                .child(
                    div()
                        .flex()
                        .child(tool_button(cx, "Filled", item.filled, |this, cx| {
                            this.toggle_fill();
                            cx.notify();
                        })),
                );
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

/// One net-label symbol to pick, drawn as it would look on this label.
fn symbol_button(
    cx: &Context<SheetView>,
    part: Uuid,
    index: usize,
    style: NetStyle,
    angle: f64,
    active: bool,
) -> Stateful<Div> {
    let ink: Rgba = rgb(if active { 0x0a64e6 } else { 0x1d1d1f });
    let icon = canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| {
            crate::render::paint_net_style_icon(style, angle, bounds, ink, window, cx)
        },
    )
    .w(px(26.0))
    .h(px(26.0));
    div()
        .id(("net-symbol", index))
        .p(px(2.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(rgb(if active { 0x0a64e6 } else { 0xcccccc }))
        .bg(rgb(if active { 0xe3ecff } else { 0xffffff }))
        .hover(|style| style.bg(rgb(0xebebeb)))
        .tooltip(move |_window, cx| {
            cx.new(|_cx| IconTooltip {
                text: style.title(),
            })
            .into()
        })
        .child(icon)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                this.set_net_style(part, style, cx)
            }),
        )
}
