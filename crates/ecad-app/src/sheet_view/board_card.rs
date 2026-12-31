//! The Layers activity's Board card: what's set once for a board. Its scale
//! and size, copper layers and their thickness, how new parts are placed, teardrops, rounded
//! corners and expanded tracks, a row each, and at the foot what it's made of and how much is on it, which
//! aren't set here.

use super::cards::{card, fold_heading, option_row, summary};
use super::help::help_tip;
use super::rules_panel::quiet;
use super::*;

/// The room for the scale.
const SCALE_W: f32 = 70.0;

impl SheetView {
    /// The Board card.
    pub(crate) fn board_card(&self, board: &ecad_core::Board, cx: &mut Context<Self>) -> Div {
        let open = self.open.board;
        let bounds = board.outline_bounds();
        let size = format!(
            "{} × {} mm, {} layers",
            bounds.w, bounds.h, board.layer_count
        );
        let card = card().gap(px(6.0)).child(fold_heading(
            "board-settings",
            open,
            "Board",
            Some(summary(size)),
            None,
            cx,
            |this| this.open.board = !this.open.board,
        ));
        if !open {
            return card;
        }
        // As wide as the size's, a short number too.
        let scale =
            div()
                .flex()
                .w(px(SCALE_W))
                .child(self.board_field(BoardField::Scale, board.scale, cx));
        let size = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(self.board_field(BoardField::Width, bounds.w, cx))
            .child(quiet("×".into()))
            .child(self.board_field(BoardField::Height, bounds.h, cx))
            .child(quiet("mm".into()));
        let made = format!(
            "{:.2} mm thick · {} mask · {}",
            board.thickness,
            board.mask_colour.to_lowercase(),
            board.finish
        );
        let count = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        let holds = [
            count(board.placements.len(), "footprint"),
            count(board.tracks.len(), "track"),
            count(board.vias.len(), "via"),
        ]
        .join(" · ");
        card.child(option_row("Size", size))
            .child(option_row("Scale", scale))
            .child(self.layers_row(board, cx))
            .child(self.copper_row(board, cx))
            .child(self.placing_row(board, cx))
            .child(self.teardrops_row(board, cx))
            .child(self.corners_row(board, cx))
            .child(self.expand_row(board, cx))
            .child(quiet(made))
            .child(quiet(holds))
    }

    /// A number of the board's to type in.
    fn board_field(&self, field: BoardField, value: f64, cx: &mut Context<Self>) -> Stateful<Div> {
        let editing_buffer = self.editing.as_ref().and_then(|state| match &state.target {
            EditTarget::BoardField(f) if *f == field => Some(state.buffer.clone()),
            _ => None,
        });
        let bg = if editing_buffer.is_some() {
            palette::EDITING_BG
        } else {
            palette::WHITE
        };
        let spot = FieldSpot::default();
        let shown = edit_text(
            editing_buffer.as_ref(),
            value.to_string(),
            self.caret_on,
            &spot,
        );
        self.tab_stop(EditTarget::BoardField(field), move |this, cx| {
            this.start_board_field_edit(field, cx)
        });
        div()
            .id(field.label())
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .px(px(4.0))
            .py(px(2.0))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .rounded(px(FIELD_RADIUS))
            .bg(rgb(bg))
            .relative()
            .text_size(px(FIELD_FONT))
            .tooltip(help_tip(field.label(), field.help()))
            .child(shown)
            .child(spot.tracker())
            .on_mouse_move({
                let spot = spot.clone();
                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                    this.drag_field(EditTarget::BoardField(field), &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.click_field(
                        EditTarget::BoardField(field),
                        &spot,
                        ev,
                        window,
                        cx,
                        |this, cx| this.start_board_field_edit(field, cx),
                    )
                }),
            )
    }
}
