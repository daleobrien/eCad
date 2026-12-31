//! Clicking through what lies in one place on the board. The first click
//! picks what's on top; each click there again picks the next thing under
//! it, whatever it is (a part, a via or track, a text, the board's edge, a
//! pour, a keep-out), and after the last the first again. A drag never
//! moves on: it takes hold of what the press does (`board_input.rs`).

use super::*;

/// Something on the board a click can pick.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum BoardPick {
    /// One that goes in the selection: a footprint, a track, a via, a text
    /// or a draft.
    Item(Uuid),
    /// The board's own outline.
    Outline,
    Pour(Uuid),
    Keepout(Uuid),
}

impl SheetView {
    /// Everything at `bp`, in the order clicks pick it: copper comes before
    /// the footprints it runs over, but after one with a pad there.
    pub(crate) fn board_stack_at(&self, bp: Pt) -> Vec<BoardPick> {
        let mut items: Vec<Uuid> = Vec::new();
        items.extend(self.board_draft_at(bp));
        items.extend(self.board_text_at(bp));
        let (copper, parts) = (self.board_coppers_at(bp), self.board_placements_at(bp));
        if self.board_pad_at(bp).is_some() {
            items.extend(parts.into_iter().chain(copper));
        } else {
            items.extend(copper.into_iter().chain(parts));
        }
        // A text on the far face, under all those.
        for text in self.board_texts_at(bp) {
            if !items.contains(&text) {
                items.push(text);
            }
        }
        let mut stack: Vec<BoardPick> = items.into_iter().map(BoardPick::Item).collect();
        if !self.board_is_endless() && self.board_edge_at(bp) {
            stack.push(BoardPick::Outline);
        }
        stack.extend(self.pours_at(bp).into_iter().map(BoardPick::Pour));
        stack.extend(self.keepouts_at(bp).into_iter().map(BoardPick::Keepout));
        stack
    }

    /// The one thing picked on the board, if just one is.
    pub(crate) fn board_picked(&self) -> Option<BoardPick> {
        let mut ids = self.pcb.selection.iter();
        match (ids.next(), ids.next()) {
            (Some(&id), None) => Some(BoardPick::Item(id)),
            (Some(_), Some(_)) => None,
            _ if self.pcb.outline_selected => Some(BoardPick::Outline),
            _ => (self.pcb.picked_keepout.map(BoardPick::Keepout))
                .or(self.pcb.picked_pour.map(BoardPick::Pour)),
        }
    }

    /// What a click at `bp` picks in place of `picked`: the next thing under
    /// it, or from the last the first. `None` when there's nothing else, or
    /// `picked` isn't there.
    pub(crate) fn board_next_under(&self, picked: BoardPick, bp: Pt) -> Option<BoardPick> {
        let stack = self.board_stack_at(bp);
        let at = stack.iter().position(|&other| other == picked)?;
        Some(stack[(at + 1) % stack.len()]).filter(|&next| next != picked)
    }

    /// Whether what the press took hold of has stayed where it was, so
    /// letting go now is a click. The handles of a pour, a keep-out, the
    /// outline and a footprint's turn don't count: a click on one keeps it.
    pub(crate) fn board_press_was_click(&self) -> bool {
        match self.pcb.drag {
            BoardDrag::Idle => true,
            BoardDrag::Move { recorded, .. }
            | BoardDrag::AreaMove { recorded, .. }
            | BoardDrag::TrackPiece { recorded, .. }
            | BoardDrag::TrackCorner { recorded, .. }
            | BoardDrag::Via { recorded, .. } => !recorded,
            BoardDrag::Band { origin, current } => origin.distance(current) < 1e-6,
            BoardDrag::Nudge { grab, at, .. } => !self.dragged_far(grab, at),
            BoardDrag::Turn { .. } | BoardDrag::Corner { .. } | BoardDrag::PourCorner { .. } => {
                false
            }
        }
    }

    /// Pick `pick` alone, as a click on it at `bp` with nothing over it
    /// would.
    pub(crate) fn pick_on_board(&mut self, pick: BoardPick, bp: Pt) {
        self.pcb.selection.clear();
        self.pcb.pad = None;
        self.pcb.track_piece = None;
        self.pcb.outline_selected = false;
        self.pcb.picked_pour = None;
        self.pcb.picked_keepout = None;
        match pick {
            BoardPick::Item(id) => {
                self.pcb.selection.insert(id);
                self.pcb.pad = self.board_pad_of(id, bp);
                self.show_properties();
            }
            BoardPick::Outline => self.pcb.outline_selected = true,
            BoardPick::Pour(id) => self.show_pour(id),
            BoardPick::Keepout(id) => {
                self.pcb.picked_keepout = Some(id);
                self.show_properties();
            }
        }
    }
}
