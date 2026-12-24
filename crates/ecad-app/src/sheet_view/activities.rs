//! Each activity's body (see [`crate::activity`]): today's workflow cards,
//! called unchanged. The left panel shows the chosen one.

use super::rules_panel::quiet;
use super::*;
use crate::activity::Activity;

impl SheetView {
    /// What activity `a` shows, or a quiet line saying where it is when
    /// there's nothing to show now.
    pub(crate) fn activity_body(&mut self, a: Activity, cx: &mut Context<Self>) -> AnyElement {
        match a {
            Activity::Library => return self.library_body(cx),
            // Design Check's list, then the rules (a board's).
            Activity::Check => {
                let list = self.check_content(cx);
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(list)
                    .children(self.activity_card(a, cx))
                    .into_any_element();
            }
            _ => {}
        }
        let mut body = div().flex().flex_col().gap(px(3.0));
        // The Layers card is pinned above the Board tab today; the activity
        // holds it with the board's settings.
        if a == Activity::Layers {
            body = body.children(self.layers_card(cx));
        }
        match self.activity_card(a, cx) {
            Some(card) => body.child(card),
            None => body.child(quiet(activity_empty(a).to_string())),
        }
        .into_any_element()
    }

    /// The cards of activity `a`, if it has any to show now.
    pub(crate) fn activity_card(&self, a: Activity, cx: &mut Context<Self>) -> Option<AnyElement> {
        let board = self.board_ref();
        let card = match a {
            // The library and Check's list are drawn by `activity_body`:
            // only the rules card is here.
            Activity::Library => return None,
            Activity::Check => self.rules_card(board?, cx),
            Activity::Layers => div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(div().font_weight(FontWeight::BOLD).child("Board"))
                .child(self.board_settings(board?, cx)),
            Activity::Cost => self.cost_card()?,
            Activity::Route => {
                board?;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(self.routing_options_card(cx))
                    .child(self.route_actions_card(cx))
                    .child(self.connections_card(cx))
                    .children(self.swapped_card(cx))
            }
            Activity::Pours => self.pours_card(board?, cx),
            // Annotate's preview, while open, else Tidy Sheet's.
            Activity::Tidy => self.annotate_card(cx).or_else(|| self.tidy_card(cx))?,
            Activity::Variants => self.variants_card(cx),
            Activity::Changes => self.compare_card(cx)?,
            Activity::History => self.timeline_card(cx)?,
            // The calculators are the selected part's circuits'.
            Activity::Calculators => self.calculator_card(self.lone_selected()?)?,
        };
        Some(card.into_any_element())
    }

    /// The one schematic item selected, if just one is.
    fn lone_selected(&self) -> Option<Uuid> {
        let mut ids = self.selection.iter();
        match (ids.next(), ids.next()) {
            (Some(id), None) => Some(*id),
            _ => None,
        }
    }
}

/// What an activity with nothing to show says.
fn activity_empty(a: Activity) -> &'static str {
    match a {
        Activity::Library | Activity::Check => "",
        Activity::Layers | Activity::Route | Activity::Pours => "No PCB on this page.",
        Activity::Cost => "No cost hints for this board.",
        Activity::Tidy => "Edit ▸ Annotate Parts… or Tidy Sheet… opens here.",
        Activity::Variants => "No variants.",
        Activity::Changes => "File ▸ Compare With… shows the changes here.",
        Activity::History => "Edit ▸ History… shows the timeline here.",
        Activity::Calculators => "Select a part in a known circuit to see its values.",
    }
}
