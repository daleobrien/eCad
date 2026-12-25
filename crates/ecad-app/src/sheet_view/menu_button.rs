//! The toolbar's menu button, where the system has no menu bar for the
//! menus (`menus.rs`): a browser, Linux and Windows. Its menu opens in
//! columns: the menus, then the items of the one pointed at (File to start
//! with), then those of a menu inside it.

use super::help::help_tip;
use super::*;
use crate::commands_index::keys_shown;
use crate::menus::menus;
use crate::settings::ui::{TOOLBAR_BUTTON_H, TOOLBAR_BUTTON_W};

const HOVER_BG: u32 = palette::HOVER_BG;

impl SheetView {
    pub(crate) fn menu_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if cfg!(target_os = "macos") {
            return None;
        }
        let open = self.open_menu.is_some();
        let bar = || div().w(px(16.0)).h(px(1.5)).bg(rgb(palette::INK));
        let button = div()
            .id("menu-button")
            .flex_none()
            .w(px(TOOLBAR_BUTTON_W))
            .h(px(TOOLBAR_BUTTON_H))
            .rounded(px(TOOLBAR_BUTTON_H / 2.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(3.5))
            .when(open, |button| button.bg(rgb(palette::ACTIVE_BG)))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .tooltip(help_tip("Menu", "Files, editing and what's shown."))
            .role(gpui::Role::Button)
            .aria_label("Menu")
            .children([bar(), bar(), bar()])
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.commit_edit(cx);
                    this.open_menu = Some(vec![0]);
                    cx.notify();
                }),
            );
        Some(button.into_any_element())
    }

    /// The menu under the button, while it's down.
    pub(crate) fn menu_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.open_menu.as_ref()?;
        let mut columns = div()
            .flex()
            .items_start()
            .gap(px(2.0))
            .font_family(crate::fonts::SANS);
        let mut items: Vec<MenuItem> = menus().into_iter().map(MenuItem::Submenu).collect();
        for depth in 0.. {
            let chosen = open.get(depth).copied();
            columns = columns.child(self.menu_column(&items, depth, chosen, window, cx));
            let inside = chosen.filter(|row| *row < items.len());
            match inside.map(|row| items.swap_remove(row)) {
                Some(MenuItem::Submenu(menu)) => items = menu.items,
                _ => break,
            }
        }
        // Under the columns, a clear sheet that closes them when pressed.
        let close = cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
            cx.stop_propagation();
            this.open_menu = None;
            cx.notify();
        });
        let sheet = div()
            .absolute()
            .size_full()
            .occlude()
            .on_any_mouse_down(close)
            .child(
                anchored()
                    .position(point(px(12.0), px(TOOLBAR_HEIGHT)))
                    .snap_to_window()
                    .child(columns),
            );
        Some(deferred(sheet).with_priority(2).into_any_element())
    }

    /// Open what's in row `row` of column `depth`, shutting what was open
    /// beside that column.
    fn open_menu_row(&mut self, depth: usize, row: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open_menu {
            if open.get(depth) != Some(&row) {
                open.truncate(depth);
                open.push(row);
                cx.notify();
            }
        }
    }

    /// One column: `items`, with the menu in row `chosen` open beside it.
    fn menu_column(
        &self,
        items: &[MenuItem],
        depth: usize,
        chosen: Option<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mac = cx.platform_info().is_mac();
        let mut column = div()
            .id(("menu-column", depth))
            .occlude()
            .on_any_mouse_down(|_ev, _window, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .py(px(4.0))
            .bg(rgb(palette::WHITE))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .rounded(px(8.0))
            .shadow_lg()
            .text_size(px(14.0))
            .text_color(rgb(palette::INK));
        for (row, item) in items.iter().enumerate() {
            let line = div()
                .id(("menu-row", row))
                .flex()
                .items_center()
                .gap(px(24.0))
                .px(px(12.0))
                .py(px(4.0));
            // Pointing at a row opens its menu, or shuts the last one's.
            let point_at = cx.listener(move |this, _ev: &MouseMoveEvent, _window, cx| {
                this.open_menu_row(depth, row, cx)
            });
            let quiet = || div().text_color(rgb(palette::TEXT_QUIET));
            let (name, disabled) = match item {
                MenuItem::Action { name, disabled, .. } => (name, *disabled),
                MenuItem::Submenu(menu) => (&menu.name, menu.disabled),
                _ => {
                    column =
                        column.child(div().my(px(4.0)).h(px(1.0)).bg(rgb(palette::BORDER_LIGHT)));
                    continue;
                }
            };
            let line = line
                .role(gpui::Role::MenuItem)
                .aria_label(name.clone())
                .child(div().flex_1().whitespace_nowrap().child(name.clone()));
            let line = match item {
                _ if disabled => line.text_color(rgb(palette::DISABLED)),
                MenuItem::Action { action, .. } => {
                    let keys = window
                        .highest_precedence_binding_for_action(&**action)
                        .map(|keys| keys_shown(&signs(&keys), mac));
                    let action = action.boxed_clone();
                    line.children(keys.map(|keys| quiet().text_size(px(12.0)).child(keys)))
                        .hover(|style| style.bg(rgb(HOVER_BG)))
                        .on_mouse_move(point_at)
                        // On the click, not the press, so a browser counts it
                        // as the user's and lets a file be picked.
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_menu = None;
                            window.dispatch_action(action.boxed_clone(), cx);
                            cx.notify();
                        }))
                }
                _ => line
                    .when(chosen == Some(row), |line| line.bg(rgb(palette::ACTIVE_BG)))
                    .hover(|style| style.bg(rgb(HOVER_BG)))
                    .child(quiet().child("›"))
                    // A finger can't point.
                    .on_click(
                        cx.listener(move |this, _, _window, cx| this.open_menu_row(depth, row, cx)),
                    )
                    .on_mouse_move(point_at),
            };
            column = column.child(line);
        }
        column
    }
}

/// A binding's keys in signs, as "⇧⌘S".
fn signs(binding: &KeyBinding) -> String {
    let mut shown = String::new();
    for keys in binding.keystrokes() {
        let mods = keys.modifiers();
        for (held, sign) in [
            (mods.alt, '⌥'),
            (mods.shift, '⇧'),
            (mods.platform || mods.control, '⌘'),
        ] {
            shown.extend(held.then_some(sign));
        }
        shown.push_str(&keys.key().to_uppercase());
    }
    shown
}
