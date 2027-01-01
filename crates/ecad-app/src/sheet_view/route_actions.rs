//! The Route activity's Actions card, between Options and Connections:
//! every button that does something to the whole board or what's picked.
//! The Route button ([`super::route_button`]) and after it, in the same row,
//! the others, all icons, those there's something for: Improve, Re-route to match
//! ([`super::rematch_row`]), Swap all, Sketch, Paint layer, Trim Dead
//! Copper ([`super::trim_copper`]), Shorten Tracks, Fix faulty and
//! Select none, with how many it would do on its corner. While a run is
//! listed how that's going stands in Route's place, with its own buttons
//! ([`super::candidates_card`], [`super::improve_card`]). Under them, what
//! came of the last one, for a few seconds ([`super::note_fade`]); hints
//! are in the tooltips. A button for one swap, nudge or length stays on its
//! row in Connections. It doesn't fold, so the buttons are always there.

use super::activity_bar::count_dot;
use super::cards::{card, small_icon};
use super::rules_panel::quiet;
use super::*;

/// How wide and high the buttons are, and the room between: nine fit in a
/// row.
const ACTION_WIDTH: f32 = 26.0;
const ACTION_HEIGHT: f32 = 28.0;
const ACTION_GAP: f32 = 3.0;
/// How strongly a button with nothing to do shows.
const OFF: f32 = 0.35;

impl SheetView {
    /// The Actions card.
    pub(crate) fn route_actions_card(&self, cx: &mut Context<Self>) -> Div {
        // While a run is listed, how that's going stands where the Route
        // button does.
        let progress = self
            .candidates_progress(cx)
            .or_else(|| self.improve_progress(cx));
        let route = progress
            .is_none()
            .then(|| self.route_go(cx).into_any_element());
        let buttons: Vec<AnyElement> = route.into_iter().chain(self.other_actions(cx)).collect();
        let row = (!buttons.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(ACTION_GAP))
                .children(buttons)
        });
        card()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Actions"),
            )
            .children(progress)
            .children(self.candidates_section(cx))
            .children(self.improve_section())
            .children(row)
            .children(
                self.swapping_text()
                    .or(self.routing.note().map(str::to_string))
                    .map(quiet),
            )
            .children(self.suggest_section(cx))
    }

    /// The icons after Route, those there's something for.
    fn other_actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // What would change the board, and so drop what Improve has found, is
        // put away until that's kept or put away; but not the Stop of a job
        // going, or a Sketch already there.
        let improving = self.routing.improving().is_some();
        let mut out: Vec<AnyElement> = Vec::new();
        out.extend(self.improve_button(cx));
        out.extend(self.rematch_button(cx));
        if !improving || self.job_going(super::swap_card::SWAPPING) {
            out.extend(self.swap_all_button(cx));
        }
        if !improving || self.routing.sketch().is_some() {
            out.extend(self.sketch_icons(cx));
        }
        out.extend(self.tidy_icons(cx));
        if !improving {
            let routes = self.faulty_routes();
            let faulty = routes.len() + self.faulty_widenings(&routes).len();
            if faulty > 0 {
                let tip = (
                    format!("Fix {faulty} faulty"),
                    "Lay again the tracks Design Check finds fault with, and widen narrow ones.",
                );
                let fix = action_icon(
                    "fix-faulty",
                    Icon::Fix,
                    Look::Wrong(faulty),
                    tip,
                    cx,
                    |this, cx| this.fix_faulty(cx),
                );
                out.push(fix.into_any_element());
            }
        }
        if !self.routing.picked_connections().is_empty() {
            let tip = (
                "Select none".to_string(),
                "Let go of the connections picked in the list.",
            );
            let none = action_icon(
                "route-pick-none",
                Icon::SelectNone,
                Look::Plain,
                tip,
                cx,
                |this, cx| {
                    this.routing.unpick_connections();
                    this.pcb.unpick_pad();
                    cx.notify();
                },
            );
            out.push(none.into_any_element());
        }
        out
    }

    /// **Trim Dead Copper** and **Shorten Tracks**, while there's copper for
    /// them.
    fn tidy_icons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let trim = self.can_trim().then(|| {
            let tip = (
                "Trim Dead Copper".to_string(),
                "Take away copper that connects nothing: loose track ends, lone vias and islands.",
            );
            let act = |this: &mut Self, cx: &mut Context<Self>| this.trim_dead_copper(cx);
            action_icon("trim-copper", Icon::Trim, Look::Plain, tip, cx, act).into_any_element()
        });
        let shorten = self.can_better().then(|| {
            let tip = (
                "Shorten Tracks".to_string(),
                "Lay the selected tracks' routes again where that's shorter, or every route with none selected. Nothing changes until you keep it.",
            );
            let act = |this: &mut Self, cx: &mut Context<Self>| this.start_shorten(cx);
            action_icon("shorten-tracks", Icon::Shorten, Look::Plain, tip, cx, act)
                .into_any_element()
        });
        trim.into_iter().chain(shorten).collect()
    }

    /// **Sketch** and **Paint layer**, blue while in hand, but not while
    /// suggestions show.
    pub(super) fn sketch_icons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.routing.suggesting().is_some() && !self.candidates_listed() {
            return Vec::new();
        }
        let brush = self.routing.sketch().map(|s| s.brush.is_some());
        let look = |painting| match brush == Some(painting) {
            true => Look::Lit,
            false => Look::Plain,
        };
        let tip = (
            "Sketch".to_string(),
            "Drag a rough line across connections, and they're routed along it, side by side.",
        );
        let sketch = action_icon("sketch", Icon::Pencil, look(false), tip, cx, |this, cx| {
            this.toggle_sketch(cx)
        });
        let tip = (
            "Paint layer".to_string(),
            "Brush over laid routes to move them there to the layer in hand.",
        );
        let paint = action_icon(
            "paint-layer",
            Icon::Paint,
            look(true),
            tip,
            cx,
            |this, cx| this.toggle_paint(cx),
        );
        vec![sketch.into_any_element(), paint.into_any_element()]
    }
}

