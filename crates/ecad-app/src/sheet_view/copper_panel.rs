//! The PCB details for one selected via or track, laid out by
//! `docs/panel-design.md`: a card of its numbers and layers, one for a
//! track's picked piece, Actions ([`super::track_routing`]), what a track is
//! electrically ([`super::electrical_card`]), and its corners, folded away
//! at first.

use super::details_card::{detail_row, layer_pick, pair_row, pair_row_after, NUMBER_W};
use super::help::help_tip;
use super::rules_panel::quiet;
use super::scroll_box::{scroll_box, BAR_ROOM};
use super::*;
use ecad_core::copper_edit::CopperField;
use ecad_core::{Board, Track, Via};

/// The most the Corners card's list takes, before it scrolls: five corners
/// and some of the next, to show there are more.
const CORNERS_H: f32 = 186.0;
/// The room for a corner's number: little, so its place fits beside the bar.
const CORNER_W: f32 = 22.0;
/// The most corners that fit in it.
const CORNERS_SHOWN: usize = 5;
/// The most it lists: a board's edge brought in can have thousands.
const CORNERS_MOST: usize = 200;

impl SheetView {
    /// The via or track selected on its own, if one is.
    fn lone_copper(&self, board: &Board) -> Option<Uuid> {
        let id = self.pcb.lone_selected()?;
        let known =
            board.vias.iter().any(|v| v.id == id) || board.tracks.iter().any(|t| t.id == id);
        known.then_some(id)
    }

