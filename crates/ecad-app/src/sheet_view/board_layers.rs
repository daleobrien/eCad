//! The PCB's layers in its details: the copper layer count, chosen from
//! [`LAYER_COUNTS`] (1, 2, 4 … 32), and which footprint layers show besides
//! the silkscreen.

use super::segmented::{chooser, toggles, Choice};
use super::*;
use ecad_core::board::LAYER_COUNTS;
use ecad_core::{Board, FootprintLayer};

/// The footprint layers that can be shown or hidden, in the order offered.
pub(crate) const SHOWABLE: [FootprintLayer; 3] = [
    FootprintLayer::Fab,
    FootprintLayer::Courtyard,
    FootprintLayer::User,
];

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
        let mut column = div().flex().flex_col().gap(px(2.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(90.0)).text_sm().child("Layers"))
                .child(chooser(
                    cx,
                    "layer-count",
                    choices,
                    board.layer_count,
                    |this, count, cx| this.set_layer_count(count, cx),
                )),
        );
        if blocked {
            column = column.child(
                div()
                    .text_xs()
                    .text_color(rgb(0x707070))
                    .child("Fewer layers would leave copper with no layer."),
            );
        }
        column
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
            if !board.layers().contains(&self.route_layer) {
                self.route_layer = CopperLayer::Top;
            }
        }
        cx.notify();
    }

    /// The "Show" row: the footprint layers drawn besides the silkscreen.
    pub(crate) fn shown_layers_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = SHOWABLE
            .into_iter()
            .map(|layer| {
                let (label, tip) = match layer {
                    FootprintLayer::Fab => ("Fab", "The parts' outlines, for assembly"),
                    FootprintLayer::Courtyard => {
                        ("Courtyard", "The area kept clear round each part")
                    }
                    _ => ("Notes", "The footprints' user drawing and notes"),
                };
                (
                    Choice::text(label, layer).tip(tip),
                    self.board_layers.contains(&layer),
                )
            })
            .collect();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child("Show"))
            .child(toggles(
                cx,
                "board-shown-layers",
                choices,
                |this, layer, cx| {
                    if !this.board_layers.remove(&layer) {
                        this.board_layers.insert(layer);
                    }
                    cx.notify();
                },
            ))
    }
}
