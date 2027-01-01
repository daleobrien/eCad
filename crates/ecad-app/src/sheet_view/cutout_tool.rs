//! Cut-outs: holes cut in the board (see [`ecad_core::board_edge`]). Edit ▸
//! Draw Cut-out draws one as the Pour tool draws a pour, by clicking its
//! corners, or drags out a circle from its middle. Clicking in one, or on its
//! edge, picks it, and a drag from inside moves it; its card and corners are as
//! the board's own (`edge_card.rs`).

use super::*;
use ecad_core::edge_edit::{self, EdgeId};
use ecad_core::{Corner, Cutout};

/// The smallest circle a drag makes, millimetres across: less is a click.
const LEAST_ROUND: f64 = 0.4;

impl SheetView {
    /// Start drawing a cut-out (or stop).
    pub(crate) fn toggle_cutout_tool(&mut self, cx: &mut Context<Self>) {
        if self.board_ref().is_none() || self.board_is_endless() {
            return;
        }
        if let Some(Outlined::Cutout { .. }) = self.hand.tool().outlining() {
            self.hand.put_down();
            cx.notify();
        } else {
            self.start_outline(Outlined::Cutout { round: false }, cx);
        }
    }

    /// Cut a hole with `corners`, and pick it; its tool is put down. If it
    /// can't be cut, say why and leave it to be changed.
    pub(super) fn finish_cutout(&mut self, corners: Vec<Corner>, cx: &mut Context<Self>) {
        cx.notify();
        if let Err(refused) = edge_edit::check(&corners) {
            self.notice(refused.to_string());
            return;
        }
        let mut cutout = Cutout::new(Vec::new());
        cutout.set_corners(corners);
        let id = cutout.id;
        self.hand.put_down();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.cutouts.push(cutout);
        }
        self.pcb.select_edge(EdgeId::Cutout(id));
        self.panels.show_properties();
    }

    /// The button's let go: a circle dragged out is done, and a click was
    /// only the first corner.
    pub(super) fn finish_round_cutout(&mut self, cx: &mut Context<Self>) {
        let round = self.hand.tool().round_cutout();
        self.hand.hold_round(false);
        if let Some((centre, radius)) = round.filter(|(_, r)| r * 2.0 >= LEAST_ROUND) {
            self.finish_cutout(edge_edit::circle(centre, radius), cx);
        }
    }

    /// The holes `bp` is in, the smallest first.
    pub(crate) fn cutouts_at(&self, bp: Pt) -> Vec<Uuid> {
        let Some(board) = self.board_ref().filter(|_| !self.board_is_endless()) else {
            return Vec::new();
        };
        let keepouts = board.cutouts.iter().map(Cutout::keepout);
        let mut found: Vec<_> = keepouts.filter(|k| k.contains(bp)).collect();
        let area = |k: &ecad_core::Keepout| k.bounds().w * k.bounds().h;
        found.sort_by(|a, b| area(a).total_cmp(&area(b)));
        found.into_iter().map(|k| k.id).collect()
    }

    /// Cut a hole where keep-out `id` is, in its place, and pick it.
    pub(crate) fn cut_keepout(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let cut = self.edit(|this| this.board_mut().is_some_and(|board| board.cut_keepout(id)));
        if cut {
            self.pcb.select_edge(EdgeId::Cutout(id));
        }
        cx.notify();
    }

    pub(super) fn remove_cutout(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.edit(|this| {
            this.board_mut().is_some_and(|board| {
                let before = board.cutouts.len();
                board.cutouts.retain(|c| c.id != id);
                board.cutouts.len() != before
            })
        });
        self.pcb.deselect_edge();
        cx.notify();
    }

    pub(super) fn start_cutout_name_edit(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(name) = self
            .board_ref()
            .and_then(|b| b.cutout(id))
            .map(|c| c.name.clone())
        else {
            return;
        };
        self.schematic.end_drag();
        self.typing
            .begin(EditTarget::CutoutName(id), TextEdit::new(name));
        cx.notify();
    }

    /// Write a typed cut-out name back. Whether anything changed.
    pub(crate) fn commit_cutout_name(&mut self, id: Uuid, text: &str) -> bool {
        let Some(cutout) = self
            .board_mut()
            .and_then(|b| b.cutouts.iter_mut().find(|c| c.id == id))
        else {
            return false;
        };
        let changed = cutout.name != text;
        cutout.name = text.to_string();
        changed
    }
}