    /// The cards for a lone selected via or track, if there is one: what it
    /// is, a track's picked piece, Actions, then what a track is electrically
    /// and its corners.
    pub(crate) fn copper_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let id = self.lone_copper(board)?;
        let cards = div().flex().flex_col().gap(px(3.0));
        let Some(track) = board.tracks.iter().find(|t| t.id == id) else {
            let via = board.vias.iter().find(|v| v.id == id)?;
            return Some(
                cards
                    .child(self.via_card(board, via, cx))
                    .child(self.copper_actions(board, id, None, cx)),
            );
        };
        let piece = self.picked_piece().filter(|piece| piece.id == id);
        Some(
            cards
                .child(self.track_card(board, track, cx))
                .children(piece.map(|piece| self.piece_card(board, track, piece, cx)))
                .child(self.copper_actions(board, id, piece, cx))
                .children(self.electrical_card(board, track, cx))
                .child(self.corners_card(board, track, cx)),
        )
    }

    /// `track` as it's made: its corners rounded, if the board's are.
    pub(super) fn made_track(&self, track: &Track) -> Track {
        let derived = self.derived();
        let made = derived.made().map(|copper| &copper.tracks);
        made.and_then(|tracks| tracks.iter().find(|t| t.id == track.id))
            .unwrap_or(track)
            .clone()
    }

    /// A track's card: its layer and width, and at the foot how long it is.
    fn track_card(&self, board: &Board, track: &Track, cx: &mut Context<Self>) -> Div {
        let id = track.id;
        let (card, open) =
            self.details_card("track-card", "Track", Some(self.net_name_of(id)), None, cx);
        if !open {
            return card;
        }
        let length: f64 = self
            .made_track(track)
            .segments()
            .iter()
            .map(|(a, b)| a.distance(*b))
            .sum();
        let layers = layer_pick(
            cx,
            "track-layer",
            &board.layers(),
            track.layer,
            move |this, layer, cx| this.set_track_layer(id, layer, cx),
        );
        let width = self.copper_number(board, id, CopperField::Width, cx);
        card.child(detail_row("Layer", layers))
            .child(detail_row("Width", width).child(quiet("mm".into())))
            .child(quiet(format!(
                "{length:.2} mm long · {}",
                self.copper_laid(board, id)
            )))
    }

    /// The card of a track's picked piece: a width of its own.
    fn piece_card(
        &self,
        board: &Board,
        track: &Track,
        piece: TrackPiece,
        cx: &mut Context<Self>,
    ) -> Div {
        let pieces = track.points.len().saturating_sub(1);
        let title = format!("Piece {} of {pieces}", piece.index + 1);
        let (card, open) = self.details_card("piece-card", title, None, None, cx);
        if !open {
            return card;
        }
        let width = self.copper_number(board, piece.id, CopperField::PieceWidth(piece.index), cx);
        card.child(detail_row("Width", width).child(quiet("mm".into())))
    }

    /// Where each of a track's corners is, a row each, scrolling in the card
    /// when there are many.
    fn corners_card(&self, board: &Board, track: &Track, cx: &mut Context<Self>) -> Div {
        self.corner_list(track.points.len(), cx, |n, cx| {
            (
                self.copper_box(board, track.id, CopperField::CornerX(n), cx),
                self.copper_box(board, track.id, CopperField::CornerY(n), cx),
            )
        })
    }

    /// A folded card of `count` corners, a row each with the boxes `place`
    /// gives for its X and Y.
    pub(super) fn corner_list(
        &self,
        count: usize,
        cx: &mut Context<Self>,
        place: impl Fn(usize, &mut Context<Self>) -> (Stateful<Div>, Stateful<Div>),
    ) -> Div {
        let (card, open) =
            self.details_card("corners-card", "Corners", None, Some(count.to_string()), cx);
        if !open {
            return card;
        }
        let over = count > CORNERS_SHOWN;
        let mut rows = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .when(over, |d| d.pr(px(BAR_ROOM)));
        for n in 0..count.min(CORNERS_MOST) {
            let (x, y) = place(n, cx);
            rows = rows.child(pair_row_after((n + 1).to_string(), CORNER_W, x, ",", y));
        }
        if count > CORNERS_MOST {
            rows = rows.child(quiet(format!("and {} more", count - CORNERS_MOST)));
        }
        let handle = &self.pcb.corners_scroll();
        let list = div()
            .id("corners-scroll")
            .max_h(px(CORNERS_H))
            .overflow_y_scroll()
            .track_scroll(handle)
            .child(rows);
        card.child(scroll_box(list, handle))
    }

    /// A via's card: where it is, its size, and on a board with inner layers
    /// the two it goes between.
    fn via_card(&self, board: &Board, via: &Via, cx: &mut Context<Self>) -> Div {
        let id = via.id;
        let (mut card, open) =
            self.details_card("via-card", "Via", Some(self.net_name_of(id)), None, cx);
        if !open {
            return card;
        }
        let x = self.copper_box(board, id, CopperField::X, cx);
        let y = self.copper_box(board, id, CopperField::Y, cx);
        card = card.child(pair_row("Position", x, ",", y));
        for (name, field) in [
            ("Diameter", CopperField::Diameter),
            ("Drill", CopperField::Drill),
        ] {
            let number = self.copper_number(board, id, field, cx);
            card = card.child(detail_row(name, number).child(quiet("mm".into())));
        }
        let laid = self.copper_laid(board, id);
        // Blind and buried vias need inner layers.
        if board.layer_count < 4 {
            return card.child(quiet(sentence(laid)));
        }
        let (top, bottom) = via.ends(board.layer_count);
        for (end, key, name, at) in [(0, "via-from", "From", top), (1, "via-to", "To", bottom)] {
            let layers = layer_pick(cx, key, &board.layers(), at, move |this, layer, cx| {
                this.set_via_end(id, end, layer, cx)
            });
            card = card.child(detail_row(name, layers));
        }
        card.child(quiet(format!("{} · {laid}", via.kind().name())))
    }

    /// The box `field` of via or track `id` is typed in.
    fn copper_box(
        &self,
        board: &Board,
        id: Uuid,
        field: CopperField,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let key: ElementId = match field {
            CopperField::X => "copper-x".into(),
            CopperField::Y => "copper-y".into(),
            CopperField::Diameter => "copper-diameter".into(),
            CopperField::Drill => "copper-drill".into(),
            CopperField::Width => "copper-width".into(),
            CopperField::CornerX(n) => ("copper-corner-x", n).into(),
            CopperField::CornerY(n) => ("copper-corner-y", n).into(),
            CopperField::PieceWidth(_) => "copper-piece-width".into(),
        };
        self.edit_box(
            key,
            EditTarget::CopperField { id, field },
            field.value(board, id).unwrap_or_default(),
            cx,
            move |this, cx| this.start_copper_edit(id, field, cx),
        )
        .tooltip(help_tip(field.label(), "In millimetres."))
    }

    /// [`Self::copper_box`], as wide as a number needs.
    fn copper_number(
        &self,
        board: &Board,
        id: Uuid,
        field: CopperField,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.copper_box(board, id, field, cx)
            .flex_none()
            .w(px(NUMBER_W))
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
        self.schematic.end_drag();
        self.typing
            .begin(EditTarget::CopperField { id, field }, TextEdit::new(value));
        cx.notify();
    }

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

    /// Move track `id` to copper `layer`.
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
    /// The name of the net track or via `id` is on.
    fn net_name_of(&self, id: Uuid) -> String {
        let derived = self.derived();
        self.copper_net(id)
            .and_then(|n| derived.netlist.nets.get(n))
            .map_or_else(|| "No net".to_string(), |n| n.name.clone())
    }
}

/// `text` with a capital first.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}
