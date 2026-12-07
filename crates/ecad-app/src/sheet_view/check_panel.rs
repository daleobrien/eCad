//! The Check tab: Design Check's problems, worst first, each with why it
//! matters and links to show it, fix it (where there's an obvious fix) and
//! waive it with a reason. Connections still to route are one line that
//! opens the board's Connections card. Waived problems fold away at the
//! bottom with their reasons. See [`ecad_core::checks`] and `live_check`.

use super::rules_panel::quiet;
use super::*;
use ecad_core::checks::{Issue, Report};

impl SheetView {
    pub(crate) fn check_panel(&mut self, cx: &mut Context<Self>, report: &Report) -> AnyElement {
        if !self.show_right || self.right_tab != RightTab::Check {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        }
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(8.0))
            .child(div().font_weight(FontWeight::BOLD).child("Check Design"))
            .child(div().text_sm().child(report.status()));
        if report.unrouted > 0 {
            let line = match report.unrouted {
                1 => "1 connection to route".to_string(),
                n => format!("{n} connections to route"),
            };
            content = content.child(div().flex().gap(px(6.0)).text_sm().child(line).child(
                link("check-connections", "Show connections").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                        this.show_inspector_tab(RightTab::Board);
                        this.board_selection.clear();
                        this.connections_open = true;
                        cx.notify();
                    }),
                ),
            ));
        }
        for (row, issue) in report.open.iter().enumerate() {
            content = content.child(self.issue_row(row, issue, cx));
        }
        if !report.waived.is_empty() {
            content = content.child(self.waived_rows(report, cx));
        }
        div()
            .id("ecad-check")
            .absolute()
            .top(px(INSPECTOR_TOP))
            .bottom(px(34.0))
            .right(px(0.0))
            .w(px(INSPECTOR_WIDTH))
            .bg(rgb(palette::PANEL_BG))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(content)
            .into_any_element()
    }

    /// A problem: what's wrong, why it matters, then Show, its fix and
    /// Waive. Waiving opens a box for the reason.
    fn issue_row(&self, row: usize, issue: &Issue, cx: &mut Context<Self>) -> Stateful<Div> {
        let colour = if issue.is_error() {
            palette::ERROR
        } else {
            palette::WARNING
        };
        let place = issue.place.clone();
        let message = div()
            .flex()
            .items_start()
            .gap(px(6.0))
            .cursor_pointer()
            .child(
                div()
                    .flex_none()
                    .mt(px(5.0))
                    .w(px(8.0))
                    .h(px(8.0))
                    .rounded(px(4.0))
                    .bg(rgb(colour)),
            )
            .child(div().flex_1().text_sm().child(issue.message.clone()))
            .on_mouse_down(MouseButton::Left, {
                let (key, fix) = (issue.key.clone(), issue.fix.clone());
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.show_issue(&place, &key, fix.as_ref(), cx)
                })
            });
        let mut links = div().flex().flex_wrap().gap(px(10.0)).pl(px(14.0));
        let place = issue.place.clone();
        let (key, fix) = (issue.key.clone(), issue.fix.clone());
        links = links.child(link(("check-show", row), "Show").on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                this.show_issue(&place, &key, fix.as_ref(), cx)
            }),
        ));
        if let Some(fix) = issue.fix.clone() {
            links = links.child(link(("check-fix", row), fix.label()).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.apply_fix(&fix, cx)
                }),
            ));
        }
        let key = issue.key.clone();
        links = links.child(link(("check-waive", row), "Waive…").on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                this.start_waive(key.clone(), cx)
            }),
        ));
        let mut block = div()
            .id(("check-issue", row))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pb(px(6.0))
            .border_b_1()
            .border_color(rgb(palette::BORDER_CARD))
            .child(message)
            .child(
                div()
                    .pl(px(14.0))
                    .child(quiet(issue.rule.why().to_string())),
            )
            .child(links);
        if self
            .offered_fix
            .as_ref()
            .is_some_and(|(key, _)| *key == issue.key)
        {
            block = block.child(div().pl(px(14.0)).child(quiet(
                "Shown on the sheet: Return adds it, Esc leaves it.".to_string(),
            )));
        }
        if self.waiving.as_deref() == Some(issue.key.as_str())
            && self
                .editing
                .as_ref()
                .is_some_and(|e| e.target == EditTarget::Waiver)
        {
            block = block.child(
                div()
                    .pl(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(quiet("Why it's fine (Return to waive):".into()))
                    .child(self.edit_box(
                        "check-reason",
                        EditTarget::Waiver,
                        String::new(),
                        cx,
                        |_this, _cx| {},
                    )),
            );
        }
        block
    }

    /// The waived problems, folded away at first, each with its reason and
    /// a link to take the waiver off.
    fn waived_rows(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let open = self.check_waived_open;
        let marker = if open { "▾" } else { "▸" };
        let mut rows = div().flex().flex_col().gap(px(4.0)).mt(px(4.0)).child(
            div()
                .id("check-waived")
                .text_sm()
                .text_color(rgb(palette::TEXT_QUIET))
                .cursor_pointer()
                .child(format!("{marker} Waived ({})", report.waived.len()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                        this.check_waived_open = !this.check_waived_open;
                        cx.notify();
                    }),
                ),
        );
        if !open {
            return rows;
        }
        for (row, (issue, reason)) in report.waived.iter().enumerate() {
            let key = issue.key.clone();
            let place = issue.place.clone();
            rows = rows.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pl(px(14.0))
                    .child(
                        div()
                            .id(("check-waived-issue", row))
                            .text_sm()
                            .text_color(rgb(palette::TEXT_QUIET))
                            .cursor_pointer()
                            .child(issue.message.clone())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                    this.reveal_issue(&place, cx)
                                }),
                            ),
                    )
                    .child(quiet(format!("“{reason}”")))
                    .child(
                        link(("check-unwaive", row), "Take the waiver off").on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                this.unwaive(&key, cx)
                            }),
                        ),
                    ),
            );
        }
        rows
    }
}

/// A small blue link.
fn link(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .text_xs()
        .text_color(rgb(palette::ACCENT))
        .cursor_pointer()
        .child(label.into())
}
