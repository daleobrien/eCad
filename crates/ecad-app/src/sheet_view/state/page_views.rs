//! Each sheet's zoom and pan as it was last left, and the whole view as it
//! was last looked at, to tell when it has changed and is worth saving.

use ecad_core::{PageView, ViewState};

/// Each sheet's last zoom and pan, and the view last looked at.
#[derive(Default)]
pub(crate) struct PageViews {
    /// By sheet index; the shown sheet's is the live view, written back
    /// here when switching away. Sheets past the end have none yet.
    sheets: Vec<PageView>,
    /// The view as last looked at; none for a drawing just shown.
    seen: Option<ViewState>,
}

impl PageViews {
    /// Sheet `index`'s, or one fitted to the window if it has none yet.
    pub(crate) fn of(&self, index: usize) -> PageView {
        self.sheets.get(index).copied().unwrap_or_default()
    }

    /// All of `count` sheets', with sheet `index` at `shown`, to save.
    pub(crate) fn with_shown(&self, count: usize, index: usize, shown: PageView) -> Vec<PageView> {
        let mut sheets = self.sheets.clone();
        sheets.resize(count, PageView::default());
        if let Some(slot) = sheets.get_mut(index) {
            *slot = shown;
        }
        sheets
    }

    /// Keep `view` for sheet `index`, of `count` at least.
    pub(crate) fn keep(&mut self, count: usize, index: usize, view: PageView) {
        let count = count.max(index + 1);
        if self.sheets.len() < count {
            self.sheets.resize(count, PageView::default());
        }
        self.sheets[index] = view;
    }

    /// Take up the sheets' views from a saved drawing.
    pub(crate) fn show_as_saved(&mut self, sheets: Vec<PageView>) {
        self.sheets = sheets;
    }

    /// Fit every sheet to the window.
    pub(crate) fn fit_all(&mut self) {
        self.sheets.clear();
    }

    /// Fit sheet `index` to the window.
    pub(crate) fn fit(&mut self, index: usize) {
        self.sheets[index] = PageView::default();
    }

    /// A sheet was added at `index`.
    pub(crate) fn added(&mut self, index: usize) {
        self.sheets.insert(index, PageView::default());
    }

    /// Sheet `index` was removed.
    pub(crate) fn removed(&mut self, index: usize) {
        self.sheets.remove(index);
    }

    /// Sheet `from` was moved to position `to`.
    pub(crate) fn moved(&mut self, from: usize, to: usize) {
        let view = self.sheets.remove(from);
        self.sheets.insert(to, view);
    }

    /// Whether the view has changed to `state` since it was last looked at.
    pub(crate) fn changed_to(&self, state: &ViewState) -> bool {
        let seen = self.seen.as_ref();
        seen.is_some_and(|previous| !previous.similar(state))
    }

    /// The view has been looked at, as `state`.
    pub(crate) fn saw(&mut self, state: ViewState) {
        self.seen = Some(state);
    }

    /// The view is put as a drawing has it: that's no change to save.
    pub(crate) fn forget_seen(&mut self) {
        self.seen = None;
    }
}
