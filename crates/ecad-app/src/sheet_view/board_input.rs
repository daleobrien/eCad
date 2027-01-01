//! Mouse handling on the PCB: pressing, dragging and releasing footprints
//! (turning one is `turn_drag.rs`),
//! tracks, vias, the board outline and band selection. A press is offered to
//! each thing that may be there in turn, and the first to take it has it.

use super::click_through::BoardPick;
use super::*;
use ecad_core::board_text::BoardTextField;
use ecad_core::edge_curve;
use ecad_core::edge_edit::{self, EdgeId, EdgePart, EdgeRefused};
use ecad_core::Corner;

/// A press on the board, as each part of `board_mouse_down` looks at it.
struct BoardPress {
    /// Where it is, on the sheet and on the board.
    sheet: Pt,
    bp: Pt,
    /// Shift or ⌘ is held: what's pressed is added to what's selected, or
    /// taken out.
    toggling: bool,
    clicks: usize,
    /// The grid a drag goes by, and a draft's or a text's.
    pitch: f64,
    fine_pitch: f64,
    /// A footprint clicked through to is the one held, whatever's over it.
    held: bool,
    /// The piece of a track picked before the press.
    piece: Option<TrackPiece>,
    /// The board's outline, or a hole's, picked before the press.
    edge_was: Option<EdgeId>,
    /// The corner or side of it picked.
    part_was: Option<EdgePart>,
}

