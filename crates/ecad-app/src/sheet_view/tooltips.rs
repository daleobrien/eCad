//! Small tooltip views shared by the sheet's panels and library.

use super::*;

pub(crate) struct IconTooltip {
    pub(super) text: &'static str,
}

/// A tooltip whose text is worked out when shown (a file's path, say).
pub(crate) struct TextTooltip {
    pub(crate) text: SharedString,
}

impl Render for TextTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(crate::fonts::SANS)
            .px(px(6.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(rgb(palette::TOOLTIP_BG))
            .text_color(rgb(palette::WHITE))
            .text_sm()
            .child(self.text.clone())
    }
}

impl Render for IconTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(crate::fonts::SANS)
            .px(px(6.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(rgb(palette::TOOLTIP_BG))
            .text_color(rgb(palette::WHITE))
            .text_sm()
            .child(self.text)
    }
}
