//! What the panels that open over the whole window share (the command
//! palette and the examples): the text box at the top, and the clear sheet
//! behind that closes them when it's clicked.

use super::caret::{click_text, edit_text, FieldSpot};
use super::*;

impl SheetView {
    /// The panel's text box, which says `hint` while it's empty. `edit_of`
    /// finds what's typed in it.
    pub(super) fn overlay_field(
        &self,
        edit: &TextEdit,
        hint: &'static str,
        edit_of: fn(&mut Self) -> Option<&mut TextEdit>,
        cx: &mut Context<Self>,
    ) -> Div {
        let spot = FieldSpot::with_inset(9.0);
        let text = edit.text().to_string();
        let shown = edit_text(Some(edit), text.clone(), self.typing.caret_on(), &spot);
        div()
            .relative()
            .flex_none()
            .px(px(8.0))
            .py(px(5.0))
            .border_1()
            .border_color(rgb(palette::ACCENT))
            .rounded(px(6.0))
            .bg(rgb(palette::WHITE))
            .text_size(px(15.0))
            .child(shown)
            .when(text.is_empty(), |field| {
                field.child(
                    div()
                        .absolute()
                        .top(px(5.0))
                        .left(px(9.0))
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(hint),
                )
            })
            .child(spot.tracker())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(edit) = edit_of(this) {
                        if let Some(at) = spot.caret_at(edit.text(), ev.position, window) {
                            click_text(edit, at, ev);
                        }
                    }
                    this.typing.show_caret();
                    cx.notify();
                }),
            )
    }

    /// A panel `width` wide near the top of the window, over the sheet that
    /// calls `close` when it's clicked.
    pub(super) fn overlay_panel(
        &self,
        width: f32,
        close: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
        fill: impl FnOnce(Div) -> Div,
    ) -> AnyElement {
        let left = ((self.viewport.width - width) / 2.0).max(8.0);
        let panel = div()
            .absolute()
            .top(px(TOOLBAR_HEIGHT + 24.0))
            .left(px(left))
            .w(px(width))
            .p(px(8.0))
            .bg(rgb(palette::WHITE))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .rounded(px(8.0))
            .shadow_lg()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev: &MouseDownEvent, _window, cx| cx.stop_propagation()),
            );
        let sheet = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| close(this, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| close(this, cx)),
            )
            .child(fill(panel));
        deferred(sheet).with_priority(2).into_any_element()
    }
}
