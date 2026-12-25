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
