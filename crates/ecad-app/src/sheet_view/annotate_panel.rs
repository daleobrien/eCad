//! Tools ▸ Annotate Parts…: a card in the inspector previewing how parts
//! would be numbered, before anything changes. **Fill gaps** numbers only the
//! parts with none; **Renumber all** numbers every part afresh by sheet and
//! position. The list shows each change ("R? → R3"); a row shows its part on
//! the sheet. **Apply** makes the changes as one undo; **Cancel** leaves
//! everything as it was.

use super::cards::card;
use super::segmented::{action_button, chooser, Choice};
use super::*;
use ecad_core::annotate::{apply, plan, AnnotateMode};

impl SheetView {
    /// Open the Annotate preview in the inspector.
    pub(crate) fn start_annotate(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.replacing = None;
        self.pin_table = None;
        self.tidying = None;
        self.annotating = Some(AnnotateMode::FillGaps);
        self.show_right = true;
        self.right_tab = RightTab::Details;
        cx.notify();
    }

    /// Make the previewed changes, as one undo, and close the preview.
    fn apply_annotate(&mut self, cx: &mut Context<Self>) {
        let Some(mode) = self.annotating.take() else {
            return;
        };
        let renamings = plan(&self.drawing, mode);
        if !renamings.is_empty() {
            self.push_undo();
            apply(Arc::make_mut(&mut self.drawing), &renamings);
        }
        cx.notify();
    }

    /// The Annotate preview card, while it's open.
    pub(crate) fn annotate_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let mode = self.annotating?;
        let renamings = plan(&self.drawing, mode);
        let modes = vec![
            Choice::text("Fill gaps", AnnotateMode::FillGaps)
                .tip("Number only the parts with no number (R?)"),
            Choice::text("Renumber all", AnnotateMode::Renumber)
                .tip("Number every part afresh, sheet by sheet, in rows from the top"),
        ];
        let switch = chooser(cx, "annotate-mode", modes, mode, |this, mode, _| {
            this.annotating = Some(mode);
        });
        let summary = match renamings.len() {
            0 => "Nothing to change.".to_string(),
            1 => "1 part changes:".to_string(),
            n => format!("{n} parts change:"),
        };
        let several_pages = self.drawing.pages.len() > 1;
        let mut list = div().flex().flex_col().gap(px(1.0));
        for (row, renaming) in renamings.iter().enumerate() {
            let (page, part, at) = (renaming.page, renaming.part, renaming.at);
            let sheet = several_pages
                .then(|| self.drawing.pages.get(page).map(|p| p.name.clone()))
                .flatten();
            list = list.child(
                div()
                    .id(("annotate-row", row))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(4.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .text_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                    .child(
                        div()
                            .w(px(64.0))
                            .text_color(rgb(palette::TEXT_QUIET))
                            .child(renaming.from.clone()),
                    )
                    .child("→")
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(renaming.to.clone()),
                    )
                    .children(sheet.map(|name| {
                        div()
                            .text_xs()
                            .text_color(rgb(palette::TEXT_QUIET))
                            .child(name)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.reveal(page, at, Some(part), cx)
                        }),
                    ),
            );
        }
        let buttons = div()
            .flex()
            .gap(px(6.0))
            .mt(px(4.0))
            .child(action_button(
                cx,
                "annotate-apply",
                "Apply",
                true,
                |this, cx| this.apply_annotate(cx),
            ))
            .child(action_button(
                cx,
                "annotate-cancel",
                "Cancel",
                false,
                |this, cx| {
                    this.annotating = None;
                    cx.notify();
                },
            ));
        Some(
            card()
                .child(div().font_weight(FontWeight::BOLD).child("Annotate Parts"))
                .child(switch)
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(summary),
                )
                .child(list)
                .child(buttons),
        )
    }
}
