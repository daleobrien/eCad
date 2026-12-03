//! The details panel when nothing is selected: the sheet itself — its page,
//! size and title block, each title field editable in place.

use super::panels::field_label;
use super::*;
use ecad_core::SheetSize;

impl SheetView {
    /// The rows describing the sheet, for the details panel.
    pub(crate) fn sheet_details(&self, cx: &mut Context<Self>) -> Div {
        let page_count = self.drawing.pages.len().max(1);
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(div().text_sm().child(format!(
                "Page {} of {}, {}",
                self.page_index + 1,
                page_count,
                SheetSize::name_of(self.drawing.sheet_size)
            )))
            .child(
                div()
                    .mt(px(4.0))
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child("Title Block"),
            );

        let block = self.drawing.title_block.clone().unwrap_or_default();
        for field in TitleField::ALL {
            let editing = match &self.editing {
                Some(EditState {
                    target: EditTarget::TitleField(f),
                    buffer,
                }) if *f == field => Some(buffer.clone()),
                _ => None,
            };
            let bg = if editing.is_some() {
                rgb(palette::EDITING_BG)
            } else {
                rgb(palette::WHITE)
            };
            let spot = FieldSpot::default();
            let shown = edit_text(
                editing.as_ref(),
                field.value(&block).to_string(),
                self.caret_on,
                &spot,
            );
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(field_label(field.label()))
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
                            this.drag_field(EditTarget::TitleField(field), &spot, ev, window, cx)
                        })
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.click_field(
                                EditTarget::TitleField(field),
                                &spot,
                                ev,
                                window,
                                cx,
                                |this, cx| this.start_title_edit(field, cx),
                            )
                        }),
                    ),
            );
        }
        content
    }
}
