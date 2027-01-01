//! Pin to pin: pressing on a pin's end and dragging lays a wire round the
//! parts in the way ([`ecad_core::wire_route`]), previewed as it goes;
//! letting go on another pin, label or wire puts it in, marked as laid so
//! it's laid again when its parts move. Shaping a laid wire by hand pins
//! it ([`SheetView::unlay`]).

use super::*;

impl SheetView {
    /// The end of a pin on this sheet within picking distance of `p`.
    pub(crate) fn pin_end_at(&self, p: Pt) -> Option<Pt> {
        let reach = f64::from(PICK_PIXELS / self.viewport.zoom.max(0.0001));
        let hidden = self.hidden_parts();
        self.drawing
            .pages
            .get(self.page_index)?
            .parts
            .iter()
            .filter(|part| !hidden.contains(&part.id))
            .flat_map(|part| part.items.iter())
            .filter(|item| item.kind == PrimitiveKind::Pin && !item.is_hidden())
            .filter_map(|item| item.points.first().copied())
            .filter(|end| end.distance(p) <= reach)
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
    }

    /// Lay the wire being dragged from `from` towards `p`: round the parts
    /// in the way, onto whatever's there to join.
    pub(crate) fn pin_wire_to(&self, from: Pt, p: Pt) -> Vec<Pt> {
        let to = self.snap_for_wire(p);
        let laid = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| ecad_core::wire_route::lay(page, from, to, &[]));
        laid.unwrap_or_else(|| {
            // No way round: a plain right-angled wire.
            let mut way = vec![from];
            append_route(&mut way, from, to);
            way
        })
    }

    /// Let go of a pin-to-pin wire: put it in if it ends on something to
    /// join, as one undo.
    pub(crate) fn finish_pin_wire(&mut self) {
        let Drag::PinWire { way, .. } = self.schematic.drag() else {
            return;
        };
        let way = way.clone();
        let (Some(&from), Some(&to)) = (way.first(), way.last()) else {
            return;
        };
        if way.len() < 2 || from.distance(to) < 1e-6 || !self.is_connection_point(to) {
            return;
        }
        self.push_undo();
        let mut item = Primitive::new(PrimitiveKind::Wire, way);
        item.color = self.ink.color();
        item.line_width = self.ink.width();
        item.laid = true;
        if let Some(page) = self.page_mut() {
            page.parts.push(Part::new(vec![item], None));
            let _ = page.tidy_wires();
        }
    }

    /// Pin wire `part` where it is: shaped by hand, it isn't laid again.
    pub(crate) fn unlay(&mut self, part: Uuid) {
        let laid = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .is_some_and(|p| p.items.iter().any(|item| item.laid));
        if !laid {
            return;
        }
        if let Some(found) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
        {
            for item in &mut found.items {
                item.laid = false;
            }
        }
    }
}
