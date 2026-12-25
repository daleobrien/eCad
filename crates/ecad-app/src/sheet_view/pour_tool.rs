//! Drawing and shaping pours on the board. The Pour tool (in the PCB
//! toolbar) draws a pour's outline: click its corners, then click the first
//! corner again or double-click to close it, and the pour fills it on the
//! active layer. Clicking a pour's copper picks it, showing its settings
//! in the Pours activity;
//! a picked pour with its own outline shows handles on its corners to
//! drag.

use super::*;
use ecad_core::Zone;

/// How near (pixels) the first corner a click closes the outline.
const CLOSE_PIXELS: f64 = 8.0;

impl SheetView {
    /// Start or stop drawing a pour.
    pub(crate) fn toggle_pour_tool(&mut self, cx: &mut Context<Self>) {
        if self.tool.is_outline() {
            self.tool = Tool::Select;
            cx.notify();
        } else {
            self.start_outline(false, cx);
        }
    }

    /// Start drawing a pour's outline, or a keep-out's.
    pub(super) fn start_outline(&mut self, keepout: bool, cx: &mut Context<Self>) {
        if self.tool.is_route() {
            self.toggle_routing(cx);
        }
        let line = Stroke::default();
        self.take_up(Tool::Outline { keepout, line });
        self.pcb.selection.clear();
        self.pcb.picked_pour = None;
        self.pcb.picked_keepout = None;
        cx.notify();
    }

    /// A click while drawing a pour: a corner, or closing the outline.
    pub(crate) fn pour_click(&mut self, sheet: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        let q = bp.snapped(if ev.modifiers.alt { 0.1 } else { 0.5 });
        let scale = self.board_ref().map_or(1.0, |board| board.scale);
        let reach = CLOSE_PIXELS / (self.viewport.zoom.max(0.0001) as f64 * scale);
        let Some(Stroke { points, cursor }) = self.tool.outline_mut() else {
            return;
        };
        let on_first = points
            .first()
            .is_some_and(|first| first.distance(q) <= reach);
        if !on_first && points.last().is_none_or(|last| last.distance(q) > 1e-6) {
            points.push(q);
        }
        if (on_first || ev.click_count >= 2) && points.len() >= 3 {
            let outline = std::mem::take(points);
            self.finish_pour(outline, cx);
            return;
        }
        *cursor = Some(q);
        cx.notify();
    }

    /// The cursor while drawing a pour.
    pub(crate) fn pour_move(&mut self, sheet: Pt, alt: bool, cx: &mut Context<Self>) {
        let bp = self.board_point(sheet);
        if let (Some(bp), Some(line)) = (bp, self.tool.outline_mut()) {
            line.cursor = Some(bp.snapped(if alt { 0.1 } else { 0.5 }));
            cx.notify();
        }
    }

    /// Esc while drawing: drop the corners so far, or stop.
    pub(crate) fn pour_escape(&mut self, cx: &mut Context<Self>) {
        match self.tool.outline_mut() {
            Some(line) if !line.points.is_empty() => line.clear(),
            _ => self.tool = Tool::Select,
        }
        cx.notify();
    }

    /// Backspace while drawing: take the last corner back.
    pub(crate) fn pour_back(&mut self, cx: &mut Context<Self>) {
        if let Some(line) = self.tool.outline_mut() {
            line.points.pop();
        }
        cx.notify();
    }

