//! The PCB's copper layer count in its details, chosen from
//! [`LAYER_COUNTS`] (1, 2, 4 … 32), and how thick each is, from
//! [`COPPER_WEIGHTS`]. Which layers show is the Layers card's
//! business (`layers_panel`).

use super::cards::option_row;
use super::help::help_tip;
use super::rules_panel::quiet;
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::board::LAYER_COUNTS;
use ecad_core::rules::{copper_microns, COPPER_WEIGHTS};
use ecad_core::Board;

impl SheetView {
    /// The "Layers" row: the shared chooser, offering only the counts that
    /// keep every track and zone on a layer the board still has.
    pub(crate) fn layers_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let counts: Vec<u32> = LAYER_COUNTS
            .into_iter()
            .filter(|&count| board.fits_layers(count))
            .collect();
        let blocked = counts.len() < LAYER_COUNTS.len();
        let choices = counts
            .into_iter()
            .map(|count| Choice::text(count.to_string(), count))
            .collect();
        let help = if blocked {
            "How many copper layers the board has. Fewer than those offered would leave copper with no layer."
        } else {
            "How many copper layers the board has."
        };
        let pick = chooser(
            cx,
            "layer-count",
            choices,
            board.layer_count,
            |this, count, cx| this.set_layer_count(count, cx),
        );
        option_row("Layers", pick.tooltip(help_tip("Layers", help)))
    }

    /// Give the board `count` copper layers, if no copper would be lost.
    pub(crate) fn set_layer_count(&mut self, count: u32, cx: &mut Context<Self>) {
        let Some(board) = self.board_ref() else {
            return;
        };
        if board.layer_count == count || !board.fits_layers(count) {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.layer_count = count;
            if !board.layers().contains(&self.routing.layer) {
                self.routing.layer = CopperLayer::Top;
            }
        }
        cx.notify();
    }

    /// The "Copper" row: how thick each layer is, in micrometres. A board
    /// whose file says another thickness has that offered too.
    pub(crate) fn copper_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let current = board.copper_ounces();
        let mut weights = COPPER_WEIGHTS.to_vec();
        if !weights.contains(&current) {
            weights.push(current);
            weights.sort_by(f64::total_cmp);
        }
        let choices = weights
            .into_iter()
            .map(|ounces| Choice::text(copper_microns(ounces).to_string(), ounces))
            .collect();
        let pick = chooser(cx, "copper", choices, current, |this, ounces, cx| {
            this.set_copper(ounces, cx)
        });
        let help = "How thick the copper on each layer is, in micrometres: 35 is 1 oz, 70 is 2 oz. Thicker carries more current, but the fab needs wider tracks and gaps, and it costs more.";
        let row = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(pick.tooltip(help_tip("Copper", help)))
            .child(quiet("µm".into()));
        option_row("Copper", row)
    }

    /// Make the board's copper `ounces` thick.
    pub(crate) fn set_copper(&mut self, ounces: f64, cx: &mut Context<Self>) {
        if self
            .board_ref()
            .is_none_or(|board| board.copper_ounces() == ounces)
        {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.set_copper_ounces(ounces);
        }
        cx.notify();
    }
}
