//! The PCB's copper layer count, chosen in its details from
//! [`LAYER_COUNTS`]: 1, 2, 4 … 32 layers.

use super::*;
use ecad_core::board::LAYER_COUNTS;
use ecad_core::Board;

impl SheetView {
    /// The "Layers" rows: one button per count. A count that would leave a
    /// track or zone without its layer is greyed out.
    pub(crate) fn layers_row(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let mut buttons = div().flex().flex_wrap().items_center().gap(px(4.0));
        let mut blocked = false;
        for count in LAYER_COUNTS {
            if board.fits_layers(count) {
                let active = board.layer_count == count;
                buttons = buttons.child(tool_button(
                    cx,
                    &count.to_string(),
                    active,
                    move |this, cx| this.set_layer_count(count, cx),
                ));
            } else {
                blocked = true;
                buttons = buttons.child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .text_color(rgb(0xb4b4b4))
                        .child(count.to_string()),
                );
            }
        }
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(div().text_sm().child("Copper layers"))
            .child(buttons);
        if blocked {
            column = column.child(
                div()
                    .text_xs()
                    .text_color(rgb(0x707070))
                    .child("Greyed counts would drop layers that have copper."),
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
}
