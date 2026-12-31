//! Mouse handling on the PCB: pressing, dragging and releasing footprints
//! (turning one is `turn_drag.rs`),
//! tracks, vias, the board outline and band selection.

use super::click_through::BoardPick;
use super::*;
use ecad_core::board_text::BoardTextField;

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
        let toggling = ev.modifiers.shift || ev.modifiers.secondary(cx);
        // The selected footprint's handle is over everything else.
        if !toggling && self.press_turn_handle(bp) {
            cx.notify();
            return;
        }
        // Clicking a suggested route's ghost lays it.
        if let Some(index) = self.suggestion_at(bp) {
            self.accept_suggestion(index);
            cx.notify();
            return;
        }
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        self.pcb.pad = None;
        // Clicked again there, what's picked gives way to what's under it
        // once the button is let go without a drag.
        let again = !toggling && self.pressed_there(bp);
        let picked = self.board_picked().filter(|_| again);
        let piece = self.picked_piece();
        self.pcb.next_under = picked.and_then(|picked| self.board_next_under(picked, bp));
        // A footprint clicked through to is the one held, whatever's over it.
        let held = matches!(picked, Some(BoardPick::Item(id))
            if self.board_placements_at(bp).contains(&id));
        self.pcb.last_press = Some(bp);
        self.routing.picked_connections.clear();
        self.net_pick = None;
        self.selection.clear();
        self.hover = None;
        self.drag = Drag::Idle;
        // The outline's corners can only be dragged once it is selected.
        let outline_was_selected = std::mem::take(&mut self.pcb.outline_selected);
        // Pressing the track selected on its own picks a piece or a corner
        // of it to drag.
        self.pcb.track_piece = None;
        // Pressing a track the new router laid gets ready to drag the
        // route somewhere new.
        if !toggling && !held && self.press_route(bp) {
            cx.notify();
            return;
        }
        if !toggling && self.press_selected_track(bp, pitch) {
            // A piece just picked stays; it takes another click to go on.
            let now = self.picked_piece();
            if now.is_some_and(|now| piece.is_none_or(|was| was.index != now.index)) {
                self.pcb.next_under = None;
            }
            cx.notify();
            return;
        }
        // The picked pour's corners can be dragged; any other click puts
        // the pour down (a click on its copper picks it again, on release).
        if let Some((zone, index)) = self.pour_corner_at(bp).filter(|_| !toggling) {
            self.pcb.selection.clear();
            self.pcb.drag = BoardDrag::PourCorner {
                zone,
                index,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        self.pcb.picked_pour = None;
        self.pcb.picked_keepout = None;

        if let Some(index) = self.board_corner_at(bp).filter(|_| outline_was_selected) {
            self.pcb.outline_selected = true;
            self.pcb.selection.clear();
            self.pcb.drag = BoardDrag::Corner {
                index,
                recorded: false,
                pitch,
            };
            cx.notify();
            return;
        }
        if let Some(id) = self.board_draft_at(bp).filter(|_| !held) {
            if toggling {
                if !self.pcb.selection.remove(&id) {
                    self.pcb.selection.insert(id);
                }
                self.pcb.drag = BoardDrag::Idle;
            } else {
                if !self.pcb.selection.contains(&id) {
                    self.pcb.selection.clear();
                    self.pcb.selection.insert(id);
                }
                self.show_properties();
                let reference = self
                    .board_ref()
                    .and_then(|board| board.drafts.iter().find(|d| d.id == id))
                    .map(|d| d.bounds().center())
                    .unwrap_or(bp);
                self.pcb.drag = BoardDrag::Move {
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
        if let Some(id) = self.board_text_at(bp).filter(|_| !held) {
            if ev.click_count >= 2 && !toggling {
                self.pcb.selection = HashSet::from([id]);
                self.show_properties();
                self.start_board_text_edit(id, BoardTextField::Words, cx);
                return;
            }
            if toggling {
                if !self.pcb.selection.remove(&id) {
                    self.pcb.selection.insert(id);
                }
                self.pcb.drag = BoardDrag::Idle;
            } else {
                if !self.pcb.selection.contains(&id) {
                    self.pcb.selection = HashSet::from([id]);
                }
                self.show_properties();
                let texts = self.board_ref().map(|board| &board.texts);
                self.pcb.drag = BoardDrag::Move {
                    start: bp,
                    reference: texts
                        .and_then(|texts| texts.iter().find(|t| t.id == id))
                        .map_or(bp, |t| t.at),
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
        let copper_first = if !held && self.board_pad_at(bp).is_none() {
            self.board_copper_at(bp)
        } else {
            None
        };
        let under = if copper_first.is_none() {
            self.board_placements_at(bp)
        } else {
            Vec::new()
        };
        // One already selected is the one pressed, even with others over it,
        // so it can be dragged. Shift adds the first instead.
        let pressed = under
            .iter()
            .find(|id| !toggling && self.pcb.selection.contains(id))
            .or(under.first());
        if let Some(&id) = pressed {
            // A click on a pad picks the pad too, lighting up its net.
            self.pcb.pad = self.board_pad_of(id, bp);
            if ev.click_count >= 2 && !toggling {
                // Double-clicking a footprint picks it alone.
                self.pcb.selection = HashSet::from([id]);
            }
            if toggling {
                if !self.pcb.selection.remove(&id) {
                    self.pcb.selection.insert(id);
                }
            } else {
                if !self.pcb.selection.contains(&id) {
                    self.pcb.selection.clear();
                    self.pcb.selection.insert(id);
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
            self.pcb.drag = BoardDrag::Move {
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
                if !self.pcb.selection.remove(&id) {
                    self.pcb.selection.insert(id);
                }
            } else {
                self.pcb.selection.clear();
                self.pcb.selection.insert(id);
                // Its details: its net, and ways to route it.
                self.show_properties();
            }
            self.pcb.drag = BoardDrag::Idle;
            // A via can be dragged, the tracks ending on it following.
            if !toggling {
                self.press_via(id, bp, pitch);
            }
            cx.notify();
            return;
        }
        if !self.board_is_endless() && self.board_edge_at(bp) {
            self.pcb.outline_selected = true;
            self.pcb.selection.clear();
            self.pcb.drag = BoardDrag::Idle;
            cx.notify();
            return;
        }
        let inside = self.board_is_endless()
            || self
                .board_ref()
                .is_some_and(|board| ecad_core::geometry::polygon_contains(&board.outline, bp));
        if inside {
            if !toggling {
                self.pcb.selection.clear();
            }
            self.pcb.drag = BoardDrag::Band {
                origin: bp,
                current: bp,
            };
            cx.notify();
            return;
        }
        if let Some(origin) = self.board_ref().map(|board| board.origin) {
            self.pcb.drag = BoardDrag::AreaMove {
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
        if self.sketch_drag(bp) || self.drag_route(bp) || self.drag_turn(bp, ev.modifiers.alt) {
            cx.notify();
            return;
        }
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        match self.pcb.drag {
            // Handled above.
            BoardDrag::Nudge { .. } | BoardDrag::Turn { .. } => {}
            BoardDrag::Idle => {
                let hot = self.board_hover_at(bp);
                let edge = hot.is_none() && !self.board_is_endless() && self.board_edge_at(bp);
                if self.pcb.hover != hot || self.pcb.outline_hover != edge {
                    self.pcb.hover = hot;
                    self.pcb.outline_hover = edge;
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
                // Drafts and texts move on the fine footprint grid, footprints on the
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
                        self.routing.routability_before = Some(before);
                    }
                    let ids = self.pcb.selection.clone();
                    if let Some(board) = self.board_mut() {
                        board.move_items(&ids, delta);
                    }
                    self.pcb.drag = BoardDrag::Move {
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
                self.pcb.drag = BoardDrag::Corner {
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
                    let drafts = board.drafts.iter().map(|d| (d.id, d.bounds()));
                    let texts = board.texts.iter().map(|t| (t.id, t.bounds()));
                    for (id, b) in drafts.chain(texts) {
                        if band.contains(Pt::new(b.x, b.y))
                            && band.contains(Pt::new(b.max_x(), b.max_y()))
                        {
                            ids.insert(id);
                        }
                    }
                }
                self.pcb.selection = ids;
                self.pcb.drag = BoardDrag::Band {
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
                self.pcb.drag = BoardDrag::PourCorner {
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
                self.pcb.drag = BoardDrag::AreaMove {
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
        let next = self.pcb.next_under.take();
        let next = next.filter(|_| self.board_press_was_click());
        let released = self.release_route(cx);
        if let (Some(next), Some(at)) = (next, self.pcb.last_press) {
            self.pick_on_board(next, at);
            self.pcb.via_drag_ends.clear();
            self.pcb.drag = BoardDrag::Idle;
            self.pcb.hover = self.board_hover_at(at);
            cx.notify();
            return;
        }
        if released {
            cx.notify();
            return;
        }
        self.end_track_drag();
        self.end_via_drag();
        // A click (not a drag) on a pour's copper, with nothing else
        // there, picks the pour.
        if let BoardDrag::Band { origin, current } = self.pcb.drag {
            if origin.distance(current) < 1e-6 && self.pcb.selection.is_empty() {
                if let Some(&pour) = self.pours_at(origin).first() {
                    self.show_pour(pour);
                } else {
                    self.pcb.picked_keepout = self.keepouts_at(origin).first().copied();
                    if self.pcb.picked_keepout.is_some() {
                        self.show_properties();
                    }
                }
            }
        }
        if let BoardDrag::Move {
            start,
            recorded: false,
            ..
        } = self.pcb.drag
        {
            self.pcb.hover = self.board_hover_at(start);
        }
        // Footprints moved or turned: the routes they carry follow.
        if let Some(moved) = self.dragged_placements() {
            self.pcb.drag = BoardDrag::Idle;
            self.reflow_moved(&moved, cx);
            cx.notify();
        }
        if !matches!(self.pcb.drag, BoardDrag::Idle) {
            self.pcb.drag = BoardDrag::Idle;
            cx.notify();
        }
    }
}
