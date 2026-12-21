//! Undo and redo: whole drawings, one per step, as the app and the server
//! both keep them. A step is taken before a change (`push`); undoing swaps
//! the drawing for the one before and keeps the one undone for redo.
//!
//! What a caller does around it (dirty, notes, the app's History card
//! branches) stays the caller's.

use crate::model::Drawing;

/// How many steps back are kept; the oldest go first.
pub const UNDO_LIMIT: usize = 200;

/// The steps back (`undo`, oldest first) and forward (`redo`, the next
/// one last).
#[derive(Clone, Debug, Default)]
pub struct History {
    pub undo: Vec<Drawing>,
    pub redo: Vec<Drawing>,
}

impl History {
    /// Keep `before`, the drawing as it is before a change, as the step to
    /// go back to. The steps forward are dropped, and past [`UNDO_LIMIT`]
    /// the oldest.
    pub fn push(&mut self, before: Drawing) {
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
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
