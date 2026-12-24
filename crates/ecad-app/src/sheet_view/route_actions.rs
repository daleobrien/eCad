//! The Route activity's Actions card, between Options and Connections:
//! every button that does something to the whole board or what's picked.
//! The Route button ([`super::route_button`]), or while a run is listed how
//! that's going, with its own buttons ([`super::candidates_card`],
//! [`super::improve_card`]); Re-route to match ([`super::rematch_row`]),
//! Fix faulty, Swap all, Sketch, Paint layer and Select none; and what came
//! of the last one. A button for one swap, nudge or length stays on its row
//! in Connections. It doesn't fold, so the buttons are always there.

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::{action_button, action_button_at};
use super::*;

impl SheetView {
    /// The Actions card.
    pub(crate) fn route_actions_card(&self, cx: &mut Context<Self>) -> Div {
        // While a run is listed, how that's going stands where the Route
        // button does.
        let top = self
            .candidates_progress(cx)
            .or_else(|| self.improve_progress(cx))
            .map(IntoElement::into_any_element)
            .unwrap_or_else(|| self.route_go(cx));
        card()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Actions"),
            )
            .child(top)
            .children(self.candidates_section(cx))
            .children(self.improve_section())
            .children(self.rematch_row(cx))
            .children(self.other_actions(cx))
            .children(self.swapping_text().or(self.lay_note.clone()).map(quiet))
            .children(self.suggest_section(cx))
    }

    /// The buttons under Route's, those there's something for.
    fn other_actions(&self, cx: &mut Context<Self>) -> Option<Div> {
        // What would change the board, and so drop what Improve has found, is
        // put away until that's kept or put away; but not the Stop of a job
        // going, or a Sketch already there.
        let improving = self.improving.is_some();
        let mut out: Vec<AnyElement> = Vec::new();
        if !self.picked_connections.is_empty() {
            let none = action_button(cx, "route-pick-none", "Select none", false, |this, cx| {
                this.picked_connections.clear();
                this.board_pad = None;
                cx.notify();
            });
            out.push(none.into_any_element());
        }
        if !improving {
            let routes = self.faulty_routes();
            let faulty = routes.len() + self.faulty_widenings(&routes).len();
            if faulty > 0 {
                let label = format!("Fix {faulty} faulty");
                let fix = action_button_at(cx, "fix-faulty", 0, label, false, |this, cx| {
                    this.fix_faulty(cx)
                })
                .tooltip(super::help::help_tip(
                    "Fix faulty",
                    "Lay again the tracks Design Check finds fault with, and widen narrow ones.",
                ));
                out.push(fix.into_any_element());
            }
        }
        if !improving || self.job_going(super::swap_card::SWAPPING) {
            out.extend(self.swap_all_button(cx));
        }
        if !improving || self.sketch.is_some() {
            out.extend(self.sketch_buttons(cx));
        }
        (!out.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .children(out)
        })
    }
}
