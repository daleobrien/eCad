//! The Aa button's menu, on the sheet's toolbar and the board's, which picks
//! the kind of text it places (see [`TextShape`]). It opens when the button is held down or right-clicked;
//! a plain click places the kind picked last.

use std::time::Duration;

use super::toolbar::{popup_panel, ToolbarPopup};
use super::*;
use crate::text_shape::TextShape;
use crate::toolbar::{ToolbarContext, ToolbarItem};

/// How long the button is held before its menu opens.
pub(super) const HOLD: Duration = Duration::from_millis(350);

impl SheetView {
    /// The button went down: take up the text tool, as a click does, and open
    /// the menu if it's still down in a moment.
    pub(crate) fn press_text_button(&mut self, item: ToolbarItem, cx: &mut Context<Self>) {
        self.perform(item, cx);
        self.text_hold = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            this.update(cx, |this, cx| this.open_text_menu(cx)).ok();
        }));
    }

    /// The button was let go.
    pub(crate) fn release_text_button(&mut self) {
        self.text_hold = None;
    }

    pub(crate) fn open_text_menu(&mut self, cx: &mut Context<Self>) {
        self.cancel_placing();
        if self.tool.is_board_text() {
            self.tool = Tool::Select;
        }
        self.toolbar_popup = Some(ToolbarPopup::TextShape);
        cx.notify();
    }

    /// Pick the kind of text the button places, and start placing one.
    pub(crate) fn choose_text_shape(&mut self, shape: TextShape, cx: &mut Context<Self>) {
        self.toolbar_popup = None;
        self.text_hold = None;
        self.text_shape = shape;
        shape.remember();
        if self.toolbar_context() == ToolbarContext::Pcb {
            self.take_board_text_tool(cx);
        } else {
            self.take_up(Tool::Place {
                kind: PrimitiveKind::Text,
                shown: false,
            });
        }
        cx.notify();
    }

    /// The menu, while it's open. A row is picked by a click, or by letting
    /// go over it after holding the button.
    pub(crate) fn text_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.toolbar_popup != Some(ToolbarPopup::TextShape) {
            return None;
        }
        let mut list = popup_panel().flex_col().w(px(110.0)).py(px(4.0));
        for shape in TextShape::ALL {
            let mut row = div()
                .px(px(12.0))
                .py(px(4.0))
                .text_size(px(13.0))
                .text_color(rgb(palette::INK))
                .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                .child(shape.title())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.choose_text_shape(shape, cx)
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseUpEvent, _window, cx| {
                        this.choose_text_shape(shape, cx)
                    }),
                );
            if shape == self.text_shape {
                row = row.bg(rgb(palette::ACTIVE_BG));
            }
            list = list.child(row);
        }
        Some(deferred(list).with_priority(1).into_any_element())
    }

    /// Lay the lone text in part `part` out straight, or along an arc.
    pub(crate) fn set_text_shape(&mut self, part: Uuid, shape: TextShape, cx: &mut Context<Self>) {
        let changes = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.first())
            .is_some_and(|item| item.is_straight_text() != shape.is_straight());
        if !changes {
            return;
        }
        self.push_undo();
        if let Some(item) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
            .and_then(|p| p.items.first_mut())
        {
            item.set_straight_text(shape.is_straight());
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use gpui::{Entity, TestAppContext};

    use super::*;

    fn view(cx: &mut TestAppContext) -> Entity<SheetView> {
        cx.new(|cx| SheetView::new(Drawing::new_drawing(), "text".into(), None, cx))
    }

    #[gpui::test]
    fn holding_the_button_opens_the_menu_and_a_click_does_not(cx: &mut TestAppContext) {
        let view = view(cx);
        view.update(cx, |view, cx| {
            view.press_text_button(ToolbarItem::Place(PrimitiveKind::Text), cx);
            view.release_text_button();
        });
        cx.executor().advance_clock(HOLD * 2);
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert_eq!(view.toolbar_popup, None);
            assert_eq!(view.placing(), Some(PrimitiveKind::Text));
            view.cancel_placing();
            view.press_text_button(ToolbarItem::Place(PrimitiveKind::Text), cx);
        });
        cx.executor().advance_clock(HOLD * 2);
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert_eq!(view.toolbar_popup, Some(ToolbarPopup::TextShape));
            assert_eq!(view.placing(), None);
        });
    }

    #[gpui::test]
    fn the_kind_picked_is_the_kind_placed(cx: &mut TestAppContext) {
        let view = view(cx);
        view.update(cx, |view, cx| {
            for shape in TextShape::ALL {
                view.choose_text_shape(shape, cx);
                assert_eq!(view.placing(), Some(PrimitiveKind::Text));
                view.place_at(PrimitiveKind::Text, Pt::new(50.0, 50.0), cx);
                let part = view.drawing.pages[view.page_index].parts.last().unwrap();
                assert_eq!(part.items[0].is_straight_text(), shape.is_straight());
            }
            // And the last, curved, can be straightened, as one undo step.
            let id = *view.selection.iter().next().unwrap();
            let steps = view.history.undo.len();
            view.set_text_shape(id, TextShape::Straight, cx);
            view.set_text_shape(id, TextShape::Straight, cx);
            assert_eq!(view.history.undo.len(), steps + 1);
            let part = view.drawing.pages[view.page_index].parts.last().unwrap();
            assert!(part.items[0].is_straight_text());
        });
    }
}
