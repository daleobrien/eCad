//! The inspector's shared building blocks: white rounded cards, folding
//! headings, eyes that show or hide something on the sheet or board, small icon
//! buttons, rows of choices, and the quiet summary text on a folded card's
//! heading. How to use them: `docs/panel-design.md`.

use super::help::help_tip;
use super::*;
use crate::render::paint_icon;

const QUIET: u32 = palette::TEXT_QUIET;
/// The boxes' edge, and the cards'.
const BOX_EDGE: u32 = palette::BORDER_LIGHT;
const CARD_EDGE: u32 = palette::BORDER_CARD;
const ACCENT: u32 = palette::ACCENT;
const EYE_OFF: u32 = palette::EYE_OFF_LIGHT;
const HOVER_BG: u32 = palette::HOVER_BG_LIGHT;
/// The eye's width, at the right of a card.
const EYE_W: f32 = 18.0;

/// A white rounded card holding one group of inspector details.
pub(crate) fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .p(px(8.0))
        .bg(rgb(palette::WHITE))
        .border_1()
        .border_color(rgb(CARD_EDGE))
        .rounded(px(10.0))
}

/// A card's heading, which folds it away or opens it: ▸ or ▾ and `title`,
/// with a `summary` at the right while folded, and `trailing` (eyes, say)
/// after it.
pub(crate) fn fold_heading(
    id: &'static str,
    open: bool,
    title: impl std::fmt::Display,
    summary: Option<AnyElement>,
    trailing: Option<AnyElement>,
    cx: &Context<SheetView>,
    toggle: impl Fn(&mut SheetView) + 'static,
) -> Div {
    let marker = if open { "▾" } else { "▸" };
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .id(id)
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .child(
                    // A long name (a net's, say) is cut short.
                    div()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{marker} {title}")),
                )
                .child(div().flex_1())
                .children(summary.filter(|_| !open))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        toggle(this);
                        cx.notify();
                    }),
                ),
        )
        .children(trailing)
}

/// A small word and an eye after it, for a card's heading: which of the
/// part's pin labels show on the sheet, say.
pub(crate) fn eye_chip(word: &'static str, eye: Stateful<Div>) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .text_xs()
        .text_color(rgb(QUIET))
        .child(word)
        .child(eye)
        .into_any_element()
}

/// A line of a card with its eye (or the room for one) at the right.
pub(crate) fn with_eye(content: impl IntoElement, eye: Option<Stateful<Div>>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().flex_1().min_w(px(0.0)).flex().child(content))
        .child(div().flex_none().w(px(EYE_W)).children(eye))
}

/// Quiet text for a folded card's heading, cut short if need be.
pub(crate) fn summary(text: impl Into<SharedString>) -> AnyElement {
    div()
        .min_w(px(0.0))
        .truncate()
        .text_xs()
        .text_color(rgb(QUIET))
        .child(text.into())
        .into_any_element()
}

/// A small square button showing `icon`, lit when `on`.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    on: bool,
    tip: &'static str,
    cx: &Context<SheetView>,
    act: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let act = std::rc::Rc::new(act);
    let view = cx.entity().downgrade();
    let color = if on {
        rgb(ACCENT)
    } else {
        rgb(palette::INK_SOFT)
    };
    div()
        .id(id)
        .flex_none()
        .w(px(24.0))
        .h(px(22.0))
        .p(px(3.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(if on { rgb(ACCENT) } else { rgb(BOX_EDGE) })
        .bg(if on {
            rgb(palette::ACTIVE_BG_ALT)
        } else {
            rgb(palette::WHITE)
        })
        .hover(|style| style.bg(rgb(HOVER_BG)))
        .tooltip(help_tip(tip, ""))
        // Only an icon shows; say what it is to VoiceOver and the like.
        .role(gpui::Role::Button)
        .aria_label(tip)
        .aria_selected(on)
        .child(small_icon(icon, 16.0, color))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let act = act.clone();
                move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.commit_edit(cx);
                    act(this, cx);
                    cx.notify();
                }
            }),
        )
        .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.commit_edit(cx);
                act(this, cx);
                cx.notify();
            });
        })
}

/// The room an option's name takes, so every row's control starts in line.
const NAME_W: f32 = 76.0;

/// A row of a card of choices: its name, then its control. The pattern for
/// every panel (`docs/panel-design.md`).
pub(crate) fn option_row(name: &'static str, pick: impl IntoElement) -> Div {
    named_row(name, NAME_W, pick)
}

/// [`option_row`] with `width` of room for its name.
pub(super) fn named_row(name: impl Into<String>, width: f32, pick: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            super::rules_panel::quiet(name.into())
                .flex_none()
                .w(px(width)),
        )
        .child(pick)
}

/// An icon drawn `size` pixels square in `color`.
pub(crate) fn small_icon(icon: Icon, size: f32, color: Rgba) -> impl IntoElement {
    canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| paint_icon(icon, bounds, color, window, cx),
    )
    .flex_none()
    .w(px(size))
    .h(px(size))
}

/// An eye: open and blue when what it's for is `shown`, shut and grey when
/// not. Clicking it does `act`.
pub(crate) fn eye(
    id: impl Into<ElementId>,
    shown: bool,
    what: &'static str,
    cx: &Context<SheetView>,
    act: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let (icon, color, tip) = if shown {
        (Icon::Eye, rgb(ACCENT), "Shown: click to hide")
    } else {
        (Icon::EyeOff, rgb(EYE_OFF), "Hidden: click to show")
    };
    div()
        .id(id)
        .flex_none()
        .w(px(EYE_W))
        .h(px(EYE_W))
        .p(px(1.0))
        .rounded(px(3.0))
        .hover(|style| style.bg(rgb(HOVER_BG)))
        .tooltip(help_tip(what, tip))
        .child(small_icon(icon, EYE_W - 2.0, color))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                act(this, cx);
            }),
        )
}
