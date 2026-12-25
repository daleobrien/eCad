//! Placing vias by hand, at any time. While routing, **Via** (or **V**)
//! drops a via at the route's last corner and carries on on the other
//! layer; otherwise it turns on the Via tool: each click drops a via,
//! snapped to a pad's middle, a track's corner or via near the click, a
//! track under it (cut there, so both halves join the via), or else the
//! grid. It joins whatever copper it lands on, so takes that net. **Esc**
//! (or Via again) puts the tool away.

use super::*;

/// How near (pixels) a click snaps to copper.
const SNAP_PIXELS: f64 = 8.0;

impl SheetView {
    /// **Via**: drop one while routing, else turn the Via tool on or off.
    pub(crate) fn via_command(&mut self, cx: &mut Context<Self>) {
        if self.tool.is_route() {
            self.add_via(cx);
        } else {
            self.toggle_via_tool(cx);
        }
    }

    /// Turn the Via tool on or off.
    pub(crate) fn toggle_via_tool(&mut self, cx: &mut Context<Self>) {
        if self.tool.is_via() {
            self.tool = Tool::Select;
        } else {
            self.take_up(Tool::Via { cursor: None });
            self.routing.sketch = None;
            self.pcb.selection.clear();
            self.pcb.drag = BoardDrag::Idle;
        }
        cx.notify();
    }

    /// Where a via dropped at `bp` would go.
    fn via_snap(&self, bp: Pt, alt: bool) -> Pt {
        let Some(board) = self.board_ref() else {
            return bp.snapped(0.5);
        };
        if let Some(center) = board
            .layers()
            .into_iter()
            .find_map(|layer| self.pad_under(bp, layer))
        {
            return center;
        }
        let reach = SNAP_PIXELS / (self.viewport.zoom.max(0.0001) as f64 * board.scale);
        let corners = board
            .tracks
            .iter()
            .flat_map(|track| track.points.iter().copied())
            .chain(board.vias.iter().map(|via| via.at));
        let along = board
            .tracks
            .iter()
            .filter_map(|track| ecad_core::track_edit::nearest_on(&track.points, bp))
            .map(|(q, _)| q);
        let nearest = |points: &mut dyn Iterator<Item = Pt>| {
            points
                .filter(|q| q.distance(bp) < reach)
                .min_by(|a, b| a.distance(bp).total_cmp(&b.distance(bp)))
        };
        nearest(&mut corners.into_iter())
            .or_else(|| nearest(&mut along.into_iter()))
            .unwrap_or_else(|| bp.snapped(if alt { 0.1 } else { 0.5 }))
    }

    /// A click with the Via tool on: drop a via there.
    pub(crate) fn via_click(&mut self, sheet: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        let at = self.via_snap(bp, ev.modifiers.alt);
        self.place_via(at);
        self.tool = Tool::Via { cursor: Some(at) };
        cx.notify();
    }

    /// Put a via at `at` (one undo), cutting any track it lands part way
    /// along so both halves end on it; none if there's one there already.
    fn place_via(&mut self, at: Pt) {
        let (diameter, drill) = self.stitch_via();
        let Some(board) = self.board_ref() else {
            return;
        };
        if board.vias.iter().any(|v| v.at.distance(at) < 0.01) {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.place_via(at, diameter, drill);
        }
    }

    /// The cursor with the Via tool on.
    pub(crate) fn via_move(&mut self, sheet: Pt, alt: bool, cx: &mut Context<Self>) {
        if let Some(bp) = self.board_point(sheet) {
            let cursor = Some(self.via_snap(bp, alt));
            self.tool = Tool::Via { cursor };
            cx.notify();
        }
    }

    /// The via the tool would drop, to show: where, and how big.
    pub(crate) fn via_shown(&self) -> Option<(Vec<Pt>, f64)> {
        let Tool::Via { cursor: Some(at) } = self.tool else {
            return None;
        };
        Some((vec![at], self.stitch_via().0))
    }
}
