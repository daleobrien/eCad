//! Placing a new shape from the toolbar: the shape follows the pointer at its
//! size on the sheet, like a part dragged from the library, until a click
//! drops it where it is shown (its origin on the grid point nearest the
//! pointer). Escape (or picking another tool) puts it away.

use super::*;

impl SheetView {
    /// Pick up a new `kind` to place, or put it away if it is already in hand.
    /// Wires have their own mode, where each click adds a corner.
    pub(crate) fn start_placing(&mut self, kind: PrimitiveKind, cx: &mut Context<Self>) {
        if kind == PrimitiveKind::Wire {
            self.set_wire_mode(true, cx);
            return;
        }
        if kind == PrimitiveKind::Bus {
            self.set_bus_mode(true, cx);
            return;
        }
        let again = self.placing() == Some(kind);
        self.take_up(match again {
            true => Tool::Select,
            false => Tool::Place { kind, shown: false },
        });
        cx.notify();
    }

    /// Put away the shape being placed. Returns whether there was one.
    pub(crate) fn cancel_placing(&mut self) -> bool {
        let placing = self.placing().is_some();
        if placing {
            self.tool = Tool::Select;
        }
        placing
    }

    /// The kind of shape being placed.
    pub(crate) fn placing(&self) -> Option<PrimitiveKind> {
        match self.tool {
            Tool::Place { kind, .. } => Some(kind),
            _ => None,
        }
    }

    /// Follow the pointer with the shape being placed; it hides over panels.
    pub(crate) fn placing_move(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let over = !self.in_chrome(position);
        if let Tool::Place { shown, .. } = &mut self.tool {
            *shown = over;
            cx.notify();
        }
    }

    /// Drop the shape being placed at `position`. Returns whether one was.
    pub(crate) fn placing_click(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(kind) = self.placing() else {
            return false;
        };
        self.tool = Tool::Select;
        let at = library::landing_point(&self.view(), position);
        self.place_at(kind, at, cx);
        true
    }

    /// The shape being placed, while the pointer is over the sheet, to draw
    /// with the library's drag preview.
    pub(crate) fn placing_preview(&self) -> Option<Part> {
        let Tool::Place { kind, shown: true } = self.tool else {
            return None;
        };
        Some(Part::new(vec![self.new_item(kind, Pt::ORIGIN)], None))
    }

    /// A new `kind` in the current ink, centred on `at`.
    fn new_item(&self, kind: PrimitiveKind, at: Pt) -> Primitive {
        let mut item = Primitive::template(kind);
        if kind == PrimitiveKind::Text && self.text_shape.is_straight() {
            item.radius = 0.0;
        }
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
        self.put_down_wire();
        cx.notify();
    }
}
