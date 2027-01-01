//! The bar along the bottom that says what went wrong (a file that wouldn't
//! save or open), until OK is clicked, or how an import went, for a few
//! seconds. Everything said is logged too.

use super::segmented::action_button;
use super::*;

/// What the bar says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Message {
    pub(super) text: String,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Goes by itself.
    Notice,
    /// Stays until OK is clicked.
    Problem,
    /// The drawing couldn't be saved: goes when it is.
    Unsaved,
}

impl SheetView {
    /// Say how something went, for a few seconds.
    pub(crate) fn notice(&mut self, text: impl Into<String>) {
        self.say(text.into(), Kind::Notice);
    }

    /// Say that something went wrong, until it's read.
    pub(crate) fn problem(&mut self, text: impl Into<String>) {
        self.say(text.into(), Kind::Problem);
    }

    /// Say that the drawing couldn't be saved, until it is.
    pub(crate) fn not_saved(&mut self, path: &Path, error: &anyhow::Error) {
        let text = format!("Could not save {}: {error:#}", path.display());
        self.say(text, Kind::Unsaved);
    }

    /// The drawing was saved after all.
    pub(crate) fn now_saved(&mut self) {
        if self
            .message
            .as_ref()
            .is_some_and(|m| m.kind == Kind::Unsaved)
        {
            self.message = None;
        }
    }

    fn say(&mut self, text: String, kind: Kind) {
        let message = Some(Message { text, kind });
        // Autosave tries again and again: said once.
        if self.message == message {
            return;
        }
        if let Some(message) = &message {
            eprintln!("{}", message.text);
        }
        self.message = message;
        self.message_timed = false;
    }

    /// Take what was said where there was no window, and start a notice's
    /// time. Called as the view is drawn.
    pub(super) fn time_message(&mut self, window: &Window, cx: &mut Context<Self>) {
        if window.is_window_active() || cx.windows().len() == 1 {
            let waiting = crate::problems::take();
            if !waiting.is_empty() {
                let (text, kind) = (waiting.join(". "), Kind::Problem);
                self.message = Some(Message { text, kind });
            }
            // After any problem's been read.
            if self.message.is_none() {
                let notes = crate::problems::take_notes();
                if !notes.is_empty() {
                    self.notice(notes.join(" "));
                }
            }
        }
        let Some(message) = &self.message else {
            return;
        };
        if message.kind != Kind::Notice || self.message_timed {
            return;
        }
        self.message_timed = true;
        let (shown, stays) = (message.clone(), note_fade::stays_for(&message.text));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stays).await;
            this.update(cx, |view, cx| {
                if view.message.as_ref() == Some(&shown) {
                    view.message = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The bar, over the sheet tabs, and over the bar that asks about a file
    /// changed outside when that's there (`lifted`).
    pub(super) fn message_bar(&self, lifted: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let message = self.message.as_ref()?;
        let (back, border) = match message.kind {
            Kind::Notice => (palette::WHITE, palette::WARNING_BORDER),
            _ => (palette::ERROR_BG, palette::ERROR),
        };
        let bar = div()
            .id("message")
            .absolute()
            .bottom(px(BOTTOM_CHROME * if lifted { 2.0 } else { 1.0 }))
            .left(px(0.0))
            .w_full()
            .min_h(px(BOTTOM_CHROME))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(10.0))
            .py(px(4.0))
            .bg(rgb(back))
            .border_t_1()
            .border_color(rgb(border))
            .on_mouse_down(MouseButton::Left, |_e, _w, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .child(message.text.clone()),
            )
            .child(action_button(cx, "message-ok", "OK", false, |this, cx| {
                this.message = None;
                cx.notify();
            }));
        Some(bar.into_any_element())
    }
}

/// `count` of `thing`, as in "1 part" and "3 parts".
pub(super) fn counted(count: usize, thing: &str) -> String {
    match count {
        1 => format!("1 {thing}"),
        n => format!("{n} {thing}s"),
    }
}

/// `said`, then an import's or export's `notes`, as many as can be read.
pub(super) fn with_notes(said: String, notes: &[String]) -> String {
    const SHOWN: usize = 4;
    let mut text = said;
    for note in notes.iter().take(SHOWN) {
        text += ". ";
        text += note.trim_end_matches('.');
    }
    if notes.len() > SHOWN {
        text += &format!(". And {} more", notes.len() - SHOWN);
    }
    text + "."
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn only_a_few_notes_are_said() {
        let notes: Vec<String> = (1..=6).map(|n| format!("note {n}.")).collect();
        assert_eq!(with_notes("Done".into(), &notes[..1]), "Done. note 1.");
        let all = with_notes("Done".into(), &notes);
        assert!(all.ends_with("note 4. And 2 more."), "{all}");
        assert_eq!(counted(1, "part") + &counted(2, "part"), "1 part2 parts");
    }

    #[gpui::test]
    fn a_save_that_fails_is_said_until_one_works(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("ecad_unsaved_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("board.ecad");
        let drawing = Drawing::new_drawing();
        // Its folder isn't there.
        let view = cx.new(|cx| SheetView::new(drawing, "board".into(), Some(path.clone()), cx));
        view.update(cx, |view, cx| {
            view.push_undo();
            view.autosave();
            assert!(view.file.is_dirty());
            let said = view.message.clone().unwrap();
            assert!(said.text.contains("board.ecad"), "{}", said.text);
            assert!(view.message_bar(false, cx).is_some());
            std::fs::create_dir_all(&dir).unwrap();
            view.autosave();
            assert!(!view.file.is_dirty() && view.message.is_none());

            // Another problem isn't taken away by a save.
            view.load_path(&dir.join("gone.ecad"), cx);
            view.push_undo();
            view.autosave();
            assert!(view.message.is_some());
        });
    }
}