impl SheetView {
    /// The order is what a press does: see `input_tests.rs`.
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
        let toggling = ev.modifiers.shift || ev.modifiers.secondary(cx);
        if self.press_over_board(bp, toggling, cx) {
            return;
        }
        let press = &self.begin_board_press(sheet, bp, toggling, ev);
        if self.press_laid_route(press, cx)
            || self.press_track_part(press, cx)
            || self.press_area_corner(press, cx)
        {
            return;
        }
        // Any other click puts the pour or keep-out down, and goes on (a
        // click on its copper picks it again, on release).
        self.pcb.unpick_areas();
        let taken = self.press_edge_corner(press, cx)
            || self.press_draft(press, cx)
            || self.press_text(press, cx)
            || self.press_footprint(press, cx)
            || self.press_copper(press, cx)
            || self.press_edge(press, cx)
            || self.press_picked_hole(press, cx)
            || self.press_bare_board(press, cx);
        if !taken {
            self.press_off_board(press, cx);
        }
    }

    // Each of these says whether it took the press.

    /// What's drawn over everything on the board: a stroke to start, the
    /// handle to turn by, a suggestion's ghost.
    fn press_over_board(&mut self, bp: Pt, toggling: bool, cx: &mut Context<Self>) -> bool {
        // With Sketch armed, pressing starts the stroke.
        if self.routing.sketch_press(bp) {
            cx.notify();
            return true;
        }
        // The selected footprint's handle is over everything else.
        if !toggling && self.press_turn_handle(bp) {
            cx.notify();
            return true;
        }
        // Clicking a suggested route's ghost lays it.
        if let Some(index) = self.suggestion_at(bp) {
            self.accept_suggestion(index);
            cx.notify();
            return true;
        }
        false
    }

    /// Note the press, and put down what was picked on the sheet. What was
    /// picked on the board before is looked at first.
    fn begin_board_press(
        &mut self,
        sheet: Pt,
        bp: Pt,
        toggling: bool,
        ev: &MouseDownEvent,
    ) -> BoardPress {
        // Clicked again there, what's picked gives way to what's under it
        // once the button is let go without a drag.
        let again = !toggling && self.pressed_there(bp);
        let picked = self.pcb.picked().filter(|_| again);
        let piece = self.picked_piece();
        let next = picked.and_then(|picked| self.board_next_under(picked, bp));
        // A footprint clicked through to is the one held, whatever's over it.
        let held = matches!(picked, Some(BoardPick::Item(id))
            if self.board_placements_at(bp).contains(&id));
        let part_was = self.pcb.edge_part();
        let edge_was = self.pcb.press(bp, next);
        self.routing.unpick_connections();
        self.schematic.clear();
        BoardPress {
            sheet,
            bp,
            toggling,
            clicks: ev.click_count,
            pitch: if ev.modifiers.alt { 0.1 } else { 0.5 },
            fine_pitch: if ev.modifiers.alt { 0.01 } else { 0.05 },
            held,
            piece,
            edge_was,
            part_was,
        }
    }

    /// Pressing a track the new router laid gets ready to drag the route
    /// somewhere new.
    fn press_laid_route(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if !press.toggling && !press.held && self.press_route(press.bp) {
            cx.notify();
            return true;
        }
        false
    }

    /// Pressing the track selected on its own picks a piece or a corner of
    /// it to drag.
    fn press_track_part(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if !press.toggling && self.press_selected_track(press.bp, press.pitch) {
            // A piece just picked stays; it takes another click to go on.
            let now = self.picked_piece();
            if now.is_some_and(|now| press.piece.is_none_or(|was| was.index != now.index)) {
                self.pcb.press_picked();
            }
            cx.notify();
            return true;
        }
        false
    }

    /// The picked pour's or keep-out's corners can be dragged.
    fn press_area_corner(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if let Some((zone, index)) = self.pour_corner_at(press.bp).filter(|_| !press.toggling) {
            self.pcb.deselect();
            self.pcb.begin_drag(BoardDrag::PourCorner {
                zone,
                index,
                recorded: false,
                pitch: press.pitch,
            });
            cx.notify();
            return true;
        }
        false
    }

    /// An edge's corners, and the middles of its sides, can only be dragged
    /// once it is picked.
    fn press_edge_corner(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        let corner = press
            .edge_was
            .and_then(|edge| Some((edge, self.edge_corner_at(edge, press.bp)?)));
        if let Some((edge, index)) = corner {
            self.pcb.select_edge(edge);
            self.pcb.pick_edge_part(Some(EdgePart::Corner(index)));
            self.panels.show_properties();
            self.pcb.begin_drag(BoardDrag::Corner {
                edge,
                index,
                recorded: false,
                pitch: press.pitch,
            });
            cx.notify();
            return true;
        }
        let middle = press
            .edge_was
            .and_then(|edge| Some((edge, self.edge_middle_at(edge, press.bp)?)));
        if let Some((edge, side)) = middle {
            self.pcb.select_edge(edge);
            self.pick_side(press, side);
            self.pcb.begin_drag(BoardDrag::EdgeMiddle {
                edge,
                side,
                grab: press.bp,
                pitch: press.pitch,
            });
            cx.notify();
            return true;
        }
        false
    }

    /// A pad or drawing of a footprint being drawn.
    fn press_draft(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if let Some(id) = self.board_draft_at(press.bp).filter(|_| !press.held) {
            if press.toggling {
                self.pcb.toggle_selected(id);
                self.pcb.end_drag();
            } else {
                self.pcb.select_held(id);
                self.panels.show_properties();
                let reference = self
                    .board_ref()
                    .and_then(|board| board.drafts.iter().find(|d| d.id == id))
                    .map(|d| d.bounds().center())
                    .unwrap_or(press.bp);
                self.pcb.begin_drag(BoardDrag::Move {
                    start: press.bp,
                    reference,
                    applied: Pt::ORIGIN,
                    recorded: false,
                    pitch: press.fine_pitch,
                });
            }
            cx.notify();
            return true;
        }
        false
    }

    /// The user's own text, typed in by a double-click.
    fn press_text(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if let Some(id) = self.board_text_at(press.bp).filter(|_| !press.held) {
            if press.clicks >= 2 && !press.toggling {
                self.pcb.select_only(id);
                self.panels.show_properties();
                self.start_board_text_edit(id, BoardTextField::Words, cx);
                return true;
            }
            if press.toggling {
                self.pcb.toggle_selected(id);
                self.pcb.end_drag();
            } else {
                self.pcb.select_held(id);
                self.panels.show_properties();
                let texts = self.board_ref().map(|board| &board.texts);
                self.pcb.begin_drag(BoardDrag::Move {
                    start: press.bp,
                    reference: texts
                        .and_then(|texts| texts.iter().find(|t| t.id == id))
                        .map_or(press.bp, |t| t.at),
                    applied: Pt::ORIGIN,
                    recorded: false,
                    pitch: press.fine_pitch,
                });
            }
            cx.notify();
            return true;
        }
        false
    }

    /// A footprint, and the pad of it pressed.
    fn press_footprint(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        // A track or via over a footprint wins over the footprint, unless
        // the press is on one of its pads.
        let copper_first = if !press.held && self.board_pad_at(press.bp).is_none() {
            self.board_copper_at(press.bp)
        } else {
            None
        };
        let under = if copper_first.is_none() {
            self.board_placements_at(press.bp)
        } else {
            Vec::new()
        };
        // One already selected is the one pressed, even with others over it,
        // so it can be dragged. Shift adds the first instead.
        let pressed = under
            .iter()
            .find(|id| !press.toggling && self.pcb.selection().contains(id))
            .or(under.first());
        if let Some(&id) = pressed {
            // A click on a pad picks the pad too, lighting up its net.
            self.pcb.pick_pad(self.board_pad_of(id, press.bp));
            if press.clicks >= 2 && !press.toggling {
                // Double-clicking a footprint picks it alone.
                self.pcb.select_only(id);
            }
            if press.toggling {
                self.pcb.toggle_selected(id);
            } else {
                self.pcb.select_held(id);
                // Clicking a footprint shows its placement's details.
                self.panels.show_properties();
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
            self.pcb.begin_drag(BoardDrag::Move {
                start: press.bp,
                reference,
                applied: Pt::ORIGIN,
                recorded: false,
                pitch: press.pitch,
            });
            cx.notify();
            return true;
        }
        false
    }

    /// A track or via.
    fn press_copper(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if let Some(id) = self.board_copper_at(press.bp) {
            if press.toggling {
                self.pcb.toggle_selected(id);
            } else {
                self.pcb.select_only(id);
                // Its details: its net, and ways to route it.
                self.panels.show_properties();
            }
            self.pcb.end_drag();
            // A via can be dragged, the tracks ending on it following.
            if !press.toggling {
                self.press_via(id, press.bp, press.pitch);
            }
            cx.notify();
            return true;
        }
        false
    }

    /// Pick side `side` of the edge picked. One just picked stays: it takes
    /// another click to go on to what's under it.
    fn pick_side(&mut self, press: &BoardPress, side: usize) {
        let part = Some(EdgePart::Side(side));
        self.pcb.pick_edge_part(part);
        if press.part_was != part {
            self.pcb.press_picked();
        }
    }

    /// The board's edge picks its outline, and a hole's the hole. Picked
    /// already, it's the side pressed.
    fn press_edge(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        if let Some(edge) = self.board_edge_at(press.bp) {
            self.pcb.select_edge(edge);
            let side = press
                .edge_was
                .filter(|was| *was == edge)
                .and_then(|_| self.board_ref()?.edge(edge))
                .and_then(|corners| edge_edit::side_at(&corners, press.bp));
            if let Some(side) = side {
                self.pick_side(press, side);
            }
            self.panels.show_properties();
            self.pcb.end_drag();
            cx.notify();
            return true;
        }
        false
    }

    /// Inside the hole picked, a drag moves it.
    fn press_picked_hole(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        let Some(EdgeId::Cutout(id)) = press.edge_was.filter(|_| !press.toggling) else {
            return false;
        };
        if !self.cutouts_at(press.bp).contains(&id) {
            return false;
        }
        let edge = EdgeId::Cutout(id);
        self.pcb.select_edge(edge);
        self.pcb.begin_drag(BoardDrag::Edge {
            edge,
            start: press.bp,
            applied: Pt::ORIGIN,
            recorded: false,
            pitch: press.pitch,
        });
        cx.notify();
        true
    }

    /// Bare board starts a box.
    fn press_bare_board(&mut self, press: &BoardPress, cx: &mut Context<Self>) -> bool {
        let inside = self.board_is_endless()
            || self.board_ref().is_some_and(|board| {
                ecad_core::geometry::polygon_contains(&board.outline, press.bp)
            });
        if inside {
            if !press.toggling {
                self.pcb.deselect();
            }
            self.pcb.begin_drag(BoardDrag::Band {
                origin: press.bp,
                current: press.bp,
            });
            cx.notify();
            return true;
        }
        false
    }

    /// Off the board's edge, a drag moves the board on the sheet.
    fn press_off_board(&mut self, press: &BoardPress, cx: &mut Context<Self>) {
        if let Some(origin) = self.board_ref().map(|board| board.origin) {
            self.pcb.begin_drag(BoardDrag::AreaMove {
                start: press.sheet,
                origin,
                recorded: false,
            });
        }
        cx.notify();
    }

    pub(crate) fn board_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let sheet = self.model_at(ev.position);
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        if self.sketch_drag(bp) || self.pcb.drag_route(bp) || self.drag_turn(bp, ev.modifiers.alt) {
            cx.notify();
            return;
        }
        match self.pcb.drag() {
            // Handled above.
            BoardDrag::Nudge { .. } | BoardDrag::Turn { .. } => {}
            BoardDrag::Idle => {
                let hot = self.board_hover_at(bp);
                let edge = self.board_edge_at(bp).filter(|_| hot.is_none());
                if self.pcb.point_at(hot, edge) {
                    cx.notify();
                }
            }
            BoardDrag::Move {
                start,
                reference,
                applied,
                recorded,
                pitch,
            } => {
                let target = reference + (bp - start);
                let pitch = move_pitch(pitch, ev.modifiers.alt);
                self.drag_items(target, reference + applied, recorded, pitch, cx);
            }
            BoardDrag::Corner {
                edge,
                index,
                recorded,
                pitch,
            } => {
                self.drag_edge(edge, recorded, cx, |corners| {
                    edge_edit::with_corner_at(corners, index, bp.snapped(pitch))
                });
            }
            BoardDrag::EdgeMiddle {
                edge,
                side,
                grab,
                pitch,
            } if self.edge_side_bends(edge, side) => {
                let bent = self.dragged_far(grab, bp)
                    && self.bend_side(edge, side, bp.snapped(pitch), false, cx);
                if bent {
                    self.pcb.press_picked();
                    self.pcb.begin_drag(BoardDrag::EdgeBend {
                        edge,
                        side,
                        recorded: true,
                        pitch,
                    });
                }
            }
            BoardDrag::EdgeBend {
                edge,
                side,
                recorded,
                pitch,
            } => {
                self.bend_side(edge, side, bp.snapped(pitch), recorded, cx);
            }
            BoardDrag::EdgeMiddle {
                edge,
                side,
                grab,
                pitch,
            } => {
                let added = self.dragged_far(grab, bp)
                    && self.drag_edge(edge, false, cx, |corners| {
                        edge_edit::with_corner_added(corners, side, bp.snapped(pitch))
                    });
                if added {
                    self.pcb.pick_edge_part(Some(EdgePart::Corner(side + 1)));
                    self.panels.show_properties();
                    self.pcb.press_picked();
                    self.pcb.begin_drag(BoardDrag::Corner {
                        edge,
                        index: side + 1,
                        recorded: true,
                        pitch,
                    });
                }
            }
            BoardDrag::Edge {
                edge,
                start,
                applied,
                recorded,
                pitch,
            } => {
                let pitch = move_pitch(pitch, ev.modifiers.alt);
                let delta = (bp - start).snapped(pitch) - applied;
                if delta.length() > 1e-9 {
                    self.drag_edge(edge, recorded, cx, |corners| {
                        Ok(edge_edit::moved(corners, delta))
                    });
                    self.pcb.moved_by(delta, pitch);
                }
            }
            BoardDrag::Band { origin, .. } => self.drag_board_band(origin, bp, cx),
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
                pitch,
            } => {
                if !recorded {
                    self.push_undo();
                }
                self.move_pour_corner(zone, index, bp.snapped(pitch));
                self.pcb.drag_recorded();
                cx.notify();
            }
            BoardDrag::AreaMove {
                start,
                origin,
                recorded,
            } => self.drag_board_to(origin + (sheet - start), recorded, cx),
        }
    }

    /// Move what's selected from `now` to the grid point of `pitch` nearest
    /// `target`. Nothing's done until that's somewhere else.
    fn drag_items(
        &mut self,
        target: Pt,
        now: Pt,
        recorded: bool,
        pitch: f64,
        cx: &mut Context<Self>,
    ) {
        let delta = target.snapped(pitch) - now;
        if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
            if !recorded {
                // What the move changes shows against how it was.
                let before = self.routability();
                self.push_undo();
                self.routing.move_began(before);
            }
            let ids = self.pcb.selection().clone();
            if let Some(board) = self.board_mut() {
                board.move_items(&ids, delta);
            }
            self.pcb.moved_by(delta, pitch);
            cx.notify();
        }
    }

    /// Whether side `side` of `edge` is an arc.
    fn edge_side_bends(&self, edge: EdgeId, side: usize) -> bool {
        let corners = self.board_ref().and_then(|board| board.edge(edge));
        corners.is_some_and(|corners| edge_curve::radius(&corners, side).is_some())
    }

    /// Bend side `side` of `edge` out as far as `to`, as a drag goes on.
    fn bend_side(
        &mut self,
        edge: EdgeId,
        side: usize,
        to: Pt,
        recorded: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.drag_edge(edge, recorded, cx, |corners| {
            edge_curve::with_side_through(corners, side, to)
        })
    }

    /// Change `edge` by `change` as a drag goes on. Where that would make it
    /// cross itself it stays as it last was. Whether it changed.
    fn drag_edge(
        &mut self,
        edge: EdgeId,
        recorded: bool,
        cx: &mut Context<Self>,
        change: impl FnOnce(&[Corner]) -> Result<Vec<Corner>, EdgeRefused>,
    ) -> bool {
        let Some(mut after) = self.board_ref().cloned() else {
            return false;
        };
        let changed = after
            .edge(edge)
            .ok_or(EdgeRefused::Missing)
            .and_then(|corners| change(&corners))
            .and_then(|corners| after.set_edge(edge, corners));
        cx.notify();
        match changed {
            Ok(true) => {
                if !recorded {
                    self.push_undo();
                }
                if let Some(board) = self.board_mut() {
                    *board = after;
                }
                self.pcb.drag_recorded();
                true
            }
            Ok(false) => false,
            Err(refused) => {
                self.notice(refused.to_string());
                false
            }
        }
    }

    /// Select what's all inside the box from `origin` to `bp`.
    fn drag_board_band(&mut self, origin: Pt, bp: Pt, cx: &mut Context<Self>) {
        let band = Rect::from_corners(origin, bp);
        let mut ids: HashSet<Uuid> = HashSet::new();
        if let Some(board) = self.board_ref() {
            for placement in &board.placements {
                if let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) {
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
                if band.contains(Pt::new(b.x, b.y)) && band.contains(Pt::new(b.max_x(), b.max_y()))
                {
                    ids.insert(id);
                }
            }
        }
        self.pcb.band_to(bp, ids);
        cx.notify();
    }

    /// Move the board on the sheet, its origin to the grid point nearest `to`.
    fn drag_board_to(&mut self, to: Pt, recorded: bool, cx: &mut Context<Self>) {
        let to = to.snapped(0.5);
        if !recorded {
            self.push_undo();
        }
        if let Some(board) = self.board_mut() {
            board.origin = to;
        }
        self.pcb.drag_recorded();
        cx.notify();
    }

    pub(crate) fn board_mouse_up(&mut self, cx: &mut Context<Self>) {
        if self.sketch_release(cx) {
            return;
        }
        let next = self.pcb.take_next_under();
        let next = next.filter(|_| self.board_press_was_click());
        let released = self.release_route(cx);
        if let (Some(next), Some(at)) = (next, self.pcb.last_press()) {
            self.pick_on_board(next, at);
            self.pcb.end_drag();
            self.pcb.hover_over(self.board_hover_at(at));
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
        if let BoardDrag::Band { origin, current } = self.pcb.drag() {
            if origin.distance(current) < 1e-6 && self.pcb.selection().is_empty() {
                if let Some(&hole) = self.cutouts_at(origin).first() {
                    self.pcb.select_edge(EdgeId::Cutout(hole));
                    self.panels.show_properties();
                } else if let Some(&pour) = self.pours_at(origin).first() {
                    self.show_pour(pour);
                } else {
                    match self.keepouts_at(origin).first() {
                        Some(&id) => {
                            self.pcb.pick_keepout(id);
                            self.panels.show_properties();
                        }
                        None => self.pcb.unpick_keepout(),
                    }
                }
            }
        }
        if let BoardDrag::Move {
            start,
            recorded: false,
            ..
        } = self.pcb.drag()
        {
            self.pcb.hover_over(self.board_hover_at(start));
        }
        // Footprints moved or turned: the routes they carry follow.
        if let Some(moved) = self.pcb.dragged_placements() {
            self.pcb.end_drag();
            self.reflow_moved(&moved, cx);
            cx.notify();
        }
        if self.pcb.is_dragging() {
            self.pcb.end_drag();
            cx.notify();
        }
    }
}

/// The grid what's moved goes by now, the last having been `pitch`. Drafts
/// and texts move on the fine footprint grid, footprints on the board's.
fn move_pitch(pitch: f64, alt: bool) -> f64 {
    match (pitch < 0.1, alt) {
        (true, true) => 0.01,
        (true, false) => 0.05,
        (false, true) => 0.1,
        (false, false) => 0.5,
    }
}
