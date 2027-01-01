//! Undo and redo: whole drawings, one per step, as the app and the server
//! both keep them. A step is taken before a change (`push`); undoing swaps
//! the drawing for the one before and keeps the one undone for redo.
//!
//! What a caller does around it (dirty, notes, the app's History card
//! branches) stays the caller's.

use crate::laid::LaidRoute;
use crate::{Board, BoardPlacement, Drawing, Pad, Part, Primitive, Pt, Track, Via, Zone};

/// How many steps back are kept; the oldest go first. Fewer for a drawing so
/// large that they'd take more than [`UNDO_BYTES`].
pub const UNDO_LIMIT: usize = 200;

/// About how much memory the steps back may take. (A large board is some 12 MB
/// a step.)
const UNDO_BYTES: usize = if cfg!(target_family = "wasm") {
    256 << 20
} else {
    512 << 20
};

/// How many steps are kept however large they are.
const UNDO_LEAST: usize = 20;

/// The steps back (`undo`, oldest first) and forward (`redo`, the next
/// one last).
#[derive(Clone, Debug, Default)]
pub struct History {
    pub undo: Vec<Drawing>,
    pub redo: Vec<Drawing>,
}

impl History {
    /// Keep `before`, the drawing as it is before a change, as the step to
    /// go back to. The steps forward are dropped, and past the most kept
    /// ([`steps_kept`]) the oldest.
    pub fn push(&mut self, before: Drawing) {
        let over = (self.undo.len() + 1).saturating_sub(steps_kept(size_of(&before)));
        self.undo.push(before);
        self.undo.drain(..over);
        self.redo.clear();
    }

    /// The drawing one step back, keeping `now` to redo. `None` when there
    /// is nothing to undo.
    pub fn undo(&mut self, now: &Drawing) -> Option<Drawing> {
        let previous = self.undo.pop()?;
        self.redo.push(now.clone());
        Some(previous)
    }

    /// The drawing one step forward, keeping `now` to undo. `None` when
    /// there is nothing to redo.
    pub fn redo(&mut self, now: &Drawing) -> Option<Drawing> {
        let next = self.redo.pop()?;
        self.undo.push(now.clone());
        Some(next)
    }

    /// Forget every step, as opening another drawing does.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

/// How many steps to keep of a drawing that takes `bytes`: one step is much
/// like the next, so they're all taken to be as large as the last.
fn steps_kept(bytes: usize) -> usize {
    (UNDO_BYTES / bytes.max(1)).clamp(UNDO_LEAST, UNDO_LIMIT)
}

/// About how much memory `drawing` takes: what there's much of, counted.
fn size_of(drawing: &Drawing) -> usize {
    use std::mem::size_of as each;
    let points = |n: usize| n * each::<Pt>();
    let items = |items: &[Primitive]| -> usize {
        let one = |item: &Primitive| each::<Primitive>() + points(item.points.len());
        items.iter().map(one).sum()
    };
    let part = |part: &Part| each::<Part>() + items(&part.items);
    let board = |board: &Board| -> usize {
        let tracks = board.tracks.iter();
        let routes = board.routes.iter();
        tracks
            .map(|t| each::<Track>() + points(t.points.len()))
            .sum::<usize>()
            + routes.map(|_| each::<LaidRoute>()).sum::<usize>()
            + board.vias.len() * each::<Via>()
            + board.placements.len() * each::<BoardPlacement>()
            + board
                .zones
                .iter()
                .map(|z| each::<Zone>() + points(z.outline.len()))
                .sum::<usize>()
    };
    let footprints = drawing.footprints.values();
    let pads = footprints.map(|f| f.pads.len() * each::<Pad>());
    let pages = drawing.pages.iter();
    pages
        .map(|page| {
            page.parts.iter().map(part).sum::<usize>() + page.board.as_ref().map_or(0, board)
        })
        .sum::<usize>()
        + pads.sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Drawing {
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].name = name.into();
        drawing
    }

    fn name(drawing: &Drawing) -> &str {
        &drawing.pages[0].name
    }

    #[test]
    fn undo_and_redo_swap_drawings() {
        let mut history = History::default();
        history.push(named("a"));
        let back = history.undo(&named("b")).unwrap();
        assert_eq!(name(&back), "a");
        let forward = history.redo(&back).unwrap();
        assert_eq!(name(&forward), "b");
        assert_eq!(history.undo.len(), 1);
        assert!(history.redo.is_empty());
    }

    #[test]
    fn fewer_steps_are_kept_of_a_large_drawing() {
        assert_eq!(steps_kept(size_of(&Drawing::new_drawing())), UNDO_LIMIT);
        assert_eq!(steps_kept(UNDO_BYTES / 50), 50);
        assert_eq!(steps_kept(usize::MAX), UNDO_LEAST);

        let mut large = Drawing::new_drawing();
        let track = Track::new(crate::CopperLayer::Top, 0.2, vec![Pt::ORIGIN; 2]);
        large.pages[0].board = Some(Board {
            tracks: vec![track; UNDO_BYTES / 100 / std::mem::size_of::<Track>()],
            ..Board::default()
        });
        assert!((60..=100).contains(&steps_kept(size_of(&large))));
    }

    #[test]
    fn a_new_step_drops_redo_and_the_oldest_past_the_limit() {
        let mut history = History::default();
        for i in 0..UNDO_LIMIT + 5 {
            history.push(named(&i.to_string()));
        }
        assert_eq!(history.undo.len(), UNDO_LIMIT);
        assert_eq!(name(&history.undo[0]), "5");
        let _ = history.undo(&named("now"));
        history.push(named("again"));
        assert!(history.redo.is_empty());
        assert!(history.undo(&named("x")).is_some());
        assert!(History::default().undo(&named("x")).is_none());
    }
}
