//! The row of tabs along the top of the inspector, choosing what it shows:
//! details (of the selection, or of the sheet and its title block), the
//! design check or the board.

use super::toolbar::icon_canvas;
use super::*;

/// Height of the tab row.
pub(crate) const TABS_HEIGHT: f32 = 36.0;

const TABS: [(RightTab, Icon); 3] = [
    (RightTab::Details, Icon::Details),
    (RightTab::Check, Icon::Check),
    (RightTab::Board, Icon::Board),
];

impl SheetView {
    /// Open the inspector (if it is closed) on `tab`. The sheet keeps its
    /// zoom and position rather than refitting, so nothing jumps.
    pub(crate) fn show_inspector_tab(&mut self, tab: RightTab) {
        self.show_right = true;
        self.right_tab = tab;
    }

    pub(crate) fn inspector_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_right {
            return div().into_any_element();
        }
        let mut bar = div()
            .absolute()
            .top(px(TOOLBAR_HEIGHT))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .h(px(TABS_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .bg(rgb(0xf6f6f6))
            .border_l_1()
            .border_b_1()
            .border_color(rgb(0xdedede))
            .occlude();
        for (tab, icon) in TABS {
            let active = self.right_tab == tab;
            let mut button = div()
                .id(icon.label())
                .w(px(44.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .hover(|style| style.bg(rgb(0xebebeb)))
                .tooltip(move |_window, cx| cx.new(|_cx| IconTooltip { text: icon.label() }).into())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.right_tab = tab;
                        cx.notify();
                    }),
                )
                .child(icon_canvas(icon, if active { 0x0a64e6 } else { 0x1d1d1f }));
            if active {
                button = button.bg(rgb(0xe3ecff));
            }
            bar = bar.child(button);
        }
        bar.into_any_element()
    }
}
