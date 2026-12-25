//! Leaving a drawing: showing another in its window, closing the window or
//! quitting. What has a file is saved first. What can't be saved that way (a
//! new drawing, a library part being edited, a file something else changed)
//! is asked about: save it, leave it, or stay.

#[cfg(test)]
mod tests;

use super::*;
use crate::file_dialogs;

/// What the question's buttons do, in order.
const SAVE: usize = 0;
const LEAVE: usize = 1;

impl SheetView {
    /// Do `next`, which shows another drawing here, once this one is saved
    /// or the user says to leave it.
    pub(crate) fn once_saved(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let Some(answer) = self.leave(window, cx) else {
            return next(self, cx);
        };
        cx.spawn(async move |this, cx| {
            if answer.await {
                this.update(cx, next).ok();
            }
        })
        .detach();
    }

    /// Whether the window may close now. If not, the user is asked, and it
    /// closes when they've said it can.
    pub(crate) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(answer) = self.leave(window, cx) else {
            return true;
        };
        cx.spawn_in(window, async move |_, cx| {
            if answer.await {
                cx.update(|window, _| window.remove_window()).ok();
            }
        })
        .detach();
        false
    }

    /// Get ready to leave this drawing. `None` when all is saved, else the
    /// user is asked: true when they say it can go.
    pub(crate) fn leave(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<bool>> {
        // One question at a time.
        if self.file.asked_to_leave {
            return Some(Task::ready(false));
        }
        if self.all_saved(cx) {
            return None;
        }
        self.file.asked_to_leave = true;
        Some(cx.spawn_in(window, async move |this, cx| {
            let gone = Self::ask_to_leave(&this, cx).await.unwrap_or(false);
            this.update(cx, |view, _| view.file.asked_to_leave = false)
                .ok();
            gone
        }))
    }

    /// Save what has a file. Whether that's everything.
    pub(crate) fn all_saved(&mut self, cx: &mut Context<Self>) -> bool {
        self.commit_edit(cx);
        self.settle_now();
        if let Some(edit) = &self.library_edit {
            if self.file.dirty {
                return false;
            }
            if !edit.dirty {
                return true;
            }
            // The drawing put aside has changes: back to it.
            self.end_library_edit(cx);
        }
        self.autosave_changes(cx);
        !self.file.dirty
    }

    /// Ask what to do with each thing not saved: a library part being
    /// edited, then the drawing it was put aside for.
    async fn ask_to_leave(
        this: &WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
    ) -> anyhow::Result<bool> {
        loop {
            let answer = this.update_in(cx, |view, window, cx| {
                let save = match (&view.library_edit, &view.file.path) {
                    (Some(_), _) => "Save",
                    (None, None) => "Save…",
                    (None, Some(_)) => "Save As…",
                };
                window.prompt(
                    PromptLevel::Warning,
                    &format!("Save the changes to “{}”?", view.display_name),
                    Some("They're lost if you don't."),
                    &[save, "Don't Save", "Cancel"],
                    cx,
                )
            })?;
            let answer = answer.await.unwrap_or(usize::MAX);
            if answer != SAVE && answer != LEAVE {
                return Ok(false);
            }
            let editing = this.update(cx, |view, _| view.library_edit.is_some())?;
            if editing {
                let stay = this.update(cx, |view, cx| {
                    if answer == SAVE {
                        view.save_library_edit(cx);
                        if view.file.dirty {
                            return true;
                        }
                    }
                    view.end_library_edit(cx);
                    false
                })?;
                if stay {
                    return Ok(false);
                }
                if this.update(cx, |view, cx| view.all_saved(cx))? {
                    return Ok(true);
                }
                continue;
            }
            if answer == LEAVE {
                return Ok(true);
            }
            let path = this.update(cx, |view, cx| view.ask_where(cx))?;
            let Some(path) = path.await else {
                return Ok(false);
            };
            return this.update(cx, |view, cx| view.save_there(&path, cx));
        }
    }

    /// Ask where to save the drawing.
    pub(crate) fn ask_where(
        &self,
        cx: &mut Context<Self>,
    ) -> impl std::future::Future<Output = Option<PathBuf>> {
        let folder = file_dialogs::folder_of(self.file.path.as_deref());
        file_dialogs::save_as(&folder, &format!("{}.ecad", self.display_name), cx)
    }

    /// Save to `path`, picked in the dialog, which has asked about replacing
    /// a file. Whether it was saved.
    pub(crate) fn save_there(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let saved = self.write_over(path);
        if saved {
            files::give_copy(path);
            crate::refresh_menus(cx);
        }
        cx.notify();
        saved
    }
}

/// Quit, once every window's drawing is saved or left.
pub(crate) fn quit(cx: &mut App) {
    cx.spawn(async move |cx| {
        for handle in cx.update(|cx| cx.windows()) {
            let Some(handle) = handle.downcast::<SheetView>() else {
                continue;
            };
            let asked = handle.update(cx, |view, window, cx| {
                let asked = view.leave(window, cx);
                if asked.is_some() {
                    window.activate_window();
                }
                asked
            });
            // A window closed meanwhile has nothing left to ask.
            if let Ok(Some(answer)) = asked {
                if !answer.await {
                    return;
                }
            }
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}