/// How a button that's only an icon looks.
pub(super) enum Look {
    Plain,
    /// Blue: what it starts is going.
    Lit,
    /// Faint: there's nothing for it to do now (its tooltip says why).
    Off,
    /// With how many it would do on its top right corner.
    Count(usize),
    /// The same in pale red: how many are wrong.
    Wrong(usize),
}

/// A button of the Actions card that's only an icon, named by `tip` (its
/// title, and what it does).
pub(super) fn action_icon(
    id: &'static str,
    icon: Icon,
    look: Look,
    (title, help): (String, &'static str),
    cx: &Context<SheetView>,
    act: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let act = std::rc::Rc::new(act);
    let view = cx.entity().downgrade();
    let on = matches!(look, Look::Lit);
    let off = matches!(look, Look::Off);
    let count = match look {
        Look::Count(n) => Some(count_dot(n, palette::COUNT_BG, palette::INK)),
        Look::Wrong(n) => Some(count_dot(n, palette::COUNT_WRONG_BG, palette::COUNT_WRONG)),
        Look::Plain | Look::Lit | Look::Off => None,
    };
    let (edge, ground) = match on {
        true => (palette::ACCENT, palette::ACTIVE_BG_ALT),
        false => (palette::BORDER, palette::WHITE),
    };
    // The border is on a box inside: it's painted after what's in it, so
    // it would run across the count.
    let face = div()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(edge))
        .bg(rgb(ground))
        .child(small_icon(icon, 18.0, rgb(palette::INK)));
    let face = match off {
        true => face.opacity(OFF),
        false => face.hover(|s| s.border_color(rgb(palette::ACCENT))),
    };
    let button = div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(ACTION_WIDTH))
        .h(px(ACTION_HEIGHT))
        // Only an icon shows; say what it is to VoiceOver and the like.
        .role(gpui::Role::Button)
        .aria_label(title.clone())
        .aria_selected(on)
        .tooltip(super::help::help_tip(title, help))
        .child(face)
        .children(count.map(|n| div().absolute().top(px(-5.0)).right(px(-4.0)).child(n)));
    if off {
        return button;
    }
    button
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let act = act.clone();
                move |this, _ev: &MouseDownEvent, _window, cx| {
                    act(this, cx);
                    cx.notify();
                }
            }),
        )
        .on_a11y_action(gpui::AccessibleAction::Click, move |_, _window, cx| {
            let _ = view.update(cx, |this, cx| {
                act(this, cx);
                cx.notify();
            });
        })
}
