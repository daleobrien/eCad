//! The one control style used for choices and buttons everywhere: a rounded
//! grey strip of segments, with the chosen one raised in white, as the
//! toolbar's copper-layer chooser has always looked. The toolbar, the details
//! panel (line style, fill, net symbol, a part's labels, a track's layer, a
//! footprint's side, the board's layer count) all draw with it. With more
//! choices than fit, a chooser becomes a ‹ choice › stepper.

use std::rc::Rc;

use super::*;

/// The strip, its text, a segment under the pointer, and a main action.
const TRACK_BG: u32 = palette::TRACK_BG;
const INK: u32 = palette::INK;
const HOVER_BG: u32 = palette::HOVER_BG_STRONG;
const MAIN_INK: u32 = palette::ACCENT;

/// The most choices shown side by side; past this a stepper is used.
pub(crate) const MOST_SEGMENTS: usize = 6;

/// The room either side of what a chooser's segment shows.
pub(crate) const SEGMENT_PAD: f32 = 10.0;

/// One choice: what its segment shows, the value it picks, and an optional
/// tooltip (for choices shown as pictures).
pub(crate) struct Choice<T> {
    content: AnyElement,
    value: T,
    tip: Option<SharedString>,
}

impl<T> Choice<T> {
    /// A choice shown as `label`.
    pub(crate) fn text(label: impl Into<SharedString>, value: T) -> Self {
        Self::shown(div().child(label.into()), value)
    }

    /// A choice shown as `content` (a picture, say).
    pub(crate) fn shown(content: impl IntoElement, value: T) -> Self {
        Self {
            content: content.into_any_element(),
            value,
            tip: None,
        }
    }

    /// Name the choice in a tooltip.
    pub(crate) fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }
}

/// A choice's picture: `icon`, at the size the details panel's choices use.
pub(crate) fn choice_icon(icon: Icon) -> impl IntoElement {
    super::cards::small_icon(icon, 20.0, rgb(INK))
}

/// What picking a choice does.
type Choose<T> = Rc<dyn Fn(&mut SheetView, T, &mut Context<SheetView>)>;

/// The `choices` side by side when they fit, otherwise as a stepper, with
/// `current` raised. `name` keeps the control's segments apart from other
/// controls' (it must differ between controls shown together). `on` is called
/// with the choice picked.
pub(crate) fn chooser<T: Copy + PartialEq + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    choices: Vec<Choice<T>>,
    current: T,
    on: impl Fn(&mut SheetView, T, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let on: Choose<T> = Rc::new(on);
    if choices.len() > MOST_SEGMENTS {
        stepper(cx, name, choices, current, on)
    } else {
        segmented(cx, name, choices, current, on)
    }
}

/// [`chooser`], always as a stepper: for where there isn't room for the
/// choices side by side.
pub(crate) fn stepped<T: Copy + PartialEq + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    choices: Vec<Choice<T>>,
    current: T,
    on: impl Fn(&mut SheetView, T, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    stepper(cx, name, choices, current, Rc::new(on))
}

/// Every choice side by side.
fn segmented<T: Copy + PartialEq + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    choices: Vec<Choice<T>>,
    current: T,
    on: Choose<T>,
) -> Stateful<Div> {
    let mut control = strip(name);
    for (index, choice) in choices.into_iter().enumerate() {
        let raised = choice.value == current;
        control = control.child(choice_segment(
            cx,
            name,
            index,
            choice,
            raised,
            SEGMENT_PAD,
            &on,
        ));
    }
    control
}

/// Choices that each turn on or off by themselves, such as which labels a
/// part shows: every one that is on is raised. `pad` is the room either side
/// of each ([`SEGMENT_PAD`] to line up with choosers). `on` is called with the
/// choice clicked.
pub(crate) fn toggles<T: Copy + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    pad: f32,
    choices: Vec<(Choice<T>, bool)>,
    on: impl Fn(&mut SheetView, T, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let on: Choose<T> = Rc::new(on);
    let mut control = strip(name);
    for (index, (choice, raised)) in choices.into_iter().enumerate() {
        control = control.child(choice_segment(cx, name, index, choice, raised, pad, &on));
    }
    control
}

/// Tabs: every choice side by side, sharing the whole width, with `current`
/// raised. `on` is called with the one picked.
pub(crate) fn tabs<T: Copy + PartialEq + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    choices: Vec<Choice<T>>,
    current: T,
    on: impl Fn(&mut SheetView, T, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let on: Choose<T> = Rc::new(on);
    let mut control = strip(name);
    for (index, choice) in choices.into_iter().enumerate() {
        let raised = choice.value == current;
        let part = choice_segment(cx, name, index, choice, raised, 2.0, &on);
        control = control.child(part.flex_grow(1.0).justify_center());
    }
    control
}

/// The segment for one choice: raised in white, or lit under the pointer,
/// with its tooltip if it has one. `pad` is the room either side of it.
fn choice_segment<T: Copy + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    index: usize,
    choice: Choice<T>,
    raised: bool,
    pad: f32,
    on: &Choose<T>,
) -> Stateful<Div> {
    let value = choice.value;
    let on = on.clone();
    let mut part = segment(name, index)
        .px(px(pad))
        .child(choice.content)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                on(this, value, cx);
                cx.notify();
            }),
        );
    part = if raised {
        part.bg(rgb(palette::WHITE))
    } else {
        part.hover(|style| style.bg(rgb(HOVER_BG)))
    };
    if let Some(tip) = choice.tip {
        part = part.tooltip(move |_window, cx| {
            let text = tip.clone();
            cx.new(|_cx| TextTooltip { text }).into()
        });
    }
    part
}

