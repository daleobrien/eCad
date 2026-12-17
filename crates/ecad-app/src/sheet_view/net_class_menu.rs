//! The net card's Class drop-down: the built-in classes, then the drawing's
//! own, the net's own class picked, and New Class… to make one for the net
//! (based on its class, its numbers then set in the PCB's Rules card).

use super::net_edit::ClassPick;
use super::*;
use ecad_core::net_props::BaseClass;

impl SheetView {
    /// A button showing net `part`'s class `name` that drops down the
    /// classes to pick from. `picked` is lit; `guess` is the class the net
    /// takes when none is set.
    pub(super) fn net_class_menu(
        &self,
        part: Uuid,
        name: &str,
        picked: ClassPick,
        guess: BaseClass,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.net_class_open;
        let button = div()
            .id("net-class")
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(rgb(palette::BORDER_LIGHT))
            .bg(rgb(palette::WHITE))
            .hover(|style| style.bg(rgb(palette::HOVER_BG)))
            .text_sm()
            .child(name.to_string())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child("▾"),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.net_class_open = !open;
                    cx.notify();
                }),
            );
        let menu = open.then(|| {
            let mut list = div()
                .w(px(160.0))
                .py(px(4.0))
                .flex()
                .flex_col()
                .bg(rgb(palette::WHITE))
                .border_1()
                .border_color(rgb(palette::BORDER_LIGHT))
                .rounded(px(6.0))
                .text_color(rgb(palette::INK))
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                    this.net_class_open = false;
                    cx.notify();
                }));
            let built_in = BaseClass::ALL
                .into_iter()
                .map(|base| (base.name().to_string(), ClassPick::Base(base)));
            let own = self
                .drawing
                .net_classes
                .iter()
                .enumerate()
                .map(|(i, class)| (class.name.clone(), ClassPick::Own(i)));
            for (row, (label, pick)) in built_in.chain(own).enumerate() {
                // The drawing's own classes come after a rule.
                let first_own = row == BaseClass::ALL.len();
                let mut item = div()
                    .id(("net-class-choice", row))
                    .px(px(10.0))
                    .py(px(3.0))
                    .text_sm()
                    .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.net_class_open = false;
                            this.set_net_class(part, pick, guess);
                            cx.notify();
                        }),
                    );
                if first_own {
                    item = item.border_t_1().border_color(rgb(palette::BORDER_LIGHT));
                }
                if pick == picked {
                    item = item.bg(rgb(palette::ACTIVE_BG));
                }
                list = list.child(item);
            }
            // A new class of the drawing's own, based on the net's, for it.
            let base = match picked {
                ClassPick::Base(base) => base,
                ClassPick::Own(i) => self
                    .drawing
                    .net_classes
                    .get(i)
                    .map_or(guess, |class| class.base),
            };
            list = list.child(
                div()
                    .id("net-class-new")
                    .px(px(10.0))
                    .py(px(3.0))
                    .text_sm()
                    .border_t_1()
                    .border_color(rgb(palette::BORDER_LIGHT))
                    .text_color(rgb(palette::ACCENT))
                    .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                    .child("New Class…")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.net_class_open = false;
                            this.new_class_for_net(part, base);
                            cx.notify();
                        }),
                    ),
            );
            // Drawn over everything, hanging from the button, kept inside the
            // window.
            deferred(
                anchored()
                    .anchor(gpui::Anchor::TopLeft)
                    .snap_to_window()
                    .child(list),
            )
            .with_priority(1)
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(button)
            .children(menu)
    }
}
