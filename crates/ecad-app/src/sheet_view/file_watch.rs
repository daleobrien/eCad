//! Noticing that the drawing's file was changed by something else while
//! it's open: Claude or a script through `ecad-server`, another window, a
//! version control checkout. Nothing is then written over it. Autosave
//! waits, and a bar along the bottom asks: **Reload** shows the file as it
//! is now (undo goes back to yours), **Keep Mine** writes this drawing over
//! it. The file is looked at every couple of seconds, and before each save.

#[cfg(test)]
mod tests;

use ecad_core::file_mark::{self, FileMark};

use super::segmented::action_button;
use super::*;

/// How often the file is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(2);

impl SheetView {
    /// Look at the file now and then, for as long as the window is open.
    pub(crate) fn watch_file(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            let Ok(asked) = this.update(cx, |view, _| view.file.to_watch()) else {
                return;
            };
            let Some((path, known)) = asked else {
                continue;
            };
            // Off the window's thread: the file may be on a slow disk.
            let read = path.clone();
            let changed = cx
                .background_executor()
                .spawn(async move { file_mark::changed(read, known) })
                .await;
            let told = this.update(cx, |view, cx| {
                view.file_looked_at(&path, known, changed, cx)
            });
            if told.is_err() {
                return;
            }
        })
        .detach();
    }

    /// The file at `path` was found `changed` from `known`, or not.
    fn file_looked_at(
        &mut self,
        path: &Path,
        known: Option<FileMark>,
        changed: bool,
        cx: &mut Context<Self>,
    ) {
        if self.file.looked_at(path, known, changed) {
            cx.notify();
        }
    }

    /// **Reload**: show the file as it is now, as one undo step, so what was
    /// here can be gone back to.
    pub(crate) fn reload_file(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.file.path().map(Path::to_path_buf) else {
            return;
        };
        let mark = FileMark::read(&path).unwrap_or_default();
        let drawing = match ecad_core::document::load_drawing(&path) {
            Ok(drawing) => drawing,
            Err(error) => {
                self.problem(format!("Could not open {}: {error:#}", path.display()));
                cx.notify();
                return;
            }
        };
        // Routes still settling are part of what undo goes back to.
        self.settle_now();
        self.routing.dismiss_suggestions();
        self.routing.stop();
        self.push_undo();
        self.drawing = Arc::new(drawing);
        self.after_history();
        self.pcb.deselect();
        self.file.reloaded(mark);
        cx.notify();
    }

    /// **Keep Mine**: write this drawing over the file.
    pub(crate) fn keep_mine(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.file.path().map(Path::to_path_buf) {
            self.write_over(&path);
        }
        cx.notify();
    }

    /// The bar that asks which to keep, over the sheet tabs.
    pub(crate) fn file_changed_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // With a library part being edited, your drawing is put aside.
        if !self.file.changed_outside() || self.file.path().is_none() {
            return None;
        }
        let message = format!(
            "{} was changed outside this window. Autosave is paused.",
            self.display_name
        );
        Some(
            div()
                .absolute()
                .bottom(px(BOTTOM_CHROME))
                .left(px(0.0))
                .w_full()
                .h(px(BOTTOM_CHROME))
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .bg(rgb(palette::WARNING_BG))
                .border_t_1()
                .border_color(rgb(palette::WARNING_BORDER))
                .on_mouse_down(MouseButton::Left, |_e, _w, _c| {})
                .child(div().flex_1().text_sm().child(message))
                .child(action_button(
                    cx,
                    "file-reload",
                    "Reload",
                    true,
                    |this, cx| this.reload_file(cx),
                ))
                .child(action_button(
                    cx,
                    "file-keep-mine",
                    "Keep Mine",
                    false,
                    |this, cx| this.keep_mine(cx),
                ))
                .into_any_element(),
        )
    }
}