/// The current choice between ‹ and › buttons that step to the one before
/// or after, wrapping round.
fn stepper<T: Copy + PartialEq + 'static>(
    cx: &Context<SheetView>,
    name: &'static str,
    choices: Vec<Choice<T>>,
    current: T,
    on: Choose<T>,
) -> Stateful<Div> {
    let values: Vec<T> = choices.iter().map(|c| c.value).collect();
    let n = values.len();
    if n == 0 {
        return strip(name);
    }
    let i = values.iter().position(|v| *v == current).unwrap_or(0);
    let step = |index: usize, label: &'static str, to: usize| {
        let value = values[to];
        let on = on.clone();
        segment(name, index)
            .px(px(8.0))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    on(this, value, cx);
                    cx.notify();
                }),
            )
    };
    let shown = choices.into_iter().nth(i).map(|c| c.content);
    strip(name)
        .child(step(0, "‹", (i + n - 1) % n))
        .child(
            segment(name, 1)
                .min_w(px(64.0))
                .px(px(8.0))
                .justify_center()
                .bg(rgb(palette::WHITE))
                .children(shown),
        )
        .child(step(2, "›", (i + 1) % n))
}

/// A button in the same style: one raised segment, its label in blue when it
/// is the main action (such as Make Part).
pub(crate) fn action_button(
    cx: &Context<SheetView>,
    name: &'static str,
    label: &'static str,
    main: bool,
    on: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    strip(name).child(
        segment(name, 0)
            .px(px(12.0))
            .bg(rgb(palette::WHITE))
            .text_color(rgb(if main { MAIN_INK } else { INK }))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    on(this, cx);
                    cx.notify();
                }),
            ),
    )
}

/// [`action_button`] with words worked out as it's drawn, one of several
/// of `name` told apart by `index`.
pub(crate) fn action_button_at(
    cx: &Context<SheetView>,
    name: &'static str,
    index: usize,
    label: impl Into<SharedString>,
    main: bool,
    on: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id((name, index))
        .flex()
        .flex_none()
        .items_center()
        .h(px(28.0))
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(rgb(TRACK_BG))
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .rounded(px(6.0))
                .px(px(10.0))
                .bg(rgb(palette::WHITE))
                .text_sm()
                .text_color(rgb(if main { MAIN_INK } else { INK }))
                .hover(|style| style.bg(rgb(HOVER_BG)))
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        on(this, cx);
                        cx.notify();
                    }),
                ),
        )
}

/// A drop-down in the same style: one raised segment naming what's chosen,
/// with a ▾. The caller puts its menu up when it's pressed.
pub(crate) fn drop_down(name: &'static str, chosen: &'static str) -> Stateful<Div> {
    strip(name).cursor_pointer().child(
        segment(name, 0)
            .px(px(SEGMENT_PAD))
            .gap(px(6.0))
            .bg(rgb(palette::WHITE))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(chosen)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child("▾"),
            ),
    )
}

/// The control's rounded grey strip.
fn strip(name: &'static str) -> Stateful<Div> {
    div()
        .id(name)
        .flex()
        .flex_none()
        .items_center()
        .h(px(28.0))
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(rgb(TRACK_BG))
}

/// Segment `index` inside the strip of control `name`.
fn segment(name: &'static str, index: usize) -> Stateful<Div> {
    div()
        .id((name, index))
        .h_full()
        .flex()
        .items_center()
        .rounded(px(6.0))
        .text_size(px(13.0))
        .text_color(rgb(INK))
}

/// The copper layers as choices. Side by side, inner layers go by number
/// alone ("Top", "1", "2", "Bottom"); in a stepper, by full name.
pub(crate) fn layer_choices(layers: &[CopperLayer]) -> Vec<Choice<CopperLayer>> {
    let choice = |&layer: &CopperLayer| Choice::text(layer_label(layer, layers.len()), layer);
    layers.iter().map(choice).collect()
}

/// [`layer_choices`], each after a dot of its `colour`.
pub(crate) fn layer_choices_with_colours(
    layers: &[CopperLayer],
    colour: impl Fn(CopperLayer) -> Rgba,
) -> Vec<Choice<CopperLayer>> {
    let choice = |&layer: &CopperLayer| {
        let dot = div()
            .flex_none()
            .w(px(8.0))
            .h(px(8.0))
            .rounded(px(4.0))
            .bg(colour(layer));
        let content = div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(dot)
            .child(layer_label(layer, layers.len()));
        Choice::shown(content, layer)
    };
    layers.iter().map(choice).collect()
}

/// What a chooser of `count` layers calls `layer`.
fn layer_label(layer: CopperLayer, count: usize) -> String {
    match layer {
        CopperLayer::Inner(n) if count <= MOST_SEGMENTS => n.to_string(),
        other => other.title(),
    }
}
