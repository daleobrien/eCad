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
        let again = self.hand.tool().placing() == Some(kind);
        self.hand.take_up(match again {
            true => Tool::Select,
            false => Tool::Place { kind, shown: false },
        });
        cx.notify();
    }

    /// Follow the pointer with the shape being placed; it hides over panels.
    pub(crate) fn placing_move(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let over = !self.in_chrome(position);
        if self.hand.place_over(over) {
            cx.notify();
        }
    }

    /// Drop the shape being placed at `position`. Returns whether one was.
    pub(crate) fn placing_click(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(kind) = self.hand.tool().placing() else {
            return false;
        };
        self.hand.put_down();
        let at = library::landing_point(&self.view(), position);
        self.place_at(kind, at, cx);
        true
    }

    /// The shape being placed, while the pointer is over the sheet, to draw
    /// with the library's drag preview.
    pub(crate) fn placing_preview(&self) -> Option<Part> {
        let &Tool::Place { kind, shown: true } = self.hand.tool() else {
            return None;
        };
        Some(Part::new(vec![self.ink.shape(kind, Pt::ORIGIN)], None))
    }

    /// Add a new `kind` centred on `at`, selected.
    pub(crate) fn place_at(&mut self, kind: PrimitiveKind, at: Pt, cx: &mut Context<Self>) {
        let item = self.ink.shape(kind, at);
        self.push_undo();
        let part = Part::new(vec![item], None);
        let id = part.id;
        if let Some(page) = self.page_mut() {
            page.parts.push(part);
        }
        self.schematic.select_only(id);
        self.hand.put_down_wire();
        cx.notify();
    }
}
