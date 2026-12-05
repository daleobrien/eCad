//! Sketching a path (P5): **Sketch** in the Connections card arms a stroke;
//! dragging across the board draws it, and letting go routes the
//! connections it crosses (or the selected footprints' that it crosses,
//! when some are selected) along it as a bundle
//! ([`ecad_core::suggest::sketch`]). They show as suggestions: Return lays
//! them, Esc dismisses them.

use super::*;
use ecad_core::suggest::picked;

/// A stroke armed or being drawn, board millimetres.
#[derive(Default)]
pub(crate) struct Sketch {
    pub stroke: Vec<Pt>,
    /// Whether the mouse is down, drawing it.
    pub drawing: bool,
}

impl SheetView {
    /// Arm a stroke, or put it away if armed.
    pub(crate) fn toggle_sketch(&mut self, cx: &mut Context<Self>) {
        self.sketch = match self.sketch {
            Some(_) => None,
            None => Some(Sketch::default()),
        };
        if self.sketch.is_some() {
            self.suggesting = None;
            self.lay_note = Some("Drag across the connections to route along the stroke.".into());
        } else {
            self.lay_note = None;
        }
        cx.notify();
    }

    /// Start drawing the stroke at `bp`, if one is armed.
    pub(crate) fn sketch_press(&mut self, bp: Pt) -> bool {
        let Some(sketch) = self.sketch.as_mut() else {
            return false;
        };
        sketch.stroke = vec![bp];
        sketch.drawing = true;
        true
    }

    /// Carry the stroke on to `bp`, if one is being drawn.
    pub(crate) fn sketch_drag(&mut self, bp: Pt) -> bool {
        let step = self.board_ref().map_or(0.1, |board| {
            3.0 / (self.zoom.max(0.0001) as f64 * board.scale)
        });
        let Some(sketch) = self.sketch.as_mut().filter(|s| s.drawing) else {
            return false;
        };
        if sketch
            .stroke
            .last()
            .is_none_or(|last| last.distance(bp) >= step)
        {
            sketch.stroke.push(bp);
        }
        true
    }

    /// Finish the stroke and route along it, if one is being drawn.
    pub(crate) fn sketch_release(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.sketch.as_ref().is_some_and(|s| s.drawing) {
            return false;
        }
        let stroke = self.sketch.take().map(|s| s.stroke).unwrap_or_default();
        if stroke.len() < 2 {
            // A click, not a stroke: stay armed.
            self.sketch = Some(Sketch::default());
            cx.notify();
            return true;
        }
        self.start_sketch(stroke, cx);
        true
    }

    /// Route the connections `stroke` crosses along it, as suggestions.
    pub(crate) fn start_sketch(&mut self, stroke: Vec<Pt>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let wanted = picked(&self.wanted_connections(), &stroke);
        if wanted.is_empty() {
            self.lay_note = Some("The stroke crosses no connections.".into());
            self.suggesting = None;
            cx.notify();
            return;
        }
        let loaded = self.derived().footprints.clone();
        self.run_suggestions(wanted, Some(stroke), loaded, cx);
    }

    /// The stroke to draw, while armed or drawing.
    pub(crate) fn sketch_shown(&self) -> &[Pt] {
        self.sketch.as_ref().map_or(&[], |s| s.stroke.as_slice())
    }
}
