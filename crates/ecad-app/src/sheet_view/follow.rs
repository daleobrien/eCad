//! Dragging parts with their wiring attached (see [`ecad_core::follow`]):
//! wires on a dragged pin stretch with it, touching pins pulled apart get a
//! wire between them, and a pin dropped just short of a connection snaps on.

use super::*;
use ecad_core::follow::{connection_target, Follow};
use ecad_core::segment_drag::{nearest_segment, SegmentDrag};

impl SheetView {
    /// Note the wiring attached to the selection. Called once a drag has
    /// recorded its undo step, since it may add corners to wires.
    pub(crate) fn begin_follow(&mut self) {
        let selection = self.schematic.selection().clone();
        let follow = self.page_mut().map(|page| Follow::begin(page, &selection));
        self.schematic.follow_with(follow);
    }

    /// Move the selection by `d`, stretching the attached wiring.
    pub(crate) fn drag_selection(&mut self, d: Pt) {
        let Some(mut follow) = self.schematic.take_follow() else {
            self.move_selection(d);
            return;
        };
        let selection = self.schematic.selection().clone();
        let (width, color) = self.ink.wire();
        if let Some(page) = self.page_mut() {
            follow.move_by(page, &selection, d, width, color);
        }
        self.schematic.follow_with(Some(follow));
    }

    /// Move the selection by `d` with the arrow keys, as one undo step: the
    /// wiring follows as in a drag, but it lands just where it's put.
    pub(crate) fn nudge_selection(&mut self, d: Pt) {
        self.edit(|this| {
            let before = this.drawing.clone();
            this.begin_follow();
            this.drag_selection(d);
            this.finish_follow_within(0.0);
            this.drawing != before
        });
    }

    /// End a drag: snap a pin dropped just short of a connection onto it and
    /// tidy the wiring, keeping merged wires selected.
    pub(crate) fn finish_follow(&mut self) {
        self.finish_follow_within(f64::from(PICK_PIXELS / self.viewport.zoom.max(0.0001)));
    }

    /// [`finish_follow`](Self::finish_follow), snapping a pin dropped within
    /// `reach` of a connection.
    fn finish_follow_within(&mut self, reach: f64) {
        let Some(mut follow) = self.schematic.take_follow() else {
            return;
        };
        let selection = self.schematic.selection().clone();
        let (width, color) = self.ink.wire();
        let merged = self
            .page_mut()
            .map(|page| {
                let merged = follow.finish(page, &selection, reach, width, color);
                // Moved parts' labels go clear of anything they now run into.
                for id in &selection {
                    ecad_core::label_place::tidy(page, *id);
                }
                merged
            })
            .unwrap_or_default();
        self.schematic.merged(&merged);
    }

    /// Wire drawing snaps to a nearby pin end, net label or wire corner
    /// first, then to the grid.
    pub(crate) fn snap_for_wire(&self, p: Pt) -> Pt {
        let reach = f64::from(PICK_PIXELS / self.viewport.zoom.max(0.0001));
        self.drawing
            .pages
            .get(self.page_index)
            .and_then(|page| connection_target(page, p, reach, &HashSet::new()))
            .unwrap_or_else(|| p.snapped(GRID_PITCH))
    }

    /// Whether a wire ending at `p` connects to something already drawn.
    pub(crate) fn is_connection_point(&self, p: Pt) -> bool {
        let Some(page) = self.drawing.pages.get(self.page_index) else {
            return false;
        };
        page.parts
            .iter()
            .flat_map(|part| part.items.iter())
            .any(|item| match item.kind {
                PrimitiveKind::Pin | PrimitiveKind::NetLabel => item
                    .points
                    .first()
                    .is_some_and(|q| q.distance(p) < ecad_core::netlist::TOLERANCE),
                PrimitiveKind::Wire | PrimitiveKind::Bus => Netlist::is_on(p, &item.points),
                _ => false,
            })
    }

    /// A drag of the segment of wire `id` nearest `p`, if `id` is a lone wire.
    pub(crate) fn segment_drag_at(&self, id: Uuid, p: Pt) -> Option<SegmentDrag> {
        let page = self.drawing.pages.get(self.page_index)?;
        let part = page.parts.iter().find(|part| part.id == id)?;
        if part.items.len() != 1 || part.items[0].kind != PrimitiveKind::Wire {
            return None;
        }
        let index = nearest_segment(&part.items[0].points, p)?;
        SegmentDrag::begin(page, id, index)
    }

    /// End a segment drag: simplify and tidy the wires, keeping the dragged
    /// wire selected if it was merged.
    pub(crate) fn finish_segment_drag(&mut self) {
        let Drag::Segment {
            segment,
            recorded: true,
            ..
        } = self.schematic.drag()
        else {
            return;
        };
        let segment = segment.clone();
        let merged = self
            .page_mut()
            .map(|page| segment.finish(page))
            .unwrap_or_default();
        self.schematic.merged(&merged);
    }
}
