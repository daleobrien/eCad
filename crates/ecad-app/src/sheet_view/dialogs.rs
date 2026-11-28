use super::*;

impl SheetView {
    pub(crate) fn open_pin_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(PinDialog {
            name: String::new(),
            prefix: "U".to_string(),
            footprint: String::new(),
            table: String::new(),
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
        if key == "v" && command {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                if let Some(dialog) = self.dialog.as_mut() {
                    dialog.focused_text_mut().push_str(&text);
                }
            }
            cx.notify();
            return;
        }
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        match key.as_str() {
            "enter" | "return" => {
                if dialog.focus == DialogField::Table {
                    dialog.table.push('\n');
                } else {
                    dialog.focus = next_field(dialog.focus, shift);
                }
            }
            "tab" => dialog.focus = next_field(dialog.focus, shift),
            "backspace" | "delete" => {
                dialog.focused_text_mut().pop();
            }
            _ => {
                if !command {
                    let typed = ev
                        .keystroke
                        .key_char
                        .clone()
                        .or_else(|| (key == "space").then(|| " ".to_string()));
                    if let Some(typed) = typed {
                        if !typed.is_empty() && typed.chars().all(|c| !c.is_control()) {
                            dialog.focused_text_mut().push_str(&typed);
                        }
                    }
                }
            }
        }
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
        let is_empty = table.is_empty();
        let pin_count = PinTable::parse(&table).len();

        let field_value = |value: &str, focused: bool| -> String {
            if focused {
                format!("{value}\u{258f}")
            } else if value.is_empty() {
                "\u{2014}".to_string()
            } else {
                value.to_string()
            }
        };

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
            ("Name", name.as_str(), DialogField::Name),
            ("Prefix", prefix.as_str(), DialogField::Prefix),
            ("Footprint", footprint.as_str(), DialogField::Footprint),
        ] {
            let focused = focus == field;
            let bg = if focused {
                rgb(0xd6e4ff)
            } else {
                rgb(0xffffff)
            };
            let shown = field_value(value, focused);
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
                            .child(shown)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _ev: &MouseDownEvent, _w, cx| {
                                    if let Some(d) = this.dialog.as_mut() {
                                        d.focus = field;
                                    }
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }

        let mut layout_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(72.0)).text_sm().child("Layout"));
        layout_row = layout_row.child(tool_button(
            cx,
            "Power left",
            layout == PinLayout::PowerLeft,
            |this, cx| {
                if let Some(d) = this.dialog.as_mut() {
                    d.layout = PinLayout::PowerLeft;
                }
                cx.notify();
            },
        ));
        layout_row = layout_row.child(tool_button(
            cx,
            "Split",
            layout == PinLayout::Split,
            |this, cx| {
                if let Some(d) = this.dialog.as_mut() {
                    d.layout = PinLayout::Split;
                }
                cx.notify();
            },
        ));
        layout_row = layout_row.child(tool_button(
            cx,
            "Package",
            layout == PinLayout::Package,
            |this, cx| {
                if let Some(d) = this.dialog.as_mut() {
                    d.layout = PinLayout::Package;
                }
                cx.notify();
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
        let split: Vec<&str> = table.split('\n').collect();
        let last = split.len().saturating_sub(1);
        for (i, line) in split.iter().enumerate() {
            let mut text = line.to_string();
            if table_focused && i == last {
                text.push('\u{258f}');
            }
            lines = lines.child(div().child(text));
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
        footer = footer.child(tool_button(cx, "Cancel", false, |this, cx| {
            this.dialog = None;
            cx.notify();
        }));
        footer = footer.child(tool_button(cx, "Create", true, |this, cx| {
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