    /// Add a pour filling `outline` on the active layer, and pick it.
    fn finish_pour(&mut self, outline: Vec<Pt>, cx: &mut Context<Self>) {
        let drawn = std::mem::take(&mut self.tool);
        if matches!(drawn, Tool::Outline { keepout: true, .. }) {
            self.finish_keepout(outline, cx);
            return;
        }
        let mut zone = Zone::new(&self.likely_pour_net(), self.routing.layer);
        zone.outline = outline;
        let id = zone.id;
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.zones.push(zone);
        }
        self.show_pour(id);
        cx.notify();
    }

    /// Pick pour `id`, its card unfolded.
    pub(crate) fn pick_pour(&mut self, id: Uuid) {
        self.pcb.picked_pour = Some(id);
        self.pcb.picked_keepout = None;
        self.open.pour = true;
    }

    /// Pick pour `id` and open the Pours activity, where its settings are.
    pub(crate) fn show_pour(&mut self, id: Uuid) {
        self.pick_pour(id);
        self.open_activity(Activity::Pours);
    }

    /// The pour whose copper is at `bp`: on the active layer first.
    pub(crate) fn pour_at(&self, bp: Pt) -> Option<Uuid> {
        let fills = self.pour_fills_shown();
        let on = |active: bool| {
            fills
                .iter()
                .filter(|fill| (fill.layer == self.routing.layer) == active)
                .find(|fill| fill.contains(bp))
                .map(|fill| fill.zone)
        };
        on(true).or_else(|| on(false))
    }

    /// The corner of the picked pour's own outline at `bp`, if any.
    /// (Or of the picked keep-out's.)
    pub(crate) fn pour_corner_at(&self, bp: Pt) -> Option<(Uuid, usize)> {
        let board = self.board_ref()?;
        let (id, outline) = match (self.pcb.picked_keepout, self.pcb.picked_pour) {
            (Some(id), _) => (id, &board.keepouts.iter().find(|k| k.id == id)?.outline),
            (None, Some(id)) => (id, &board.zones.iter().find(|z| z.id == id)?.outline),
            (None, None) => return None,
        };
        let reach = 6.0 / (self.viewport.zoom.max(0.0001) as f64 * board.scale);
        outline
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.distance(bp)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| (id, i))
    }

    /// Move corner `index` of pour `zone` to `to`.
    /// (Or of keep-out `zone`.)
    pub(crate) fn move_pour_corner(&mut self, zone: Uuid, index: usize, to: Pt) {
        let Some(board) = self.board_mut() else {
            return;
        };
        let outline = match board.zones.iter_mut().find(|z| z.id == zone) {
            Some(z) => Some(&mut z.outline),
            None => board
                .keepouts
                .iter_mut()
                .find(|k| k.id == zone)
                .map(|k| &mut k.outline),
        };
        if let Some(corner) = outline.and_then(|o| o.get_mut(index)) {
            *corner = to;
        }
    }

    /// Give pour `id` an outline of its own, a copy of the board's, to shape
    /// by its corners; or, with `whole`, fill the whole board again.
    pub(crate) fn set_pour_outline(&mut self, id: Uuid, whole: bool, cx: &mut Context<Self>) {
        let board_outline = self
            .board_ref()
            .map(|b| b.outline.clone())
            .unwrap_or_default();
        self.commit_edit(cx);
        self.edit(|this| {
            this.board_mut()
                .and_then(|board| board.zones.iter_mut().find(|z| z.id == id))
                .is_some_and(|zone| {
                    let outline = if whole { Vec::new() } else { board_outline };
                    std::mem::replace(&mut zone.outline, outline) != zone.outline
                })
        });
        cx.notify();
    }

    /// The outline to draw over the board: the one being drawn, or the
    /// picked pour's.
    pub(crate) fn pour_outline_shown(&self) -> Option<(Vec<Pt>, bool, bool)> {
        if let Some(line) = self.tool.outline() {
            return Some((line.points.clone(), false, true));
        }
        if let Some(id) = self.pcb.picked_keepout {
            let board = self.board_ref()?;
            let keepout = board.keepouts.iter().find(|k| k.id == id)?;
            return Some((keepout.outline.clone(), true, true));
        }
        let id = self.pcb.picked_pour?;
        let board = self.board_ref()?;
        let zone = board.zones.iter().find(|z| z.id == id)?;
        if zone.outline.len() >= 3 {
            Some((zone.outline.clone(), true, true))
        } else {
            Some((board.outline.clone(), true, false))
        }
    }
}
