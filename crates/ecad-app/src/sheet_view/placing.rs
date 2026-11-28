//! Placing a new shape from the toolbar: the shape follows the pointer, snapped
//! to the grid, until a click on the sheet drops it there. Escape (or picking
//! another tool) puts it away.

use super::*;
use crate::render::{draw_primitive, to_gpui};

/// How strongly the shape being placed is drawn, until it is dropped.
const GHOST_ALPHA: f32 = 0.55;

impl SheetView {
    /// Pick up a new `kind` to place, or put it away if it is already in hand.
    /// Wires have their own mode, where each click adds a corner.
    pub(crate) fn start_placing(&mut self, kind: PrimitiveKind, cx: &mut Context<Self>) {
        if kind == PrimitiveKind::Wire {
            self.set_wire_mode(true, cx);
            return;
        }
        let again = self.placing == Some(kind);
        self.set_wire_mode(false, cx);
        self.placing = (!again).then_some(kind);
        self.place_cursor = None;
        cx.notify();
    }

    /// Put away the shape being placed. Returns whether there was one.
    pub(crate) fn cancel_placing(&mut self) -> bool {
        self.place_cursor = None;
        self.placing.take().is_some()
    }

    /// Follow the pointer with the shape being placed; it hides over panels.
    pub(crate) fn placing_move(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.placing.is_none() {
            return;
        }
        self.place_cursor =
            (!self.in_chrome(position)).then(|| self.model_at(position).snapped(GRID_PITCH));
        cx.notify();
    }

    /// Drop the shape being placed at `position`. Returns whether one was.
    pub(crate) fn placing_click(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(kind) = self.placing.take() else {
            return false;
        };
        self.place_cursor = None;
        let at = self.model_at(position).snapped(GRID_PITCH);
        self.place_at(kind, at, cx);
        true
    }

    /// The shape being placed, where it would land, and the colour to draw it.
    pub(crate) fn placing_ghost(&self) -> Option<(Primitive, Rgba)> {
        let item = self.new_item(self.placing?, self.place_cursor?);
        let mut color = to_gpui(item.color);
        color.a *= GHOST_ALPHA;
        Some((item, color))
    }

    /// A new `kind` in the current ink, centred on `at`.
    fn new_item(&self, kind: PrimitiveKind, at: Pt) -> Primitive {
        let mut item = Primitive::template(kind);
        item.color = self.ink_color;
        item.line_width = self.ink_width;
        if item.can_style() {
            item.line_style = self.ink_style;
        }
        item.move_by(at);
        item
    }

    /// Add a new `kind` centred on `at`, selected.
    pub(crate) fn place_at(&mut self, kind: PrimitiveKind, at: Pt, cx: &mut Context<Self>) {
        let item = self.new_item(kind, at);
        self.push_undo();
        let part = Part::new(vec![item], None);
        let id = part.id;
        if let Some(page) = self.page_mut() {
            page.parts.push(part);
        }
        self.selection.clear();
        self.selection.insert(id);
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }
}

/// Draw the shape being placed, faded, on top of the page.
pub(crate) fn paint_ghost(
    ghost: Option<&(Primitive, Rgba)>,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some((item, color)) = ghost {
        draw_primitive(item, *color, view, window, cx);
    }
}
