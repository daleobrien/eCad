//! The PCB details for one selected via or track: its numbers, each editable
//! in place, and for a track the copper layer it is on.

use super::segmented::{action_button, chooser, layer_choices};
use super::*;
use ecad_core::copper_edit::CopperField;
use ecad_core::Board;

impl SheetView {
    /// The via or track selected on its own, if one is.
    fn lone_copper(&self, board: &Board) -> Option<Uuid> {
        let mut ids = self.board_selection.iter();
        let id = *ids.next()?;
        if ids.next().is_some() {
            return None;
        }
        let known =
            board.vias.iter().any(|v| v.id == id) || board.tracks.iter().any(|t| t.id == id);
        known.then_some(id)
    }

    /// The section for a lone selected via or track, if there is one.
    pub(crate) fn copper_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let id = self.lone_copper(board)?;
        let mut content = div().flex().flex_col().gap(px(3.0)).mt(px(6.0));
        let fields = match board.tracks.iter().find(|t| t.id == id) {
            Some(track) => {
                let length: f64 = track.segments().iter().map(|(a, b)| a.distance(*b)).sum();
                content = content
                    .child(heading("Track"))
                    .child(self.net_row(id))
                    .child(div().text_sm().child(format!("{length:.2} mm long")));
                let layers = chooser(
                    cx,
                    "track-layer",
                    layer_choices(&board.layers()),
                    track.layer,
                    move |this, layer, cx| this.set_track_layer(id, layer, cx),
                );
                content = content.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().w(px(90.0)).text_sm().child("Layer"))
                        .child(layers),
                );
                CopperField::for_track(track)
            }
            None => {
                content = content.child(heading("Via")).child(self.net_row(id));
                // Blind and buried vias, on a board with inner layers.
                let via = board.vias.iter().find(|v| v.id == id);
                if let Some(via) = via.filter(|_| board.layer_count >= 4) {
                    let (top, bottom) = via.ends(board.layer_count);
                    content = content.child(
                        div()
                            .text_sm()
                            .text_color(rgb(palette::TEXT_QUIET))
                            .child(via.kind().name()),
                    );
                    for (end, key, label, at) in
                        [(0, "via-from", "From", top), (1, "via-to", "To", bottom)]
                    {
                        let layers = chooser(
                            cx,
                            key,
                            layer_choices(&board.layers()),
                            at,
                            move |this, layer, cx| this.set_via_end(id, end, layer, cx),
                        );
                        content = content.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(div().w(px(90.0)).text_sm().child(label))
                                .child(layers),
                        );
                    }
                }
                CopperField::VIA.to_vec()
            }
        };
        for field in fields {
            content = content.child(self.copper_row(board, id, field, cx));
        }
        if let Some(piece) = self.picked_piece().filter(|piece| piece.id == id) {
            content = content.child(self.piece_details(board, piece, cx));
        }
        content = content
            .child(div().mt(px(6.0)).child(heading("Routing")))
            .child(self.copper_routing(board, id, cx));
        Some(content)
    }

    /// The picked piece of a track: which it is, a width of its own, and
    /// buttons to take it out or split the track where it was picked.
    fn piece_details(&self, board: &Board, piece: TrackPiece, cx: &mut Context<Self>) -> Div {
        let pieces = board
            .tracks
            .iter()
            .find(|t| t.id == piece.id)
            .map_or(0, |t| t.points.len().saturating_sub(1));
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .mt(px(6.0))
            .child(heading("Piece"))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child(format!("{} of {pieces}", piece.index + 1)),
            )
            .child(self.copper_row(board, piece.id, CopperField::PieceWidth(piece.index), cx))
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .mt(px(2.0))
                    .child(action_button(
                        cx,
                        "piece-delete",
                        "Delete",
                        false,
                        |this, cx| {
                            this.delete_track_piece();
                            cx.notify();
                        },
                    ))
                    .child(action_button(
                        cx,
                        "piece-split",
                        "Split here",
                        false,
                        |this, cx| this.split_at_piece(cx),
                    )),
            )
    }

    /// One editable number of via or track `id`.
    fn copper_row(
        &self,
        board: &Board,
        id: Uuid,
        field: CopperField,
        cx: &mut Context<Self>,
    ) -> Div {
        let target = EditTarget::CopperField { id, field };
        self.tab_stop(target, move |this, cx| {
            this.start_copper_edit(id, field, cx)
        });
        let editing = match &self.editing {
            Some(EditState { target: t, buffer }) if *t == target => Some(buffer.clone()),
            _ => None,
        };
        let bg = if editing.is_some() {
            rgb(palette::EDITING_BG)
        } else {
            rgb(palette::WHITE)
        };
        let value = field.value(board, id).unwrap_or_default();
        let spot = FieldSpot::default();
        let shown = edit_text(editing.as_ref(), value, self.caret_on, &spot);
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child(field.label()))
            .child(
                div()
                    .flex_1()
                    .px(px(4.0))
                    .py(px(2.0))
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .rounded(px(FIELD_RADIUS))
                    .bg(bg)
                    .relative()
                    .text_size(px(FIELD_FONT))
                    .child(shown)
                    .child(spot.tracker()),
            )
            .on_mouse_move({
                let spot = spot.clone();
                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                    this.drag_field(target, &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.click_field(target, &spot, ev, window, cx, |this, cx| {
                        this.start_copper_edit(id, field, cx)
                    })
                }),
            )
    }

    /// Start typing a new value for `field` of via or track `id`.
    pub(crate) fn start_copper_edit(
        &mut self,
        id: Uuid,
        field: CopperField,
        cx: &mut Context<Self>,
    ) {
        let Some(value) = self.board_ref().and_then(|board| field.value(board, id)) else {
            return;
        };
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::CopperField { id, field },
            buffer: TextEdit::new(value),
        });
        cx.notify();
    }

    /// Move track `id` to copper `layer`.
    /// Move via `id`'s top end (`end` 0) or bottom end (1) to `layer`.
    fn set_via_end(&mut self, id: Uuid, end: usize, layer: CopperLayer, cx: &mut Context<Self>) {
        let Some(board) = self.board_ref() else {
            return;
        };
        let count = board.layer_count;
        let Some(mut via) = board.vias.iter().find(|v| v.id == id).cloned() else {
            return;
        };
        let before = via.span;
        if !via.set_end(end, layer, count) || via.span == before {
            return;
        }
        self.push_undo();
        if let Some(v) = self
            .board_mut()
            .and_then(|board| board.vias.iter_mut().find(|v| v.id == id))
        {
            v.span = via.span;
        }
        cx.notify();
    }

    pub(crate) fn set_track_layer(&mut self, id: Uuid, layer: CopperLayer, cx: &mut Context<Self>) {
        let unchanged = self
            .board_ref()
            .and_then(|board| board.tracks.iter().find(|t| t.id == id))
            .is_none_or(|track| track.layer == layer);
        if unchanged {
            return;
        }
        self.push_undo();
        if let Some(track) = self
            .board_mut()
            .and_then(|board| board.tracks.iter_mut().find(|t| t.id == id))
        {
            track.layer = layer;
        }
        cx.notify();
    }
}

impl SheetView {
    /// Which net track or via `id` is on.
    fn net_row(&self, id: Uuid) -> Div {
        let derived = self.derived();
        let name = self
            .copper_net(id)
            .and_then(|n| derived.netlist.nets.get(n))
            .map_or_else(|| "No net".to_string(), |n| n.name.clone());
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(90.0)).text_sm().child("Net"))
            .child(div().text_sm().font_weight(FontWeight::BOLD).child(name))
    }
}

fn heading(title: &'static str) -> Div {
    div().text_sm().font_weight(FontWeight::BOLD).child(title)
}
