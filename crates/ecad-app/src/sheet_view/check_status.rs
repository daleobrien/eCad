//! The status light at the right of the toolbar: Design Check's findings in
//! a few words ("All good", "7 to route · 2 warnings"), green, amber or red,
//! kept up to date as you work. Clicking it opens the Check activity.

use super::*;

impl SheetView {
    pub(crate) fn check_status(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let report = self.check_report();
        let (ink, back) = if report.errors() > 0 {
            (palette::ERROR, palette::ERROR_BG)
        } else if report.warnings() > 0 || report.unrouted > 0 {
            (palette::WARNING, palette::WARNING_BG)
        } else {
            (palette::SUCCESS, palette::SUCCESS_BG)
        };
        div()
            .id("check-status")
            .ml_auto()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(2.0))
            .rounded(px(12.0))
            .bg(rgb(back))
            .text_xs()
            .text_color(rgb(ink))
            .cursor_pointer()
            .child(div().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(rgb(ink)))
            .child(report.status())
            .tooltip(|_window, cx| {
                cx.new(|_cx| TextTooltip {
                    text: "Design Check, as you work: click for the list".into(),
                })
                .into()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                    this.open_activity(Activity::Check);
                    cx.notify();
                }),
            )
    }
}
