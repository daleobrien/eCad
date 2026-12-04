//! Edit ▸ Find and Replace…: a card in the inspector listing what replacing
//! one text with another would change, across part values, references and
//! net names (each can be left out), before anything changes. The list
//! follows the typing; a row shows its part. **Replace All** makes the
//! changes as one undo; **Cancel** leaves everything as it was.

use super::cards::card;
use super::segmented::{action_button, toggles, Choice};
use super::*;
use ecad_core::replace::{apply, plan, Changed, ReplaceOptions};

/// What Find and Replace is set to.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReplaceSettings {
    find: String,
    with: String,
    options: ReplaceOptions,
}

/// The switches under the two texts.
#[derive(Copy, Clone)]
enum Switch {
    Values,
    References,
    Nets,
    MatchCase,
    Whole,
}

impl SheetView {
    /// Open Find and Replace in the inspector, typing what to find.
    pub(crate) fn start_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_typing(window);
        self.commit_edit(cx);
        self.annotating = None;
        self.pin_table = None;
        self.replacing = Some(ReplaceSettings::default());
        self.show_right = true;
        self.right_tab = RightTab::Details;
        self.start_replace_edit(ReplaceText::Find, cx);
        self.caret_on = true;
        self.update_caret_blink(cx);
    }

    fn start_replace_edit(&mut self, which: ReplaceText, cx: &mut Context<Self>) {
        let text = self.replace_text(which);
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::Replace(which),
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// Keep what was typed for `which` (a setting: no undo).
    pub(crate) fn commit_replace_text(&mut self, which: ReplaceText, text: String) {
        if let Some(settings) = self.replacing.as_mut() {
            match which {
                ReplaceText::Find => settings.find = text,
                ReplaceText::With => settings.with = text,
            }
        }
    }

    /// The text to find or to put in its place, as it is being typed.
    fn replace_text(&self, which: ReplaceText) -> String {
        if let Some(edit) = self
            .editing
            .as_ref()
            .filter(|e| e.target == EditTarget::Replace(which))
        {
            return edit.buffer.text().to_string();
        }
        let Some(settings) = self.replacing.as_ref() else {
            return String::new();
        };
        match which {
            ReplaceText::Find => settings.find.clone(),
            ReplaceText::With => settings.with.clone(),
        }
    }

    fn flip_switch(&mut self, switch: Switch) {
        let Some(settings) = self.replacing.as_mut() else {
            return;
        };
        let o = &mut settings.options;
        let flag = match switch {
            Switch::Values => &mut o.values,
            Switch::References => &mut o.references,
            Switch::Nets => &mut o.nets,
            Switch::MatchCase => &mut o.match_case,
            Switch::Whole => &mut o.whole,
        };
        *flag = !*flag;
    }

    /// Make the listed changes, as one undo, and close the card.
    fn apply_replace(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let Some(settings) = self.replacing.take() else {
            return;
        };
        let changes = plan(
            &self.drawing,
            &settings.find,
            &settings.with,
            settings.options,
        );
        if !changes.is_empty() {
            self.push_undo();
            apply(Arc::make_mut(&mut self.drawing), &changes);
        }
        cx.notify();
    }

    /// A labelled box for the text to find, or to put in its place.
    fn replace_row(
        &self,
        label: &'static str,
        which: ReplaceText,
        text: String,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = match which {
            ReplaceText::Find => "replace-find",
            ReplaceText::With => "replace-with",
        };
        let start =
            move |this: &mut Self, cx: &mut Context<Self>| this.start_replace_edit(which, cx);
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(76.0)).flex_none().text_sm().child(label))
            .child(
                self.edit_box(id, EditTarget::Replace(which), text, cx, start)
                    .flex_1(),
            )
    }

    /// The Find and Replace card, while it's open.
    pub(crate) fn replace_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let options = self.replacing.as_ref()?.options;
        let find = self.replace_text(ReplaceText::Find);
        let with = self.replace_text(ReplaceText::With);
        let changes = plan(&self.drawing, &find, &with, options);
        let find_row = self.replace_row("Find", ReplaceText::Find, find.clone(), cx);
        let with_row = self.replace_row("Replace with", ReplaceText::With, with, cx);
        let within = toggles(
            cx,
            "replace-in",
            vec![
                (
                    Choice::text("Values", Switch::Values).tip("Part values, such as 10k"),
                    options.values,
                ),
                (
                    Choice::text("References", Switch::References).tip("R1, U3 and so on"),
                    options.references,
                ),
                (
                    Choice::text("Nets", Switch::Nets).tip("Net labels, on every sheet"),
                    options.nets,
                ),
            ],
            |this, switch, _cx| this.flip_switch(switch),
        );
        let how = toggles(
            cx,
            "replace-how",
            vec![
                (
                    Choice::text("Match case", Switch::MatchCase)
                        .tip("Only where upper and lower case match too"),
                    options.match_case,
                ),
                (
                    Choice::text("Whole field", Switch::Whole)
                        .tip("Only where the text is all of the field"),
                    options.whole,
                ),
            ],
            |this, switch, _cx| this.flip_switch(switch),
        );
        let summary = match (find.is_empty(), changes.len()) {
            (true, _) => "Type what to find.".to_string(),
            (false, 0) => "Nothing to change.".to_string(),
            (false, 1) => "1 change:".to_string(),
            (false, n) => format!("{n} changes:"),
        };
        let several_pages = self.drawing.pages.len() > 1;
        let mut list = div().flex().flex_col().gap(px(1.0));
        for (row, change) in changes.iter().enumerate() {
            let (page, part, at) = (change.page, change.part, change.at);
            let kind = match change.changed {
                Changed::Value => "value",
                Changed::Reference => "ref",
                Changed::Net { .. } => "net",
            };
            let sheet = several_pages
                .then(|| self.drawing.pages.get(page).map(|p| p.name.clone()))
                .flatten();
            list = list.child(
                div()
                    .id(("replace-row", row))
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
                            .w(px(34.0))
                            .flex_none()
                            .text_xs()
                            .text_color(rgb(palette::TEXT_SUBTLE))
                            .child(kind),
                    )
                    .child(
                        div()
                            .min_w(px(0.0))
                            .truncate()
                            .text_color(rgb(palette::TEXT_QUIET))
                            .child(change.from.clone()),
                    )
                    .child("→")
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(change.to.clone()),
                    )
                    .children(sheet.map(|name| {
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(rgb(palette::TEXT_QUIET))
                            .child(name)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            // Keep what's being typed before showing the part.
                            this.commit_edit(cx);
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
                "replace-apply",
                "Replace All",
                true,
                |this, cx| this.apply_replace(cx),
            ))
            .child(action_button(
                cx,
                "replace-cancel",
                "Cancel",
                false,
                |this, cx| {
                    this.editing = None;
                    this.replacing = None;
                    cx.notify();
                },
            ));
        Some(
            card()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child("Find and Replace"),
                )
                .child(find_row)
                .child(with_row)
                .child(within)
                .child(how)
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
