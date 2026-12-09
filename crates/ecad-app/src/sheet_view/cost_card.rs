//! Cost and lead-time hints (P9): the board's **Cost and lead time** card,
//! and a line in the Connections card, so what adding a layer would mean
//! is in view while routing ([`ecad_core::cost`]). A rough guide relative
//! to a basic two-layer board, not a quote.

use super::cards::card;
use super::rules_panel::quiet;
use super::*;
use ecad_core::cost::{Features, Hints};

impl SheetView {
    /// The board's hints, if there's a board.
    fn cost_hints(&self) -> Option<Hints> {
        let page = self.drawing.board_page_index()?;
        let board = self.drawing.pages[page].board.as_ref()?;
        let derived = self.derived();
        let drills: Vec<f64> = derived
            .copper
            .as_ref()
            .map(|c| {
                c.pads
                    .iter()
                    .filter(|p| !p.unplated)
                    .filter_map(|p| p.drill)
                    .collect()
            })
            .unwrap_or_default();
        Some(Hints::new(&Features::of(board, drills)))
    }

    /// The board's Cost and lead time card.
    pub(crate) fn cost_card(&self) -> Option<Div> {
        let hints = self.cost_hints()?;
        let mut out = card()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Cost and lead time"),
            )
            .child(div().text_sm().child(format!(
                "{} layers: {}",
                hints.layers,
                hints.now.summary()
            )));
        if hints.now.reasons.is_empty() {
            out = out.child(quiet("A basic board: nothing adds to it.".into()));
        } else {
            out = out.child(quiet(hints.now.reasons.join(" · ")));
        }
        out = out.child(quiet(hints.more_text()));
        if let Some(fewer) = hints.fewer_text() {
            out = out.child(quiet(fewer));
        }
        Some(
            out.child(quiet(
                "A rough guide: ×1.0 is a two-layer board up to 100 × 100 mm, days \
             are making time. Not a quote."
                    .into(),
            )),
        )
    }

    /// The Connections card's line: now, and with two layers more.
    pub(crate) fn cost_line(&self) -> Option<Div> {
        let hints = self.cost_hints()?;
        Some(quiet(format!(
            "To make: {} · {} layers {}",
            hints.now.summary(),
            hints.more.0,
            hints.more.1.summary()
        )))
    }
}
