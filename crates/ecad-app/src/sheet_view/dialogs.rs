use super::segmented::{action_button, chooser, Choice};
use super::*;

impl SheetView {
    pub(crate) fn open_pin_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(PinDialog {
            name: TextEdit::default(),
            prefix: TextEdit::new("U"),
            footprint: TextEdit::default(),
            table: TextEdit::default(),
            layout: PinLayout::PowerLeft,
            focus: DialogField::Table,
            error: None,
        });
        self.editing = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        window.focus(&self.focus);
        cx.notify();
    }

    pub(crate) fn pin_dialog_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let command = ev.keystroke.modifiers.secondary();
        let shift = ev.keystroke.modifiers.shift;

        if key == "escape" {
            self.dialog = None;
            cx.notify();
            return;
        }
        if (key == "enter" || key == "return") && command {
            self.create_pin_part(cx);
            return;
        }
        if let Some(dialog) = self.dialog.as_mut() {
            if clipboard_key(&key, command, dialog.focused_text_mut(), cx) {
                cx.notify();
                return;
            }
        }
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        match key.as_str() {
            "enter" | "return" => {
                if dialog.focus == DialogField::Table {
                    dialog.table.insert("\n");
                } else {
                    dialog.focus = next_field(dialog.focus, shift);
                }
            }
            "tab" => dialog.focus = next_field(dialog.focus, shift),
            _ => {
                let typed = ev.keystroke.key_char.as_deref();
                dialog
                    .focused_text_mut()
                    .key(&key, typed, key_mods(&ev.keystroke.modifiers));
            }
        }
        self.caret_on = true;
        cx.notify();
    }

    pub(crate) fn pin_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(dialog) = self.dialog.as_ref() else {
            return div().absolute().w(px(0.0)).h(px(0.0)).into_any_element();
        };
        let name = dialog.name.clone();
        let prefix = dialog.prefix.clone();
        let footprint = dialog.footprint.clone();
        let table = dialog.table.clone();
        let layout = dialog.layout;
        let focus = dialog.focus;
        let error = dialog.error.clone();
        let is_empty = table.text().is_empty();
        let pin_count = PinTable::parse(table.text()).len();
        let caret_on = self.caret_on;

        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w(px(560.0))
            .p(px(16.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(0x999999))
            .bg(rgb(0xffffff))
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {});
        panel = panel.child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .child("New IC"),
        );
        panel = panel.child(div().text_sm().child(
            "Paste a datasheet pin table: one pin per line — number, name, \
             type (in, out, io, power, passive, nc) and side (L, R, T, B).",
        ));

        for (label, value, field) in [
            ("Name", &name, DialogField::Name),
            ("Prefix", &prefix, DialogField::Prefix),
            ("Footprint", &footprint, DialogField::Footprint),
        ] {
            let focused = focus == field;
            let bg = if focused {
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            let placeholder = if value.text().is_empty() {
                "\u{2014}".to_string()
            } else {
                value.text().to_string()
            };
            // Its text starts past the border and 5 px padding.
            let spot = FieldSpot::with_inset(6.0);
            let shown = edit_text(focused.then_some(value), placeholder, caret_on, &spot);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(72.0)).text_sm().child(label))
                    .child(
                        div()
                            .flex_1()
                            .px(px(5.0))
                            .py(px(3.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(bg)
                            .relative()
                            .text_size(px(FIELD_FONT))
                            .child(shown)
                            .child(spot.tracker())
                            .on_mouse_move({
                                let spot = spot.clone();
                                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                                    if ev.pressed_button != Some(MouseButton::Left) {
                                        return;
                                    }
                                    let Some(d) = this.dialog.as_mut() else {
                                        return;
                                    };
                                    if d.focus != field {
                                        return;
                                    }
                                    let text = d.focused_text_mut();
                                    if let Some(at) =
                                        spot.caret_at(text.text(), ev.position, window)
                                    {
                                        text.extend_to(at);
                                        cx.notify();
                                    }
                                })
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    if let Some(d) = this.dialog.as_mut() {
                                        d.focus = field;
                                        let text = d.focused_text_mut();
                                        // Its text starts past the border and 5 px padding.
                                        if let Some(at) =
                                            spot.caret_at(text.text(), ev.position, window)
                                        {
                                            click_text(text, at, ev);
                                        }
                                    }
                                    this.caret_on = true;
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }

        let layouts = vec![
            Choice::text("Power left", PinLayout::PowerLeft),
            Choice::text("Split", PinLayout::Split),
            Choice::text("Package", PinLayout::Package),
        ];
        let layout_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(72.0)).text_sm().child("Layout"))
            .child(chooser(
                cx,
                "pin-layout",
                layouts,
                layout,
                |this, layout, _cx| {
                    if let Some(d) = this.dialog.as_mut() {
                        d.layout = layout;
                    }
                },
            ));
        panel = panel.child(layout_row);

        let table_focused = focus == DialogField::Table;
        let table_bg = if table_focused {
            rgb(0xd6e4ff)
        } else {
            rgb(0xffffff)
        };
        let mut lines = div().flex().flex_col().w_full();
        // The caret's line is split around it; the others are plain text.
        let (before, after) = table.split();
        let caret_line = before.matches('\n').count();
        for (i, line) in table.text().split('\n').enumerate() {
            if table_focused && i == caret_line {
                let left = before.rsplit('\n').next().unwrap_or("");
                let right = after.split('\n').next().unwrap_or("");
                lines = lines.child(caret_text(left, right, caret_on));
            } else {
                lines = lines.child(div().child(line.to_string()));
            }
        }
        if is_empty && !table_focused {
            lines = lines.child(div().text_sm().child("(paste the pin table here)"));
        }
        panel = panel.child(
            div()
                .id("ecad-pin-tableinput")
                .flex()
                .flex_col()
                .h(px(220.0))
                .w_full()
                .p(px(6.0))
                .border_1()
                .border_color(rgb(0xcccccc))
                .bg(table_bg)
                .overflow_y_scroll()
                .child(lines)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _w, cx| {
                        if let Some(d) = this.dialog.as_mut() {
                            d.focus = DialogField::Table;
                        }
                        cx.notify();
                    }),
                ),
        );

        let mut footer = div().flex().items_center().gap(px(8.0));
        footer = footer.child(div().text_sm().child(format!("{pin_count} pin(s)")));
        if let Some(error) = error {
            footer = footer.child(div().text_sm().child(format!("\u{26a0} {error}")));
        }
        footer = footer.child(div().flex_1());
        footer = footer.child(action_button(cx, "cancel", "Cancel", false, |this, _cx| {
            this.dialog = None;
        }));
        footer = footer.child(action_button(cx, "create", "Create", true, |this, cx| {
            this.create_pin_part(cx)
        }));
        panel = panel.child(footer);

        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _window, _cx| {})
            .child(panel)
            .into_any_element()
    }
}
