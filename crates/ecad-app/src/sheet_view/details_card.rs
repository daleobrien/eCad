//! The pieces the PCB's right-hand details are built from: cards that fold,
//! rows with a narrower name than the left panels' (this one is 280 px
//! wide), two numbers on a row, a layer picked, and the Actions card. How
//! they go together: `docs/panel-design.md`.

use super::cards::{card, fold_heading, named_row, summary};
use super::rules_panel::quiet;
use super::segmented::{chooser, layer_choices, stepped, Choice};
use super::*;

/// The room a row's name takes: four layers fit side by side after it.
const NAME_W: f32 = 66.0;
/// The room for a number on its own.
pub(super) const NUMBER_W: f32 = 64.0;
/// The most room a heading's fact (a net's name, say) takes.
const FACT_W: f32 = 150.0;
/// The most layers there's room for side by side after a row's name.
const MOST_LAYERS: usize = 4;

/// A row of a details card: its name, then its control.
pub(super) fn detail_row(name: impl Into<String>, pick: impl IntoElement) -> Div {
    named_row(name, NAME_W, pick)
}

/// Two numbers in millimetres on one row, `between` them a comma for a place
/// or × for a size.
pub(super) fn pair_row(
    name: impl Into<String>,
    first: Stateful<Div>,
    between: &'static str,
    second: Stateful<Div>,
) -> Div {
    pair_row_after(name, NAME_W, first, between, second)
}

/// [`pair_row`] with `width` for its name.
pub(super) fn pair_row_after(
    name: impl Into<String>,
    width: f32,
    first: Stateful<Div>,
    between: &'static str,
    second: Stateful<Div>,
) -> Div {
    named_row(name, width, first.flex_1().min_w(px(0.0)))
        .child(quiet(between.into()))
        .child(second.flex_1().min_w(px(0.0)))
        .child(quiet("mm".into()))
}

/// One of `layers` to pick: side by side, or a stepper with more than
/// there's room for.
pub(super) fn layer_pick(
    cx: &Context<SheetView>,
    name: &'static str,
    layers: &[CopperLayer],
    current: CopperLayer,
    on: impl Fn(&mut SheetView, CopperLayer, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    if layers.len() <= MOST_LAYERS {
        return chooser(cx, name, layer_choices(layers), current, on);
    }
    let choices = layers
        .iter()
        .map(|&layer| Choice::text(layer.title(), layer))
        .collect();
    stepped(cx, name, choices, current, on)
}

/// A card of actions: `buttons`, all icons, in a row.
pub(super) fn actions_card(buttons: Vec<AnyElement>) -> Div {
    let row = div().flex().flex_wrap().gap(px(3.0));
    card()
        .gap(px(6.0))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Actions"),
        )
        .children((!buttons.is_empty()).then(|| row.children(buttons)))
}

impl SheetView {
    /// A card named `title` that folds, and whether it's open: with a `fact`
    /// at the right of its heading, and `folded` there only while it's shut.
    /// `id` keeps its fold apart from the others'.
    pub(super) fn details_card(
        &self,
        id: &'static str,
        title: impl std::fmt::Display,
        fact: Option<String>,
        folded: Option<String>,
        cx: &Context<Self>,
    ) -> (Div, bool) {
        let open = !self.open.details_shut.contains(id);
        let fact = fact.map(|fact| {
            div()
                .min_w(px(0.0))
                .max_w(px(FACT_W))
                .child(summary(fact))
                .into_any_element()
        });
        let heading = fold_heading(
            id,
            open,
            title,
            folded.map(summary),
            fact,
            cx,
            move |this| {
                if !this.open.details_shut.remove(id) {
                    this.open.details_shut.insert(id);
                }
            },
        );
        (card().gap(px(6.0)).child(heading), open)
    }

    /// The details' Actions card: `buttons`, `note` under them, and what came
    /// of the last one. Suggestions, while they show, are in a card under it.
    pub(super) fn details_actions(
        &self,
        buttons: Vec<AnyElement>,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let actions = actions_card(buttons)
            .children(note.map(quiet))
            .children(self.routing.note().map(str::to_string).map(quiet));
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(actions)
            .children(self.suggest_section(cx))
    }
}
