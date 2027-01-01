//! Dragging on the sheet: what a move of the pointer does to what a press took
//! hold of (`input.rs`), or lights with nothing held.

use ecad_core::segment_drag::SegmentDrag;

use super::*;

impl SheetView {
    /// Carry on the drag going, or light what's under the pointer.
    pub(super) fn drag_on_sheet(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let drag = match self.schematic.take_drag() {
            Drag::Idle => return self.hover_sheet(ev, cx),
            Drag::PinWire { from, .. } => {
                let way = self.pin_wire_to(from, self.model_at(ev.position));
                Drag::PinWire { from, way }
            }
            Drag::Move {
                start,
                reference,
                applied,
                recorded,
            } => self.drag_parts(start, reference, applied, recorded, ev),
            Drag::Control {
                part,
                index,
                recorded,
            } => self.drag_control(part, index, recorded, ev),
            Drag::Label {
                part,
                item,
                start,
                origin,
                recorded,
            } => self.drag_label(part, item, start, origin, recorded, ev),
            Drag::Band { origin, base, .. } => self.drag_band(origin, base, ev),
            Drag::Segment {
                segment,
                origin,
                recorded,
            } => self.drag_segment(segment, origin, recorded, ev),
            Drag::Pan { start, ox, oy } => self.drag_view(start, ox, oy, ev),
        };
        self.schematic.drag_on(drag);
        cx.notify();
    }

    // Each of these returns the drag to go on with.

    /// Move the selection, by the grid (⌥ for 1 mm).
    fn drag_parts(
        &mut self,
        start: Pt,
        reference: Pt,
        applied: Pt,
        recorded: bool,
        ev: &MouseMoveEvent,
    ) -> Drag {
        let p = self.model_at(ev.position);
        let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
        let intended = (reference + (p - start)).snapped(step) - reference;
        let delta = intended - applied;
        let mut recorded = recorded;
        if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
            if !recorded {
                self.push_undo();
                self.begin_follow();
                recorded = true;
            }
            self.drag_selection(delta);
        }
        Drag::Move {
            start,
            reference,
            applied: intended,
            recorded,
        }
    }

    /// Move a handle of a shape.
    fn drag_control(
        &mut self,
        part: Uuid,
        index: usize,
        recorded: bool,
        ev: &MouseMoveEvent,
    ) -> Drag {
        let p = self.model_at(ev.position);
        let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
        if !recorded {
            self.push_undo();
            // A laid wire shaped by hand stays where it's put.
            self.unlay(part);
        }
        if let Some(page) = self.page_mut() {
            if let Some(found) = page.parts.iter_mut().find(|x| x.id == part) {
                if let Some(item) = found.items.first_mut() {
                    let target = if item.snaps_control_point(index) {
                        p.snapped(step)
                    } else {
                        p
                    };
                    item.move_control_point(index, target);
                }
            }
        }
        Drag::Control {
            part,
            index,
            recorded: true,
        }
    }

    /// Move a part's label on its own.
    fn drag_label(
        &mut self,
        part: Uuid,
        item: usize,
        start: Pt,
        origin: Pt,
        recorded: bool,
        ev: &MouseMoveEvent,
    ) -> Drag {
        // Labels move in 1 mm steps (⌥ for free), not by the grid.
        let p = self.model_at(ev.position);
        let mut to = origin + (p - start);
        if !ev.modifiers.alt {
            to = to.snapped(1.0);
        }
        if !recorded {
            self.push_undo();
        }
        if let Some(label) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|x| x.id == part))
            .and_then(|found| found.items.get_mut(item))
        {
            let d = to - label.points.first().copied().unwrap_or(to);
            label.move_by(d);
        }
        Drag::Label {
            part,
            item,
            start,
            origin,
            recorded: true,
        }
    }

    /// Select what the box touches, with `base`, selected before it.
    fn drag_band(&mut self, origin: Pt, base: HashSet<Uuid>, ev: &MouseMoveEvent) -> Drag {
        let p = self.model_at(ev.position);
        let rect = Rect::from_corners(origin, p);
        let mut selection = base.clone();
        if let Some(page) = self.drawing.pages.get(self.page_index) {
            for part in &page.parts {
                if rect_intersects(rect, part.bounds()) {
                    selection.insert(part.id);
                }
            }
        }
        self.schematic.select(selection);
        Drag::Band {
            origin,
            current: p,
            base,
        }
    }

    /// Slide a wire's segment, once it's a step away.
    fn drag_segment(
        &mut self,
        mut segment: Box<SegmentDrag>,
        origin: Pt,
        recorded: bool,
        ev: &MouseMoveEvent,
    ) -> Drag {
        let raw = self.model_at(ev.position) - origin;
        let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
        let offset = Pt::new((raw.x / step).round() * step, (raw.y / step).round() * step);
        let mut recorded = recorded;
        if !recorded && (offset.x.abs() > 1e-9 || offset.y.abs() > 1e-9) {
            self.push_undo();
            self.unlay(segment.wire);
            recorded = true;
        }
        if recorded {
            let (width, color) = self.ink.wire();
            if let Some(page) = self.page_mut() {
                segment.apply(page, offset, width, color);
            }
        }
        Drag::Segment {
            segment,
            origin,
            recorded,
        }
    }

    /// Move the view.
    fn drag_view(&mut self, start: (f32, f32), ox: f32, oy: f32, ev: &MouseMoveEvent) -> Drag {
        let sx: f32 = ev.position.x.into();
        let sy: f32 = ev.position.y.into();
        self.viewport.ox = ox + (sx - start.0);
        self.viewport.oy = oy + (sy - start.1);
        self.viewport.fits = false;
        Drag::Pan { start, ox, oy }
    }

    /// Light the part, and the swappable pin, under the pointer.
    fn hover_sheet(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let p = self.model_at(ev.position);
        let hover = self.hit_test(p);
        if self.schematic.point_at(hover) {
            cx.notify();
        }
        let lit = self.swappable_pin_at(p);
        if self.schematic.light_pins(lit) {
            cx.notify();
        }
    }
}
