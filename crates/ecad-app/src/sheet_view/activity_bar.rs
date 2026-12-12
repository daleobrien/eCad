//! The activity bar down the window's left edge, and the left panel beside
//! it: one button per activity (see [`crate::activity`]), the chosen one lit,
//! and its body under a title row. Clicking the chosen one again hides or
//! shows the panel. Activities that don't suit the focus are greyed; choosing
//! one hands the focus over.

use super::*;
use crate::activity::{bar_click, switch_for, Activity, BarClick, ALL};
use crate::focus::Focus;

/// The bar button's size.
const BUTTON_W: f32 = 28.0;
const BUTTON_H: f32 = 26.0;

impl SheetView {
    /// Show activity `a` in the left panel, whatever the focus.
    pub(crate) fn open_activity(&mut self, a: Activity) {
        self.activity = a;
        self.show_left = true;
    }

    /// Show the Properties panel (the right one), if it's put away.
    pub(crate) fn show_properties(&mut self) {
        self.show_right = true;
    }

    /// Open `a`, handing the focus to the side it suits first.
    pub(crate) fn show_activity(&mut self, a: Activity, cx: &mut Context<Self>) {
        let has_board = self.board_ref().is_some();
        if let Some(side) = switch_for(a, self.focus(), has_board) {
            if self.focus() != side {
                self.toggle_focus(cx);
            }
        }
        self.open_activity(a);
    }

    /// A click on `a`'s button in the bar.
    fn choose_activity(&mut self, a: Activity, cx: &mut Context<Self>) {
        let has_board = self.board_ref().is_some();
        match bar_click(a, self.activity, self.focus(), has_board) {
            BarClick::TogglePanel => {
                self.show_left = !self.show_left;
                self.fits = true;
            }
            BarClick::Open => self.open_activity(a),
            BarClick::OpenOn(_) => self.show_activity(a, cx),
        }
        cx.notify();
    }

    /// The bar: a button for each activity, with a count where one helps
    /// (Design Check's errors, the connections left to route).
    pub(crate) fn activity_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let report = self.check_report();
        let focus = self.focus();
        let has_board = self.board_ref().is_some();
        let mut column = div()
            .id("ecad-activity-bar")
            .absolute()
            .top(px(TOOLBAR_HEIGHT))
            .bottom(px(BOTTOM_CHROME))
            .left(px(0.0))
            .w(px(ACTIVITY_BAR_WIDTH))
            .bg(rgb(palette::PANEL_BG))
            .border_r_1()
            .border_color(rgb(palette::BORDER))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.0))
            .py(px(6.0))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {});
        for &a in ALL {
            // A board's activities with no board still open, to say so.
            let live = a.suits(focus) || (a.suits(Focus::Board) && !has_board);
            let lit = self.show_left && self.activity == a;
            let badge = match a {
                Activity::Check => report.errors(),
                Activity::Route => report.unrouted,
                _ => 0,
            };
            let ink = if lit {
                palette::ACCENT
            } else if live {
                palette::TEXT_QUIET
            } else {
                palette::BORDER
            };
            let tip = if live {
                a.name().to_string()
            } else {
                format!("{} (on the {})", a.name(), side_name(a))
            };
            let mut button = div()
                .id(("activity", a as usize))
                .relative()
                .flex_none()
                .w(px(BUTTON_W))
                .min_h(px(BUTTON_H))
                .py(px(3.0))
                .rounded(px(6.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ink))
                .cursor_pointer()
                .tooltip(move |_window, cx| {
                    let text = tip.clone();
                    cx.new(move |_cx| TextTooltip { text: text.into() }).into()
                })
                .child(a.short())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.choose_activity(a, cx)
                    }),
                );
            if lit {
                button = button.bg(rgb(palette::ACTIVE_BG));
            } else {
                button = button.hover(|style| style.bg(rgb(palette::HOVER_BG)));
            }
            if badge > 0 {
                button = button.child(badge_dot(badge, a == Activity::Check));
            }
            column = column.child(button);
        }
        column.into_any_element()
    }

    /// The left panel: the chosen activity's title row, and its body.
    pub(crate) fn left_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.show_left {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let a = self.activity;
        // The library keeps its own header and scrolling rows; the rest
        // scroll as one.
        let body = if a == Activity::Library {
            self.library_body(cx)
        } else {
            let body = self.activity_body(a, cx);
            div()
                .id("ecad-left-body")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .p(px(8.0))
                .child(body)
                .into_any_element()
        };
        div()
            .id("ecad-left-panel")
            .absolute()
            .top(px(TOOLBAR_HEIGHT))
            .bottom(px(BOTTOM_CHROME))
            .left(px(ACTIVITY_BAR_WIDTH))
            .w(px(LEFT_PANEL_WIDTH))
            .bg(rgb(palette::PANEL_BG))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(title_row(a))
            .child(body)
            .into_any_element()
    }
}

/// The side an activity that doesn't suit the focus is on.
fn side_name(a: Activity) -> &'static str {
    if a.suits(Focus::Board) {
        "board"
    } else {
        "schematic"
    }
}

/// A small count under a bar button's label, so it never covers the
/// next button.
fn badge_dot(n: usize, alarming: bool) -> Div {
    let fill = if alarming {
        palette::ERROR
    } else {
        palette::ACCENT
    };
    let text = if n > 99 {
        "99+".to_string()
    } else {
        n.to_string()
    };
    div()
        .min_w(px(12.0))
        .h(px(12.0))
        .px(px(3.0))
        .rounded(px(6.0))
        .bg(rgb(fill))
        .text_color(rgb(palette::WHITE))
        .text_size(px(9.0))
        .flex()
        .items_center()
        .justify_center()
        .child(text)
}

/// `:: NAME [-][^]`: the buttons are drawn, but do nothing until palettes
/// can roll up and float (U4).
fn title_row(a: Activity) -> Div {
    let inert = |id: &'static str, label: &'static str, tip: &'static str| {
        div()
            .id(id)
            .flex_none()
            .w(px(20.0))
            .h(px(18.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(rgb(palette::BORDER))
            .child(label)
            .tooltip(move |_window, cx| cx.new(|_cx| TextTooltip { text: tip.into() }).into())
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .h(px(26.0))
        .border_b_1()
        .border_color(rgb(palette::BORDER_PANEL))
        .child(
            div()
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(palette::TEXT_QUIET))
                .child(format!(":: {}", a.name().to_uppercase())),
        )
        .child(inert("activity-roll", "–", "Roll up (coming)"))
        .child(inert("activity-float", "↑", "Float (coming)"))
}
