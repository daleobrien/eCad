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
        if self.routing.sketch().is_some_and(|s| s.brush.is_some()) {
            self.routing.put_away_sketch();
        } else {
            let layer = self.routing.layer();
            let sketch = Sketch {
                brush: Some((layer, self.board_reach(BRUSH_PIXELS))),
                ..Sketch::default()
            };
            let how = with_note(
                format!(
                    "Brush over routes to put them on the {} layer there.",
                    layer.title().to_lowercase()
                ),
                self.steering_engine("Paint").1,
            );
            self.routing.take_up_sketch(sketch, how);
        }
        cx.notify();
    }

    /// Arm a stroke, or put it away if armed.
    pub(crate) fn toggle_sketch(&mut self, cx: &mut Context<Self>) {
        let armed = self.routing.sketch().is_some_and(|s| s.brush.is_none());
        if armed {
            self.routing.put_away_sketch();
        } else {
            let how = with_note(
                "Drag across the connections to route along the stroke.".into(),
                self.steering_engine("Sketch").1,
            );
            self.routing.take_up_sketch(Sketch::default(), how);
        }
        cx.notify();
    }

    /// Carry the stroke on to `bp`, if one is being drawn.
    pub(crate) fn sketch_drag(&mut self, bp: Pt) -> bool {
        let step = self.board_ref().map_or(0.1, |board| {
            3.0 / (self.viewport.zoom.max(0.0001) as f64 * board.scale)
        });
        self.routing.sketch_drag(bp, step)
    }

    /// Finish the stroke and route along it, if one is being drawn.
    pub(crate) fn sketch_release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(Sketch { stroke, brush, .. }) = self.routing.sketch_release() else {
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
            self.routing.arm_sketch();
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
        self.routing.say("Painting…".into());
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
                    view.routing.say(with_note(said, note));
                    if current && moved > 0 {
                        view.push_undo();
                        if let Some(board) = view.board_mut() {
                            board.apply_reflows(&painted.relaid);
                        }
                        view.file.mark_dirty();
                        view.pcb.deselect();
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
            self.routing
                .say("The stroke crosses no connections.".into());
            self.routing.dismiss_suggestions();
            cx.notify();
            return;
        }
        let loaded = self.derived().footprints.clone();
        self.run_suggestions(wanted, Some(stroke), loaded, Vec::new(), cx);
    }

    /// The stroke to draw, while armed or drawing.
    pub(crate) fn sketch_shown(&self) -> &[Pt] {
        self.routing.sketch().map_or(&[], |s| s.stroke.as_slice())
    }

    /// The brush's layer and reach, while painting.
    pub(crate) fn brush_shown(&self) -> Option<(CopperLayer, f64)> {
        self.routing.sketch().and_then(|s| s.brush)
    }
}

/// `said`, then `note` (which engine a tool used) if there is one.
pub(crate) fn with_note(said: String, note: Option<String>) -> String {
    match note {
        Some(note) => format!("{said} {note}"),
        None => said,
    }
}
