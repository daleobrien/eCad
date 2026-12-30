//! A question asked in the window, where the system has no dialog for it: in
//! a browser, and on Linux. GPUI has one of its own, but it's set in the
//! system's font, which a browser hasn't got.

use gpui::prelude::*;
use gpui::*;

use crate::settings::palette;

/// Ask GPUI's questions with ours, where it would draw its own.
pub(crate) fn set_up(cx: &mut App) {
    if cfg!(any(target_os = "macos", windows)) {
        return;
    }
    ask_with_ours(cx);
}

fn ask_with_ours(cx: &mut App) {
    cx.set_prompt_builder(|_, message, detail, answers, handle, window, cx| {
        let question = cx.new(|cx| Question {
            message: message.to_string().into(),
            detail: detail.map(|detail| detail.to_string().into()),
            answers: answers.iter().map(|a| a.label().clone()).collect(),
            focus: cx.focus_handle(),
        });
        handle.with_view(question, window, cx)
    });
}

struct Question {
    message: SharedString,
    detail: Option<SharedString>,
    answers: Vec<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<PromptResponse> for Question {}

impl Focusable for Question {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let answers = self.answers.iter().enumerate().map(|(index, answer)| {
            div()
                .id(index)
                .px(px(12.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(opaque_grey(0.2, 0.3))
                .cursor_pointer()
                .hover(|style| style.bg(opaque_grey(0.5, 0.1)))
                .child(answer.clone())
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(PromptResponse(index));
                    cx.stop_propagation();
                }))
        });
        div()
            .size_full()
            // The drawing under it isn't to be pressed.
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .font_family(crate::fonts::SANS)
            .text_sm()
            .bg(opaque_grey(0.5, 0.6))
            .track_focus(&self.focus)
            .child(
                div()
                    .w(px(320.0))
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .rounded(px(10.0))
                    .bg(rgb(palette::WHITE))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.message.clone()),
                    )
                    .children(self.detail.clone().map(|detail| div().child(detail)))
                    .child(div().flex().justify_end().gap(px(8.0)).children(answers)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::ask_with_ours;
    use gpui::prelude::*;
    use gpui::{
        div, point, px, Context, Modifiers, MouseButton, PromptLevel, TestAppContext,
        VisualTestContext, Window,
    };

    /// What's under the question: it counts the presses that reach it.
    struct Under(usize);

    impl Render for Under {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.0 += 1))
        }
    }

    #[gpui::test]
    fn a_press_stops_at_the_question(cx: &mut TestAppContext) {
        cx.update(ask_with_ours);
        let (under, cx) = cx.add_window_view(|_, _| Under(0));
        let press = |cx: &mut VisualTestContext| {
            let size = cx.update(|window, _| window.viewport_size());
            // On the question, and beside it.
            for at in [
                point(size.width / 2.0, size.height / 2.0),
                point(px(5.0), px(5.0)),
            ] {
                cx.simulate_click(at, Modifiers::default());
            }
            under.read_with(cx, |under, _| under.0)
        };
        assert_eq!(press(cx), 2);

        let _answer = cx.update(|window, cx| {
            window.prompt(PromptLevel::Warning, "Sure?", None, &["Yes", "No"], cx)
        });
        cx.run_until_parked();
        assert_eq!(press(cx), 2);
    }
}
