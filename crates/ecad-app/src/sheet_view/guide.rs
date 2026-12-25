//! Sketching a path (P5): **Sketch** in the Actions card arms a stroke;
//! dragging across the board draws it, and letting go routes the
//! connections it crosses (or the selected footprints' that it crosses,
//! when some are selected) along it as a bundle
//! ([`ecad_core::suggest::sketch`]). They show as suggestions: Return lays
//! them, Esc dismisses them.
//!
//! Layer painting (P5) uses the same stroke as a brush: **Paint** arms it
//! on the active copper layer, and brushing over routes the new router
//! laid lays them again to be on that layer there, with vias
//! ([`ecad_core::suggest::paint_layer`]), as one undo.

use std::sync::Weak;

use super::*;
use ecad_core::suggest::{paint_layer_using, picked};
use ecad_core::topo::LayerPaint;

/// A stroke armed or being drawn, board millimetres.
#[derive(Default)]
pub(crate) struct Sketch {
    pub stroke: Vec<Pt>,
    /// Whether the mouse is down, drawing it.
    pub drawing: bool,
    /// A brush painting this layer, this far either side, rather than a
    /// path to route along.
    pub brush: Option<(CopperLayer, f64)>,
}

/// How wide the paint brush is, in screen pixels either side.
const BRUSH_PIXELS: f64 = 14.0;

impl SheetView {
    /// Arm the paint brush on the active copper layer, or put it away if
    /// armed.
    pub(crate) fn toggle_paint(&mut self, cx: &mut Context<Self>) {
        if self
            .routing
            .sketch
            .as_ref()
            .is_some_and(|s| s.brush.is_some())
        {
            self.routing.sketch = None;
            self.routing.lay_note = None;
        } else {
            let layer = self.routing.layer;
            self.routing.sketch = Some(Sketch {
                brush: Some((layer, self.board_reach(BRUSH_PIXELS))),
                ..Sketch::default()
            });
            self.dismiss_suggestions();
            self.routing.lay_note = Some(with_note(
                format!(
                    "Brush over routes to put them on the {} layer there.",
                    layer.title().to_lowercase()
                ),
                self.steering_engine("Paint").1,
            ));
        }
        cx.notify();
    }

    /// Arm a stroke, or put it away if armed.
    pub(crate) fn toggle_sketch(&mut self, cx: &mut Context<Self>) {
        self.routing.sketch = match &self.routing.sketch {
            Some(s) if s.brush.is_none() => None,
            _ => Some(Sketch::default()),
        };
        if self.routing.sketch.is_some() {
            self.dismiss_suggestions();
            self.routing.lay_note = Some(with_note(
                "Drag across the connections to route along the stroke.".into(),
                self.steering_engine("Sketch").1,
            ));
        } else {
            self.routing.lay_note = None;
        }
        cx.notify();
    }

    /// Start drawing the stroke at `bp`, if one is armed.
    pub(crate) fn sketch_press(&mut self, bp: Pt) -> bool {
        let Some(sketch) = self.routing.sketch.as_mut() else {
            return false;
        };
        sketch.stroke = vec![bp];
        sketch.drawing = true;
        true
    }

    /// Carry the stroke on to `bp`, if one is being drawn.
    pub(crate) fn sketch_drag(&mut self, bp: Pt) -> bool {
        let step = self.board_ref().map_or(0.1, |board| {
            3.0 / (self.viewport.zoom.max(0.0001) as f64 * board.scale)
        });
        let Some(sketch) = self.routing.sketch.as_mut().filter(|s| s.drawing) else {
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
        if !self.routing.sketch.as_ref().is_some_and(|s| s.drawing) {
            return false;
        }
        let Some(Sketch { stroke, brush, .. }) = self.routing.sketch.take() else {
            return false;
        };
        if let Some((layer, radius)) = brush {
            let paint = LayerPaint {
                stroke,
                radius,
                layer,
            };
            self.start_paint(paint, cx);
            return true;
        }
        if stroke.len() < 2 {
            // A click, not a stroke: stay armed.
            self.routing.sketch = Some(Sketch::default());
            cx.notify();
            return true;
        }
        self.start_sketch(stroke, cx);
        true
    }

    /// Lay the routes `paint` covers again on its layer, on a background
    /// thread, and put them in place as one undo if the board hasn't
    /// changed meanwhile.
    fn start_paint(&mut self, paint: LayerPaint, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let made_from: Weak<Drawing> = Arc::downgrade(&self.drawing);
        let layer = paint.layer;
        // Painting steers each route onto the layer, so it needs an engine
        // that can be steered.
        let (engine, note) = self.steering_engine("Paint");
        self.routing.lay_note = Some("Painting…".into());
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { paint_layer_using(&drawing, &loaded, &paint, Some(engine)) });
        cx.spawn(async move |this, cx| {
            let painted = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    let current = made_from
                        .upgrade()
                        .is_some_and(|d| Arc::ptr_eq(&d, &view.drawing));
                    let moved = painted.relaid.len();
                    let failed = painted.failed.len();
                    let said = if !current {
                        "The board changed while painting; brush again.".into()
                    } else if moved + failed == 0 {
                        "No routes there on another layer.".into()
                    } else {
                        let on = layer.title().to_lowercase();
                        match failed {
                            0 => format!("Put {moved} on the {on} layer."),
                            n => format!(
                                "Put {moved} on the {on} layer; {n} couldn't be: {}",
                                painted.failed[0].reason
                            ),
                        }
                    };
                    view.routing.lay_note = Some(with_note(said, note));
                    if current && moved > 0 {
                        view.push_undo();
                        if let Some(board) = view.board_mut() {
                            board.apply_reflows(&painted.relaid);
                        }
                        view.file.dirty = true;
                        view.pcb.selection.clear();
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Route the connections `stroke` crosses along it, as suggestions.
    pub(crate) fn start_sketch(&mut self, stroke: Vec<Pt>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let wanted = picked(&self.wanted_connections(), &stroke);
        if wanted.is_empty() {
            self.routing.lay_note = Some("The stroke crosses no connections.".into());
            self.dismiss_suggestions();
            cx.notify();
            return;
        }
        let loaded = self.derived().footprints.clone();
        self.run_suggestions(wanted, Some(stroke), loaded, Vec::new(), cx);
    }

    /// The stroke to draw, while armed or drawing.
    pub(crate) fn sketch_shown(&self) -> &[Pt] {
        self.routing
            .sketch
            .as_ref()
            .map_or(&[], |s| s.stroke.as_slice())
    }

    /// The brush's layer and reach, while painting.
    pub(crate) fn brush_shown(&self) -> Option<(CopperLayer, f64)> {
        self.routing.sketch.as_ref().and_then(|s| s.brush)
    }
}

/// `said`, then `note` (which engine a tool used) if there is one.
pub(crate) fn with_note(said: String, note: Option<String>) -> String {
    match note {
        Some(note) => format!("{said} {note}"),
        None => said,
    }
}
