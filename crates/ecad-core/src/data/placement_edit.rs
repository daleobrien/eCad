//! Editing what's picked on the board, by id: moving, turning and flipping
//! footprints and text, and deleting copper, text and loose drafts. The app's keys and
//! drags and the server's edits both change the board through here; what a
//! move carries (its routes) is [`crate::laid::settle`]'s.

use std::collections::HashSet;
use std::f64::consts::TAU;

use uuid::Uuid;

use crate::board::{Board, BoardPlacement, CopperLayer};
use crate::geometry::Pt;

/// Turns and moves smaller than this change nothing.
const TINY: f64 = 1e-9;

/// How many of each [`Board::delete_items`] took.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Deleted {
    pub tracks: usize,
    pub vias: usize,
    pub drafts: usize,
    pub texts: usize,
    pub cutouts: usize,
}

impl Deleted {
    pub fn is_empty(&self) -> bool {
        *self == Deleted::default()
    }
}

/// `bottom` as a placement stores its side: nothing for the top.
fn side(bottom: bool) -> Option<CopperLayer> {
    bottom.then_some(CopperLayer::Bottom)
}

impl Board {
    /// The placements of `ids` that aren't locked.
    fn free<'a>(
        &'a mut self,
        ids: &'a HashSet<Uuid>,
    ) -> impl Iterator<Item = &'a mut BoardPlacement> {
        self.placements
            .iter_mut()
            .filter(|p| ids.contains(&p.id) && !p.locked)
    }

    /// Move the placements, drafts and texts of `ids` by `by`; locked
    /// placements stay. Whether anything moved.
    pub fn move_items(&mut self, ids: &HashSet<Uuid>, by: Pt) -> bool {
        let mut moved = false;
        for placement in self.free(ids) {
            placement.offset += by;
            moved = true;
        }
        for draft in self.drafts.iter_mut().filter(|d| ids.contains(&d.id)) {
            draft.move_by(by);
            moved = true;
        }
        for text in self.texts.iter_mut().filter(|t| ids.contains(&t.id)) {
            text.move_by(by);
            moved = true;
        }
        moved && (by.x.abs() > 0.0 || by.y.abs() > 0.0)
    }

    /// Turn the placements of `ids` by `by` (radians, anticlockwise), each
    /// about its own origin; locked ones stay. Whether anything turned.
    /// Drafts and texts turn together, with [`Board::rotate_drafts`].
    pub fn turn_items(&mut self, ids: &HashSet<Uuid>, by: f64) -> bool {
        let mut turned = false;
        for placement in self.free(ids) {
            placement.rotation = (placement.rotation + by).rem_euclid(TAU);
            turned = true;
        }
        let round = by.rem_euclid(TAU);
        turned && round > TINY && TAU - round > TINY
    }

    /// Put the placements and texts of `ids` on their other side, locked
    /// ones too.
    /// Whether anything flipped.
    pub fn flip_items(&mut self, ids: &HashSet<Uuid>) -> bool {
        let mut flipped = false;
        for p in self.placements.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.side = side(!p.is_bottom());
            flipped = true;
        }
        for text in self.texts.iter_mut().filter(|t| ids.contains(&t.id)) {
            text.back = !text.back;
            flipped = true;
        }
        flipped
    }

    /// Put the placements of `ids` on the bottom, or the top, locked ones
    /// too. Whether any changed side.
    pub fn set_side(&mut self, ids: &HashSet<Uuid>, bottom: bool) -> bool {
        let mut changed = false;
        for p in self.placements.iter_mut().filter(|p| ids.contains(&p.id)) {
            changed |= p.side != side(bottom);
            p.side = side(bottom);
        }
        changed
    }

    /// Delete the tracks, vias, drafts, texts and cut-outs of `ids` (a placement goes with
    /// its part). The record of a route that loses copper stays, and is no
    /// longer [`intact`](crate::laid::LaidRoute::intact).
    pub fn delete_items(&mut self, ids: &HashSet<Uuid>) -> Deleted {
        let before = (self.tracks.len(), self.vias.len(), self.drafts.len());
        let (texts, cutouts) = (self.texts.len(), self.cutouts.len());
        self.tracks.retain(|t| !ids.contains(&t.id));
        self.vias.retain(|v| !ids.contains(&v.id));
        self.drafts.retain(|d| !ids.contains(&d.id));
        self.texts.retain(|t| !ids.contains(&t.id));
        self.cutouts.retain(|c| !ids.contains(&c.id));
        Deleted {
            tracks: before.0 - self.tracks.len(),
            vias: before.1 - self.vias.len(),
            drafts: before.2 - self.drafts.len(),
            texts: texts - self.texts.len(),
            cutouts: cutouts - self.cutouts.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;
    use crate::board::Track;
    use crate::board_text::BoardText;
    use crate::draft::{BoardDraft, DraftItem, PadKind};

    /// A free placement, a locked one, a loose pad and a text; and every id.
    fn board() -> (Board, HashSet<Uuid>) {
        let placed = |locked| BoardPlacement {
            id: Uuid::new_v4(),
            locked,
            ..BoardPlacement::default()
        };
        let draft = BoardDraft {
            id: Uuid::new_v4(),
            item: DraftItem::Pad(PadKind::Smd.pad(Pt::ORIGIN, 1)),
        };
        let board = Board {
            placements: vec![placed(false), placed(true)],
            drafts: vec![draft],
            texts: vec![BoardText::new("Hi", Pt::ORIGIN)],
            ..Board::default()
        };
        let ids = board.placements.iter().map(|p| p.id);
        let ids = ids.chain(board.drafts.iter().map(|d| d.id));
        let ids = ids.chain(board.texts.iter().map(|t| t.id)).collect();
        (board, ids)
    }

    #[test]
    fn moving_and_turning_leave_locked_placements() {
        let (mut board, ids) = board();
        let locked = board.placements[1].clone();
        assert!(board.move_items(&ids, Pt::new(1.0, 2.0)));
        assert!(board.turn_items(&ids, -FRAC_PI_2));
        assert_eq!(board.placements[0].offset, Pt::new(1.0, 2.0));
        assert_eq!(board.placements[0].rotation, PI * 1.5);
        assert_eq!(board.placements[1], locked);
        assert_eq!(board.drafts[0].bounds().center(), Pt::new(1.0, 2.0));
        assert_eq!(board.texts[0].at, Pt::new(1.0, 2.0));
        // A text alone turns where it is.
        assert!(board.rotate_drafts(&HashSet::from([board.texts[0].id])));
        assert_eq!(board.texts[0].at, Pt::new(1.0, 2.0));
        assert_eq!(board.texts[0].rotation, FRAC_PI_2);
        let locked = HashSet::from([locked.id]);
        assert!(!board.move_items(&locked, Pt::new(1.0, 2.0)));
        assert!(!board.turn_items(&locked, 1.0));
    }

    #[test]
    fn nowhere_and_a_whole_turn_change_nothing() {
        let (mut board, ids) = board();
        assert!(!board.move_items(&ids, Pt::ORIGIN));
        assert!(!board.turn_items(&ids, 0.0));
        assert!(!board.turn_items(&ids, TAU));
        assert!(!board.turn_items(&ids, -TAU));
    }

    #[test]
    fn flipping_and_choosing_a_side_take_locked_placements_too() {
        let (mut board, ids) = board();
        assert!(board.flip_items(&ids));
        assert!(board.placements.iter().all(|p| p.is_bottom()));
        assert!(board.texts[0].back);
        assert!(!board.set_side(&ids, true));
        assert!(board.set_side(&ids, false));
        assert!(board.placements.iter().all(|p| p.side.is_none()));
        assert!(!board.flip_items(&HashSet::new()));
    }

    #[test]
    fn deleting_leaves_placements() {
        let (mut board, mut ids) = board();
        let track = Track::new(CopperLayer::Top, 0.2, vec![Pt::ORIGIN, Pt::new(1.0, 0.0)]);
        ids.insert(track.id);
        board.tracks.push(track.clone());
        board.tracks.push(Track {
            id: Uuid::new_v4(),
            ..track
        });
        let hole = crate::Cutout::new(vec![Pt::ORIGIN, Pt::new(1.0, 0.0), Pt::new(0.0, 1.0)]);
        ids.insert(hole.id);
        board.cutouts.push(hole);
        let deleted = board.delete_items(&ids);
        let wanted = Deleted {
            tracks: 1,
            vias: 0,
            drafts: 1,
            texts: 1,
            cutouts: 1,
        };
        assert_eq!(deleted, wanted);
        assert_eq!((board.placements.len(), board.tracks.len()), (2, 1));
        assert!(board.delete_items(&ids).is_empty());
    }
}
