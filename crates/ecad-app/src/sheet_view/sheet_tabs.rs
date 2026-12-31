//! The sheet tabs along the bottom, as in a spreadsheet: click a tab to show
//! its sheet, double-click to rename it in place, **+** to add a sheet, and a
//! right-click for a menu (rename, insert, delete, move left or right,
//! bring the PCB here).

use super::*;

const BAR_BG: u32 = palette::TAB_BAR_BG;
const EDGE: u32 = palette::BORDER;
const TAB_INK: u32 = palette::TAB_INK;
const ACTIVE_INK: u32 = palette::ACCENT;
const HOVER_BG: u32 = palette::HOVER_BG_LIGHT;
const MENU_HOVER: u32 = palette::HOVER_BG;

/// What the sheet-tab menu can do.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum TabAction {
    Rename,
    Insert,
    Delete,
    MoveLeft,
    MoveRight,
    MoveBoardHere,
}

impl SheetView {
    /// The bar of sheet tabs, with the add button at its left.
    pub(crate) fn sheet_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        // While editing a library part or footprint, its bar stands in.
        if let Some(bar) = self.library_edit_bar(cx) {
            return bar;
        }
        let add = div()
            .id("add-sheet")
            .w(px(26.0))
            .h(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.0))
            .text_size(px(18.0))
            .text_color(rgb(TAB_INK))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .tooltip(|_window, cx| cx.new(|_cx| IconTooltip { text: "Add Sheet" }).into())
            .child("+")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                    let after = this.page_index;
                    this.insert_sheet(after, cx)
                }),
            );

        let mut bar = div()
            .absolute()
            .bottom(px(0.0))
            .left(px(0.0))
            .w_full()
            .h(px(BOTTOM_CHROME))
            .bg(rgb(BAR_BG))
            .border_t_1()
            .border_color(rgb(EDGE))
            .flex()
            .items_end()
            .px(px(8.0))
            .gap(px(2.0))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(div().h_full().flex().items_center().mr(px(6.0)).child(add));
        for index in 0..self.drawing.pages.len() {
            bar = bar.child(self.sheet_tab(index, cx));
        }
        bar.into_any_element()
    }

    fn sheet_tab(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let active = index == self.page_index;
        let name = self.drawing.pages[index].name.clone();
        let renaming = match &self.editing {
            Some(EditState {
                target: EditTarget::PageName(i),
                buffer,
            }) if *i == index => Some(buffer.clone()),
            _ => None,
        };
        let is_renaming = renaming.is_some();
        let spot = FieldSpot::with_inset(0.0);
        // The name, with a tracker so a click in it can place the caret.
        let label = div()
            .relative()
            .child(edit_text(renaming.as_ref(), name, self.caret_on, &spot))
            .child(spot.tracker());
        // One copy for the click handler, one for the drag handler.
        let click_spot = spot.clone();
        let mut tab = div()
            .id(("sheet-tab", index))
            .relative()
            .h(px(BOTTOM_CHROME - 6.0))
            .min_w(px(64.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(FIELD_FONT))
            .border_l_1()
            .border_r_1()
            .border_color(if active {
                rgb(EDGE)
            } else {
                rgba(palette::CLEAR)
            })
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.page_menu = None;
                    if is_renaming {
                        // Clicks in the name being typed move the caret
                        // (shift-click selects, double-click a word).
                        this.click_field(
                            EditTarget::PageName(index),
                            &click_spot,
                            ev,
                            window,
                            cx,
                            |_, _| {},
                        );
                    } else if ev.click_count >= 2 {
                        this.start_page_rename(index, cx);
                    } else {
                        this.commit_edit(cx);
                        this.set_page(index, cx);
                    }
                }),
            )
            .on_mouse_move({
                let spot = spot.clone();
                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                    this.drag_field(EditTarget::PageName(index), &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.commit_edit(cx);
                    this.set_page(index, cx);
                    this.page_menu = Some(index);
                    cx.notify();
                }),
            );
        tab = if active {
            // The shown sheet's tab joins the sheet: white, with a coloured
            // name and a bar along its bottom, as in a spreadsheet.
            tab.bg(rgb(palette::WHITE))
                .text_color(rgb(ACTIVE_INK))
                .font_weight(FontWeight::SEMIBOLD)
                .border_b_2()
                .border_color(rgb(ACTIVE_INK))
        } else {
            tab.text_color(rgb(TAB_INK))
                .hover(|style| style.bg(rgb(HOVER_BG)))
        };
        if self.page_menu == Some(index) {
            tab = tab.child(self.tab_menu(index, cx));
        }
        tab.into_any_element()
    }

    /// The right-click menu for sheet `index`, opening upwards from its tab.
    fn tab_menu(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let count = self.drawing.pages.len();
        let items = [
            ("Rename", TabAction::Rename, true),
            ("Insert Sheet", TabAction::Insert, true),
            ("Delete Sheet", TabAction::Delete, count > 1),
            ("Move Left", TabAction::MoveLeft, index > 0),
            ("Move Right", TabAction::MoveRight, index + 1 < count),
            (
                "Move PCB to This Sheet",
                TabAction::MoveBoardHere,
                self.drawing.can_move_board_to(index),
            ),
        ];
        let mut menu = div()
            .absolute()
            .bottom(px(BOTTOM_CHROME - 2.0))
            .left(px(0.0))
            .w(px(190.0))
            .py(px(4.0))
            .flex()
            .flex_col()
            .bg(rgb(palette::WHITE))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded(px(6.0))
            .text_color(rgb(palette::INK))
            .font_weight(FontWeight::NORMAL)
            .occlude();
        for (label, action, enabled) in items {
            let mut row = div()
                .px(px(12.0))
                .py(px(4.0))
                .text_size(px(13.0))
                .child(label);
            if enabled {
                row = row.hover(|style| style.bg(rgb(MENU_HOVER))).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.page_menu = None;
                        this.tab_action(index, action, cx);
                    }),
                );
            } else {
                row = row.text_color(rgb(palette::DISABLED));
            }
            menu = menu.child(row);
        }
        deferred(menu).with_priority(1).into_any_element()
    }

    fn tab_action(&mut self, index: usize, action: TabAction, cx: &mut Context<Self>) {
        match action {
            TabAction::Rename => self.start_page_rename(index, cx),
            TabAction::Insert => self.insert_sheet(index, cx),
            TabAction::Delete => self.delete_sheet(index, cx),
            TabAction::MoveLeft => self.move_sheet(index, index.wrapping_sub(1), cx),
            TabAction::MoveRight => self.move_sheet(index, index + 1, cx),
            TabAction::MoveBoardHere => self.move_board_to_sheet(index, cx),
        }
    }

    /// Add an empty sheet after sheet `after`, and show it.
    pub(crate) fn insert_sheet(&mut self, after: usize, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        self.remember_page_view();
        let index = Arc::make_mut(&mut self.drawing).insert_page(after);
        self.page_views.insert(index, PageView::default());
        self.open_page(index, cx);
    }

    /// Remove sheet `index` (never the last one); ⌘Z brings it back.
    pub(crate) fn delete_sheet(&mut self, index: usize, cx: &mut Context<Self>) {
        self.remember_page_view();
        if !self.edit(|this| Arc::make_mut(&mut this.drawing).remove_page(index)) {
            return;
        }
        self.page_views.remove(index);
        let shown = self.page_index.min(self.drawing.pages.len() - 1);
        self.open_page(shown, cx);
    }

    /// Move sheet `from` to position `to`, keeping it shown.
    pub(crate) fn move_sheet(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.remember_page_view();
        if !self.edit(|this| Arc::make_mut(&mut this.drawing).move_page(from, to)) {
            return;
        }
        let view = self.page_views.remove(from);
        self.page_views.insert(to, view);
        self.open_page(to, cx);
    }

    /// Move the PCB to sheet `index`, and show that sheet fitted to the
    /// window, so the board is in view.
    pub(crate) fn move_board_to_sheet(&mut self, index: usize, cx: &mut Context<Self>) {
        self.remember_page_view();
        if !self.edit(|this| Arc::make_mut(&mut this.drawing).move_board_to(index)) {
            return;
        }
        self.page_views[index] = PageView::default();
        self.open_page(index, cx);
    }

    /// Start typing a new name for sheet `index`, in its tab.
    pub(crate) fn start_page_rename(&mut self, index: usize, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let Some(name) = self.drawing.pages.get(index).map(|p| p.name.clone()) else {
            return;
        };
        if index != self.page_index {
            self.set_page(index, cx);
        }
        self.drag = Drag::Idle;
        // As in a spreadsheet, renaming starts with the whole name selected.
        let mut buffer = TextEdit::new(name);
        buffer.select_all();
        self.editing = Some(EditState {
            target: EditTarget::PageName(index),
            buffer,
        });
        cx.notify();
    }
}
