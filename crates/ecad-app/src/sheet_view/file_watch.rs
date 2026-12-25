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
            let Ok(asked) = this.update(cx, |view, _| (view.file.path.clone(), view.file.mark))
            else {
                return;
            };
            let (Some(path), known) = asked else {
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

    /// The file at `path` was found `changed` from `known`, or not. Nothing
    /// is made of it if this window has saved or opened one meanwhile.
    fn file_looked_at(
        &mut self,
        path: &Path,
        known: Option<FileMark>,
        changed: bool,
        cx: &mut Context<Self>,
    ) {
        let still = self.file.path.as_deref() == Some(path) && self.file.mark == known;
        if still && self.file.changed != changed {
            self.file.changed = changed;
            cx.notify();
        }
    }

    /// Whether saving to `path` would lose what something else saved there.
    /// Only the window's own file is asked about: for another, Save As has.
    pub(crate) fn would_lose_changes(&mut self, path: &Path) -> bool {
        if self.file.path.as_deref() != Some(path) {
            return false;
        }
        self.file.changed = file_mark::changed(path, self.file.mark);
        self.file.changed
    }

    /// **Reload**: show the file as it is now, as one undo step, so what was
    /// here can be gone back to.
    pub(crate) fn reload_file(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.file.path.clone() else {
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
        self.dismiss_suggestions();
        self.stop_routing();
        self.push_undo();
        self.drawing = Arc::new(drawing);
        self.after_history();
        self.pcb.selection.clear();
        self.file.as_text = ecad_core::document::is_text_file(&path);
        self.file.mark = mark;
        self.file.save_turn += 1;
        self.file.changed = false;
        self.file.dirty = false;
        cx.notify();
    }

    /// **Keep Mine**: write this drawing over the file.
    pub(crate) fn keep_mine(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.file.path.clone() {
            self.write_over(&path);
        }
        cx.notify();
    }

    /// The bar that asks which to keep, over the sheet tabs.
    pub(crate) fn file_changed_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // With a library part being edited, your drawing is put aside.
        if !self.file.changed || self.file.path.is_none() {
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
