//! Where the drawing is saved, and what of it isn't yet: its path and form,
//! the autosave under way, and whether something else changed the file. What
//! a save, an open or a reload changes here is one method each.

use std::path::{Path, PathBuf};

use ecad_core::document;
use ecad_core::file_mark::{self, FileMark};
use ecad_core::{Drawing, ViewState};

/// Where the drawing is saved, and what of it isn't yet.
pub(crate) struct DrawingFile {
    path: Option<PathBuf>,
    /// Changes not yet saved to disk (drives autosave).
    dirty: bool,
    /// Whether the drawing is saved in the text form (for version
    /// control) rather than compressed.
    as_text: bool,
    autosave_scheduled: bool,
    /// Moves on when the file is written or another drawing is shown, so an
    /// autosave got ready before then isn't written after it.
    save_turn: u64,
    /// Whether the user is being asked about changes not saved (`leaving.rs`).
    asked_to_leave: bool,
    /// The file as this window last read or wrote it, and whether something
    /// else has changed it since (`file_watch.rs`).
    mark: Option<FileMark>,
    changed: bool,
    /// The view as last saved, once this window has saved it; until then
    /// it's the drawing's own.
    view_saved: Option<ViewState>,
}

impl DrawingFile {
    /// The file of a drawing just read from `path`, or of one with none.
    pub(crate) fn new(path: Option<PathBuf>) -> Self {
        let mark = path
            .as_ref()
            .and_then(|path| FileMark::read(path).unwrap_or_default());
        // Saved again the way it was.
        let as_text = path.as_ref().is_some_and(document::is_text_file);
        Self {
            path,
            dirty: false,
            as_text,
            autosave_scheduled: false,
            save_turn: 0,
            asked_to_leave: false,
            mark,
            changed: false,
            view_saved: None,
        }
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether there are changes not yet saved.
    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// There's something to save.
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// There's nothing to save, or nothing of the user's to lose.
    pub(crate) fn mark_clean(&mut self) {
        self.dirty = false;
    }

    /// An edit came to nothing: as unsaved as it `was` before it.
    pub(crate) fn nothing_edited(&mut self, was: bool) {
        self.dirty = was;
    }

    pub(crate) fn as_text(&self) -> bool {
        self.as_text
    }

    /// Save in the text form from now on, or compressed.
    pub(crate) fn save_as_text(&mut self, text: bool) {
        self.as_text = text;
    }

    /// The view the file has, if this window has saved it.
    pub(crate) fn view_saved(&self) -> Option<&ViewState> {
        self.view_saved.as_ref()
    }

    /// Another view was put on show: the drawing's own is the one saved.
    pub(crate) fn forget_view(&mut self) {
        self.view_saved = None;
    }

    // MARK: - Another drawing

    /// A drawing read from `path`, marked `mark` before it was, is shown.
    pub(crate) fn opened(&mut self, path: &Path, mark: Option<FileMark>) {
        self.mark = mark;
        self.changed = false;
        // Saved again the way it was.
        self.as_text = document::is_text_file(path);
        self.path = Some(path.to_path_buf());
        self.dirty = false;
    }

    /// A drawing with no file yet is shown.
    pub(crate) fn opened_unsaved(&mut self) {
        self.path = None;
        self.mark = None;
        self.changed = false;
        self.as_text = false;
        self.dirty = true;
    }

    /// The drawing was read again from its own file, marked `mark` before.
    pub(crate) fn reloaded(&mut self, mark: Option<FileMark>) {
        self.as_text = self.path.as_ref().is_some_and(document::is_text_file);
        self.mark = mark;
        self.save_turn += 1;
        self.changed = false;
        self.dirty = false;
    }

    /// Drop the autosave under way, and the view saved: they were another
    /// drawing's.
    pub(crate) fn drop_autosave(&mut self) {
        self.autosave_scheduled = false;
        self.save_turn += 1;
        self.view_saved = None;
    }

    /// The drawing is put aside while a library part is edited, which has no
    /// file here: its path, and whether it has changes not saved.
    pub(crate) fn put_aside(&mut self) -> (Option<PathBuf>, bool) {
        (self.path.take(), std::mem::take(&mut self.dirty))
    }

    /// The drawing [put aside](Self::put_aside) is back.
    pub(crate) fn put_back(&mut self, path: Option<PathBuf>, dirty: bool) {
        self.path = path;
        self.dirty = dirty;
    }

    /// Write `drawing`, which is [put aside](Self::put_aside), to its `path`,
    /// but not over what something else saved there. Whether it was written.
    pub(crate) fn save_put_aside(&mut self, drawing: &Drawing, path: Option<&Path>) -> bool {
        let safe = path.filter(|p| !file_mark::changed(p, self.mark));
        let saved =
            safe.and_then(|path| document::save_drawing_as(drawing, path, self.as_text).ok());
        if saved.is_some() {
            self.mark = saved;
        }
        saved.is_some()
    }

    // MARK: - Saving

    /// The file is about to be written: an autosave got ready before now is
    /// out of date. This save's turn, to ask [`is_turn`](Self::is_turn) with.
    pub(crate) fn begin_save(&mut self) -> u64 {
        self.save_turn += 1;
        self.save_turn
    }

    /// Whether nothing was written, or another drawing shown, since `turn`.
    pub(crate) fn is_turn(&self, turn: u64) -> bool {
        self.save_turn == turn
    }

    /// All of the drawing was written to its file, with `view` in it.
    pub(crate) fn saved(&mut self, mark: FileMark, view: Option<ViewState>) {
        self.mark = Some(mark);
        self.view_saved = view;
        self.dirty = false;
    }

    /// [`Self::saved`], to `path`, which is its file from now on, whatever
    /// was there.
    pub(crate) fn saved_at(&mut self, path: &Path, mark: FileMark, view: Option<ViewState>) {
        self.saved(mark, view);
        self.changed = false;
        self.path = Some(path.to_path_buf());
        self.autosave_scheduled = false;
    }

    /// Whether an autosave should be set going: there's something to save,
    /// somewhere to, and none going already.
    pub(crate) fn wants_autosave(&self) -> bool {
        // Changed outside, it waits until it's said which to keep.
        let waits = self.changed || self.autosave_scheduled;
        // In a browser a new drawing is given a file when it's saved.
        let has_place = self.path.is_some() || cfg!(target_family = "wasm");
        has_place && self.dirty && !waits
    }

    /// An autosave is waiting its time, or being got ready.
    pub(crate) fn autosave_begun(&mut self) {
        self.autosave_scheduled = true;
    }

    /// The autosave's time came, or it's ready to write.
    pub(crate) fn autosave_due(&mut self) {
        self.autosave_scheduled = false;
    }

    // MARK: - Changed by something else

    /// Whether something else changed the file, when it was last looked at.
    pub(crate) fn changed_outside(&self) -> bool {
        self.changed
    }

    /// What to look at for a change: the file, and how it was last known.
    pub(crate) fn to_watch(&self) -> Option<(PathBuf, Option<FileMark>)> {
        Some((self.path.clone()?, self.mark))
    }

    /// The file at `path` was found `changed` from `known`, or not. Nothing
    /// is made of it if this window has saved or opened one meanwhile.
    /// Whether that's news.
    pub(crate) fn looked_at(
        &mut self,
        path: &Path,
        known: Option<FileMark>,
        changed: bool,
    ) -> bool {
        let still = self.path.as_deref() == Some(path) && self.mark == known;
        let news = still && self.changed != changed;
        if news {
            self.changed = changed;
        }
        news
    }

    /// Whether saving to `path` would lose what something else saved there.
    /// Only the window's own file is asked about: for another, Save As has.
    pub(crate) fn would_lose_changes(&mut self, path: &Path) -> bool {
        if self.path.as_deref() != Some(path) {
            return false;
        }
        self.changed = file_mark::changed(path, self.mark);
        self.changed
    }

    // MARK: - Leaving it

    /// Whether the user is being asked what to do with changes not saved.
    pub(crate) fn is_asking(&self) -> bool {
        self.asked_to_leave
    }

    pub(crate) fn begin_asking(&mut self) {
        self.asked_to_leave = true;
    }

    pub(crate) fn end_asking(&mut self) {
        self.asked_to_leave = false;
    }
}

#[cfg(test)]
impl DrawingFile {
    /// Say the drawing's file is at `path`, without reading or writing it.
    pub(crate) fn place_at(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    /// As if something else had changed the file.
    pub(crate) fn pretend_changed(&mut self) {
        self.changed = true;
    }

    /// Whether an autosave is waiting its time, or being got ready.
    pub(crate) fn autosave_going(&self) -> bool {
        self.autosave_scheduled
    }
}
