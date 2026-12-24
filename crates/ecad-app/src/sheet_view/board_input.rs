//! Mouse handling on the PCB: pressing, dragging and releasing footprints,
//! tracks, vias, the board outline and band selection.

use super::*;

impl SheetView {
    pub(crate) fn board_mouse_down(
        &mut self,
        sheet: Pt,
        ev: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.ensure_board_footprints();
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        // With Sketch armed, pressing starts the stroke.
        if self.sketch_press(bp) {
            cx.notify();
            return;
        }
        // Clicking a suggested route's ghost lays it.
        if let Some(index) = self.suggestion_at(bp) {
            self.accept_suggestion(index);
            cx.notify();
            return;
        }
        let toggling = ev.modifiers.shift || ev.modifiers.secondary(cx);
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        self.board_pad = None;
        self.via_in_pad = None;
        self.picked_connections.clear();
        self.net_pick = None;
        self.selection.clear();
        self.hover = None;
        self.drag = Drag::Idle;
        // The outline's corners can only be dragged once it is selected.
        let outline_was_selected = std::mem::take(&mut self.outline_selected);
        // Pressing the track selected on its own picks a piece or a corner
        // of it to drag.
        self.track_piece = None;
        // Pressing a track the new router laid gets ready to drag the
        // route somewhere new.
        if !toggling && self.press_route(bp) {
            cx.notify();
            return;
        }
        if !toggling && self.press_selected_track(bp, pitch) {
            cx.notify();
            return;
        }
        // The picked pour's corners can be dragged; any other click puts
        // the pour down (a click on its copper picks it again, on release).
        if let Some((zone, index)) = self.pour_corner_at(bp).filter(|_| !toggling) {
            self.board_selection.clear();
            self.board_drag = BoardDrag::PourCorner {
                zone,
                index,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        self.picked_pour = None;
        self.picked_keepout = None;

        if let Some(index) = self.board_corner_at(bp).filter(|_| outline_was_selected) {
            self.outline_selected = true;
            self.board_selection.clear();
            self.board_drag = BoardDrag::Corner {
                index,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        if let Some(id) = self.board_draft_at(bp) {
            if toggling {
                if !self.board_selection.remove(&id) {
                    self.board_selection.insert(id);
                }
                self.board_drag = BoardDrag::Idle;
            } else {
                if !self.board_selection.contains(&id) {
                    self.board_selection.clear();
                    self.board_selection.insert(id);
                }
                self.show_properties();
                let reference = self
                    .board_ref()
                    .and_then(|board| board.drafts.iter().find(|d| d.id == id))
                    .map(|d| d.bounds().center())
                    .unwrap_or(bp);
                self.board_drag = BoardDrag::Move {
                    start: bp,
                    reference,
                    applied: Pt::ORIGIN,
                    recorded: false,
                    pitch: if ev.modifiers.alt { 0.01 } else { 0.05 },
                };
            }
            cx.notify();
            return;
        }
        // A track or via over a footprint wins over the footprint, unless
        // the press is on one of its pads.
        let copper_first = if self.board_pad_at(bp).is_none() {
            self.board_copper_at(bp)
        } else {
            None
        };
        if let Some(id) = self
            .board_placement_at(bp)
            .filter(|_| copper_first.is_none())
        {
            // Clicked again, a footprint gives way to the via in its pad,
            // once the button is let go without a drag.
            if !toggling && self.board_selection == HashSet::from([id]) {
                self.via_in_pad = self.board_via_at(bp);
            }
            // A click on a pad picks the pad too, lighting up its net.
            self.board_pad = self.board_pad_at(bp).filter(|pad| pad.0 == id);
            if ev.click_count >= 2 && !toggling {
                // Double-clicking a footprint picks it alone.
                self.board_selection = HashSet::from([id]);
            }
            if toggling {
                if !self.board_selection.remove(&id) {
                    self.board_selection.insert(id);
                }
            } else {
                if !self.board_selection.contains(&id) {
                    self.board_selection.clear();
                    self.board_selection.insert(id);
                }
                // Clicking a footprint shows its placement's details.
                self.show_properties();
            }
            let reference = self
                .board_ref()
                .and_then(|board| {
                    board
                        .placements
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.offset)
                })
                .unwrap_or(Pt::ORIGIN);
            self.board_drag = BoardDrag::Move {
                start: bp,
                reference,
                applied: Pt::ORIGIN,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        if let Some(id) = self.board_copper_at(bp) {
            if toggling {
                if !self.board_selection.remove(&id) {
                    self.board_selection.insert(id);
                }
            } else {
                self.board_selection.clear();
                self.board_selection.insert(id);
                // Its details: its net, and ways to route it.
                self.show_properties();
            }
            self.board_drag = BoardDrag::Idle;
            // A via can be dragged, the tracks ending on it following.
            if !toggling {
                self.press_via(id, bp, pitch);
            }
            cx.notify();
            return;
        }
        if !self.board_is_endless() && self.board_edge_at(bp) {
            self.outline_selected = true;
            self.board_selection.clear();
            self.board_drag = BoardDrag::Idle;
            cx.notify();
            return;
        }
        let inside = self.board_is_endless()
            || self
                .board_ref()
                .is_some_and(|board| ecad_core::geometry::polygon_contains(&board.outline, bp));
        if inside {
            if !toggling {
                self.board_selection.clear();
            }
            self.board_drag = BoardDrag::Band {
                origin: bp,
                current: bp,
            };
            cx.notify();
            return;
        }
        if let Some(origin) = self.board_ref().map(|board| board.origin) {
            self.board_drag = BoardDrag::AreaMove {
                start: sheet,
                origin,
                recorded: false,
            };
        }
        cx.notify();
    }

    pub(crate) fn board_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let sheet = self.model_at(ev.position);
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        if self.sketch_drag(bp) || self.drag_route(bp) {
            cx.notify();
            return;
        }
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        match self.board_drag {
            // Handled above.
            BoardDrag::Nudge { .. } => {}
            BoardDrag::Idle => {
                let hot = self.board_placement_at(bp);
                let edge = hot.is_none() && !self.board_is_endless() && self.board_edge_at(bp);
                if self.board_hover != hot || self.outline_hover != edge {
                    self.board_hover = hot;
                    self.outline_hover = edge;
                    cx.notify();
                }
            }
            BoardDrag::Move {
                start,
                reference,
                applied,
                recorded,
                pitch: drag_pitch,
            } => {
                // Drafts move on the fine footprint grid, footprints on the
                // board's.
                let pitch = if drag_pitch < 0.1 {
                    if ev.modifiers.alt {
                        0.01
                    } else {
                        0.05
                    }
                } else {
                    pitch
                };
                let target = (reference + (bp - start)).snapped(pitch);
                let delta = target - (reference + applied);
                if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
                    if !recorded {
                        // What the move changes shows against how it was.
                        let before = self.routability();
                        self.push_undo();
                        self.routability_before = Some(before);
                    }
                    let ids = self.board_selection.clone();
                    if let Some(board) = self.board_mut() {
                        board.move_items(&ids, delta);
                    }
                    self.board_drag = BoardDrag::Move {
                        start,
                        reference,
                        applied: applied + delta,
                        recorded: true,
                        pitch,
                    };
                    cx.notify();
                }
            }
            BoardDrag::Corner {
                index,
                recorded,
                pitch: drag_pitch,
            } => {
                let q = bp.snapped(drag_pitch);
                if !recorded {
                    self.push_undo();
                }
                if let Some(board) = self.board_mut() {
                    if index < board.outline.len() {
                        board.outline[index] = q;
                    }
                }
                self.board_drag = BoardDrag::Corner {
                    index,
                    recorded: true,
                    pitch: drag_pitch,
                };
                cx.notify();
            }
            BoardDrag::Band { origin, .. } => {
                let band = Rect::from_corners(origin, bp);
                let mut ids: HashSet<Uuid> = HashSet::new();
                if let Some(board) = self.board_ref() {
                    for placement in &board.placements {
                        if let Some(Some(footprint)) =
                            self.footprint_cache.get(&placement.footprint)
                        {
                            let b = footprint.placed_bounds(placement);
                            if band.contains(Pt::new(b.x, b.y))
                                && band.contains(Pt::new(b.max_x(), b.max_y()))
                            {
                                ids.insert(placement.id);
                            }
                        }
                    }
                }
                if let Some(board) = self.board_ref() {
                    for draft in &board.drafts {
                        let b = draft.bounds();
                        if band.contains(Pt::new(b.x, b.y))
                            && band.contains(Pt::new(b.max_x(), b.max_y()))
                        {
                            ids.insert(draft.id);
                        }
                    }
                }
                self.board_selection = ids;
                self.board_drag = BoardDrag::Band {
                    origin,
                    current: bp,
                };
                cx.notify();
            }
            BoardDrag::TrackPiece { .. } | BoardDrag::TrackCorner { .. } => {
                if self.drag_track_part(bp) {
                    cx.notify();
                }
            }
            BoardDrag::Via { .. } => {
                if self.drag_via(bp) {
                    cx.notify();
                }
            }
            BoardDrag::PourCorner {
                zone,
                index,
                recorded,
                pitch: drag_pitch,
            } => {
                if !recorded {
                    self.push_undo();
                }
                self.move_pour_corner(zone, index, bp.snapped(drag_pitch));
                self.board_drag = BoardDrag::PourCorner {
                    zone,
                    index,
                    recorded: true,
                    pitch: drag_pitch,
                };
                cx.notify();
            }
            BoardDrag::AreaMove {
                start,
                origin,
                recorded,
            } => {
                let d = Pt::new(sheet.x - start.x, sheet.y - start.y);
                let to = (origin + d).snapped(0.5);
                if !recorded {
                    self.push_undo();
                }
                if let Some(board) = self.board_mut() {
                    board.origin = to;
                }
                self.board_drag = BoardDrag::AreaMove {
                    start,
                    origin,
                    recorded: true,
                };
                cx.notify();
            }
        }
    }

    pub(crate) fn board_mouse_up(&mut self, cx: &mut Context<Self>) {
        if self.sketch_release(cx) {
            return;
        }
        if self.release_route(cx) {
            cx.notify();
            return;
        }
        self.end_track_drag();
        self.end_via_drag();
        // A click (not a drag) on a pour's copper, with nothing else
        // there, picks the pour.
        if let BoardDrag::Band { origin, current } = self.board_drag {
            if origin.distance(current) < 1e-6 && self.board_selection.is_empty() {
                if let Some(pour) = self.pour_at(origin) {
                    self.show_pour(pour);
                } else {
                    self.picked_keepout = self.keepout_at(origin);
                    if self.picked_keepout.is_some() {
                        self.show_properties();
                    }
                }
            }
        }
        // A second click on a footprint, on the via in its pad: the via.
        if let Some(via) = self.via_in_pad.take() {
            if matches!(
                self.board_drag,
                BoardDrag::Move {
                    recorded: false,
                    ..
                }
            ) {
                self.board_selection = HashSet::from([via]);
                self.board_pad = None;
                self.show_properties();
            }
        }
        // Footprints moved: the routes they carry follow.
        if matches!(self.board_drag, BoardDrag::Move { recorded: true, .. }) {
            let moved = self.board_selection.clone();
            self.board_drag = BoardDrag::Idle;
            self.reflow_moved(&moved, cx);
            cx.notify();
        }
        if !matches!(self.board_drag, BoardDrag::Idle) {
            self.board_drag = BoardDrag::Idle;
            cx.notify();
        }
    }
}
