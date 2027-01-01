//! The menus that drop down from the bars round the drawing: the menu
//! button's, the toolbar's and a sheet tab's. And the toolbar buttons that
//! open theirs when they're held down.

use gpui::{ScrollHandle, Task};

use crate::sheet_view::toolbar::ToolbarPopup;

/// Which menus are down, and the buttons being held.
pub(crate) struct Menus {
    /// The menu button's menu, while it's down: which row is open in each
    /// of its columns.
    button: Option<Vec<usize>>,
    /// The toolbar's, if one is down.
    popup: Option<ToolbarPopup>,
    /// The sheet whose tab's right-click menu is open.
    page: Option<usize>,
    /// Opens the Aa button's menu if it's held; dropped when it's let go.
    text_hold: Option<Task<()>>,
    /// The same for the layer button. Its own, as each button drops its hold
    /// when the mouse is let go anywhere else.
    layer_hold: Option<Task<()>>,
    /// How far the layer button's menu is scrolled.
    layer_scroll: ScrollHandle,
}

impl Menus {
    /// With none down.
    pub(crate) fn new() -> Self {
        Self {
            button: None,
            popup: None,
            page: None,
            text_hold: None,
            layer_hold: None,
            layer_scroll: ScrollHandle::new(),
        }
    }

    /// The window was pressed: put away the toolbar's menu, or if there's
    /// none the sheet tab's. Whether one was down.
    pub(crate) fn pressed_elsewhere(&mut self) -> bool {
        self.popup.take().is_some() || self.page.take().is_some()
    }

    /// A palette was pressed: put both away.
    pub(crate) fn put_away(&mut self) {
        self.popup = None;
        self.page = None;
    }

    // MARK: - The menu button's

    /// The row open in each of its columns, while it's down.
    pub(crate) fn button_rows(&self) -> Option<&[usize]> {
        self.button.as_deref()
    }

    /// Put the menu button's menu down, with its first row open.
    pub(crate) fn open_button(&mut self) {
        self.button = Some(vec![0]);
    }

    /// Put it away. Whether it was down.
    pub(crate) fn close_button(&mut self) -> bool {
        self.button.take().is_some()
    }

    /// Open what's in row `row` of column `depth`, shutting what was open
    /// beside that column. Whether that's a change.
    pub(crate) fn open_button_row(&mut self, depth: usize, row: usize) -> bool {
        let Some(open) = &mut self.button else {
            return false;
        };
        if open.get(depth) == Some(&row) {
            return false;
        }
        open.truncate(depth);
        open.push(row);
        true
    }

    // MARK: - The toolbar's

    /// Whether `popup` is the one down.
    pub(crate) fn shows(&self, popup: ToolbarPopup) -> bool {
        self.popup == Some(popup)
    }

    #[cfg(test)]
    pub(crate) fn popup(&self) -> Option<ToolbarPopup> {
        self.popup
    }

    /// Put `popup` down, in place of any other.
    pub(crate) fn open_popup(&mut self, popup: ToolbarPopup) {
        self.popup = Some(popup);
    }

    pub(crate) fn close_popup(&mut self) {
        self.popup = None;
    }

    /// A click on `popup`'s button: put it down, or away.
    pub(crate) fn toggle_popup(&mut self, popup: ToolbarPopup) {
        self.popup = (!self.shows(popup)).then_some(popup);
    }

    /// The Aa button is down: `opens` opens its menu in a while.
    pub(crate) fn hold_text(&mut self, opens: Task<()>) {
        self.text_hold = Some(opens);
    }

    /// The Aa button was let go before its menu opened, or the menu is done
    /// with.
    pub(crate) fn let_go_text(&mut self) {
        self.text_hold = None;
    }

    /// The layer button is down: `opens` opens its menu in a while.
    pub(crate) fn hold_layer(&mut self, opens: Task<()>) {
        self.layer_hold = Some(opens);
    }

    pub(crate) fn holds_layer(&self) -> bool {
        self.layer_hold.is_some()
    }

    /// The layer button was let go, or has done what it was held for.
    pub(crate) fn let_go_layer(&mut self) {
        self.layer_hold = None;
    }

    /// The layer menu's scrolling.
    pub(crate) fn layer_scroll(&self) -> &ScrollHandle {
        &self.layer_scroll
    }

    // MARK: - A sheet tab's

    /// Whether sheet `index`'s tab has its menu down.
    pub(crate) fn shows_page(&self, index: usize) -> bool {
        self.page == Some(index)
    }

    pub(crate) fn open_page(&mut self, index: usize) {
        self.page = Some(index);
    }

    pub(crate) fn close_page(&mut self) {
        self.page = None;
    }
}
