use super::*;
use ecad_core::path_tidy::Anchor;

impl SheetView {
    pub(crate) fn start_board_field_edit(&mut self, field: BoardField, cx: &mut Context<Self>) {
        let buffer = self
            .board_ref()
            .map(|board| match field {
                BoardField::Scale => format!("{}", board.scale),
                BoardField::Width => format!("{}", board.outline_bounds().w),
                BoardField::Height => format!("{}", board.outline_bounds().h),
            })
            .unwrap_or_default();
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::BoardField(field),
            buffer: TextEdit::new(buffer),
        });
        cx.notify();
    }

    pub(crate) fn start_placement_field_edit(
        &mut self,
        id: Uuid,
        field: PlacementField,
        cx: &mut Context<Self>,
    ) {
        let buffer = self
            .board_ref()
            .and_then(|board| board.placements.iter().find(|p| p.id == id))
            .map(|placement| match field {
                PlacementField::Rotation => {
                    format!("{:.1}", placement.rotation.to_degrees().rem_euclid(360.0))
                }
                PlacementField::X => format!("{:.3}", placement.offset.x),
                PlacementField::Y => format!("{:.3}", placement.offset.y),
            })
            .unwrap_or_default();
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::PlacementField { id, field },
            buffer: TextEdit::new(buffer),
        });
        cx.notify();
    }

    /// Resize the board's outline to `w`×`h`, keeping its top-left corner.
    pub(crate) fn resize_board(&mut self, w: Option<f64>, h: Option<f64>) -> bool {
        if w.is_some_and(|v| v <= 0.0) || h.is_some_and(|v| v <= 0.0) {
            return false;
        }
        let Some(board) = self.board_mut() else {
            return false;
        };
        let b = board.outline_bounds();
        let nw = w.unwrap_or(b.w);
        let nh = h.unwrap_or(b.h);
        if (nw - b.w).abs() < 1e-9 && (nh - b.h).abs() < 1e-9 {
            return false;
        }
        if board.is_rectangle() {
            board.outline =
                ecad_core::Board::rectangle(ecad_core::Size::new(nw, nh), Pt::new(b.x, b.y));
        } else {
            let sx = nw / b.w.max(1e-9);
            let sy = nh / b.h.max(1e-9);
            for p in &mut board.outline {
                p.x = b.x + (p.x - b.x) * sx;
                p.y = b.y + (p.y - b.y) * sy;
            }
        }
        true
    }

    pub(crate) fn set_placement_side(&mut self, id: Uuid, bottom: bool, cx: &mut Context<Self>) {
        self.push_undo();
        if let Some(board) = self.board_mut() {
            if let Some(placement) = board.placements.iter_mut().find(|p| p.id == id) {
                placement.side = if bottom {
                    Some(CopperLayer::Bottom)
                } else {
                    None
                };
            }
        }
        cx.notify();
    }

    pub(crate) fn board_ref(&self) -> Option<&ecad_core::Board> {
        self.drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.board.as_ref())
    }

    pub(crate) fn board_mut(&mut self) -> Option<&mut ecad_core::Board> {
        self.dirty = true;
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing)
            .pages
            .get_mut(index)?
            .board
            .as_mut()
    }

    /// The board point under sheet point `sheet`, seen from above or below.
    pub(crate) fn board_point(&self, sheet: Pt) -> Option<Pt> {
        let board = self.board_ref()?;
        let p = Pt::new(
            (sheet.x - board.origin.x) / board.scale,
            (sheet.y - board.origin.y) / board.scale,
        );
        Some(if self.board_from_below {
            board.seen_from_below(p)
        } else {
            p
        })
    }

    pub(crate) fn board_contains(&self, sheet: Pt) -> bool {
        self.board_ref()
            .is_some_and(|board| self.board_is_endless() || rect_contains(board.frame(), sheet))
    }

    pub(crate) fn ensure_board_footprints(&mut self) {
        let names: Vec<String> = match self.board_ref() {
            Some(board) => board
                .placements
                .iter()
                .map(|placement| placement.footprint.clone())
                .collect(),
            None => return,
        };
        let root = crate::library_location::library_root();
        for name in names {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                self.footprint_cache.entry(name.clone())
            {
                let found = root
                    .as_ref()
                    .and_then(|root| ecad_core::footprints::find(root, &name));
                entry.insert(found);
            }
        }
    }

    pub(crate) fn board_placement_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        for placement in board.placements.iter().rev() {
            // One whose footprint can't be found stands in a small box.
            let area = match self.footprint_cache.get(&placement.footprint) {
                Some(Some(footprint)) => footprint.placed_bounds(placement),
                _ => placement.world_rect(Footprint::MISSING),
            };
            if rect_contains(area.inset(0.5), bp) {
                return Some(placement.id);
            }
        }
        None
    }

    /// Whether `bp` (board millimetres) is on the outline's edge, within a
    /// few pixels.
    pub(crate) fn board_edge_at(&self, bp: Pt) -> bool {
        let Some(board) = self.board_ref() else {
            return false;
        };
        let reach = 6.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        let n = board.outline.len();
        n >= 2
            && (0..n).any(|i| {
                let (a, b) = (board.outline[i], board.outline[(i + 1) % n]);
                Geometry::distance_to_segment(bp, a, b) <= reach
            })
    }

    pub(crate) fn board_corner_at(&self, bp: Pt) -> Option<usize> {
        let board = self.board_ref()?;
        let reach = 6.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        board
            .outline
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.distance(bp)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
    }

    pub(crate) fn rotate_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) {
                    placement.rotation = (placement.rotation + std::f64::consts::FRAC_PI_2)
                        .rem_euclid(std::f64::consts::TAU);
                }
            }
            // Footprint drafts turn together, about their middle.
            board.rotate_drafts(&ids);
        }
        cx.notify();
    }

    pub(crate) fn nudge_board_selection(&mut self, d: Pt, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) {
                    placement.offset += d;
                }
            }
            for draft in &mut board.drafts {
                if ids.contains(&draft.id) {
                    draft.move_by(d);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn flip_board_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            for placement in &mut board.placements {
                if ids.contains(&placement.id) {
                    placement.side = if placement.is_bottom() {
                        None
                    } else {
                        Some(CopperLayer::Bottom)
                    };
                }
            }
        }
        cx.notify();
    }

    /// The track or via under `bp`, top copper first.
    pub(crate) fn board_copper_at(&self, bp: Pt) -> Option<Uuid> {
        let board = self.board_ref()?;
        let reach = 4.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        for via in board.vias.iter().rev() {
            if via.at.distance(bp) <= via.diameter / 2.0 + reach {
                return Some(via.id);
            }
        }
        for layer in board.layers().into_iter().rev() {
            for track in board.tracks.iter().rev() {
                if track.layer != layer {
                    continue;
                }
                for (a, b) in track.segments() {
                    if Geometry::distance_to_segment(bp, a, b) <= track.width / 2.0 + reach {
                        return Some(track.id);
                    }
                }
            }
        }
        None
    }

    pub(crate) fn delete_board_selection(&mut self, cx: &mut Context<Self>) {
        // A picked piece of a track goes on its own.
        if self.delete_track_piece() {
            cx.notify();
            return;
        }
        if self.board_selection.is_empty() {
            return;
        }
        let ids = self.board_selection.clone();
        self.push_undo();
        let mut removed = false;
        if let Some(board) = self.board_mut() {
            let before = board.tracks.len() + board.vias.len() + board.drafts.len();
            board.tracks.retain(|t| !ids.contains(&t.id));
            board.vias.retain(|v| !ids.contains(&v.id));
            board.drafts.retain(|d| !ids.contains(&d.id));
            removed = board.tracks.len() + board.vias.len() + board.drafts.len() != before;
        }
        if removed {
            self.board_selection.clear();
        } else {
            self.undo.pop();
        }
        cx.notify();
    }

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
        let toggling = ev.modifiers.shift || ev.modifiers.secondary();
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        self.board_pad = None;
        self.net_pick = None;
        self.selection.clear();
        self.hover = None;
        self.drag = Drag::Idle;
        // The outline's corners can only be dragged once it is selected.
        let outline_was_selected = std::mem::take(&mut self.outline_selected);
        // Pressing the track selected on its own picks a piece or a corner
        // of it to drag.
        self.track_piece = None;
        if !toggling && self.press_selected_track(bp, pitch) {
            cx.notify();
            return;
        }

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
                self.show_inspector_tab(RightTab::Board);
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
        if let Some(id) = self.board_placement_at(bp) {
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
                self.show_inspector_tab(RightTab::Board);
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
                // Double-clicking a track or via shows its details.
                if ev.click_count >= 2 {
                    self.show_inspector_tab(RightTab::Board);
                }
            }
            self.board_drag = BoardDrag::Idle;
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
                .is_some_and(|board| point_in_polygon(bp, &board.outline));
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
        let pitch = if ev.modifiers.alt { 0.1 } else { 0.5 };
        match self.board_drag {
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
                        self.push_undo();
                    }
                    let ids = self.board_selection.clone();
                    if let Some(board) = self.board_mut() {
                        for placement in &mut board.placements {
                            if ids.contains(&placement.id) {
                                placement.offset += delta;
                            }
                        }
                        for draft in &mut board.drafts {
                            if ids.contains(&draft.id) {
                                draft.move_by(delta);
                            }
                        }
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
                            if rect_contains(band, Pt::new(b.x, b.y))
                                && rect_contains(band, Pt::new(b.max_x(), b.max_y()))
                            {
                                ids.insert(placement.id);
                            }
                        }
                    }
                }
                if let Some(board) = self.board_ref() {
                    for draft in &board.drafts {
                        let b = draft.bounds();
                        if rect_contains(band, Pt::new(b.x, b.y))
                            && rect_contains(band, Pt::new(b.max_x(), b.max_y()))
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
        self.end_track_drag();
        if !matches!(self.board_drag, BoardDrag::Idle) {
            self.board_drag = BoardDrag::Idle;
            cx.notify();
        }
    }

    pub(crate) fn toggle_routing(&mut self, cx: &mut Context<Self>) {
        self.routing = !self.routing;
        self.draft_tool = None;
        self.draft_points.clear();
        self.route_pending.clear();
        self.route_cursor = None;
        self.selection.clear();
        self.board_selection.clear();
        self.drag = Drag::Idle;
        self.board_drag = BoardDrag::Idle;
        self.wire_mode = false;
        if let Some(board) = self.board_ref() {
            if !board.layers().contains(&self.route_layer) {
                self.route_layer = CopperLayer::Top;
            }
        }
        cx.notify();
    }

    /// The nearest connectable point to a board point, on the route layer.
    pub(crate) fn route_snap(&self, bp: Pt, alt: bool) -> Pt {
        let Some(board) = self.board_ref() else {
            return bp.snapped(0.5);
        };
        if let Some(center) = self.pad_under(bp, self.route_layer) {
            return center;
        }
        let reach = 8.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        let mut best: Option<Pt> = None;
        let mut best_distance = reach;
        for track in &board.tracks {
            if track.layer != self.route_layer {
                continue;
            }
            for q in &track.points {
                let d = q.distance(bp);
                if d < best_distance {
                    best_distance = d;
                    best = Some(*q);
                }
            }
        }
        for via in &board.vias {
            let d = via.at.distance(bp);
            if d < best_distance {
                best_distance = d;
                best = Some(via.at);
            }
        }
        // Failing a corner or via, anywhere along a track: to route from it,
        // or back onto it.
        if best.is_none() {
            best = self.on_route_track(bp, reach);
        }
        best.unwrap_or_else(|| bp.snapped(if alt { 0.1 } else { 0.5 }))
    }

    /// The point on a track on the routing layer nearest `bp`, within
    /// `reach`.
    fn on_route_track(&self, bp: Pt, reach: f64) -> Option<Pt> {
        self.board_ref()?
            .tracks
            .iter()
            .filter(|track| track.layer == self.route_layer)
            .filter_map(|track| ecad_core::track_edit::nearest_on(&track.points, bp))
            .map(|(q, _)| q)
            .filter(|q| q.distance(bp) < reach)
            .min_by(|a, b| a.distance(bp).total_cmp(&b.distance(bp)))
    }

    /// A pad centre on `layer` whose copper contains `bp`, if any.
    pub(crate) fn pad_under(&self, bp: Pt, layer: CopperLayer) -> Option<Pt> {
        let board = self.board_ref()?;
        for placement in board.placements.iter().rev() {
            let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) else {
                continue;
            };
            for pad in &footprint.pads {
                let pad_layer = if pad.on_bottom(placement) {
                    CopperLayer::Bottom
                } else {
                    CopperLayer::Top
                };
                let matches = !pad.unplated && (pad.drill.is_some() || pad_layer == layer);
                if !matches {
                    continue;
                }
                let center = placement.world(pad.center);
                let r = pad.size.0.max(pad.size.1) / 2.0;
                if center.distance(bp) <= r + 0.01 {
                    return Some(center);
                }
            }
        }
        None
    }

    pub(crate) fn route_click(&mut self, sheet: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let Some(bp) = self.board_point(sheet) else {
            return;
        };
        let q = self.route_snap(bp, ev.modifiers.alt);
        if self.route_pending.is_empty() {
            self.route_pending = vec![q];
            self.route_cursor = Some(q);
            cx.notify();
            return;
        }
        let last = *self.route_pending.last().unwrap();
        if last.distance(q) > 1e-6 {
            self.route_pending.extend(route45(last, q));
        }
        self.route_cursor = Some(q);
        let start = self.route_pending.first().copied().unwrap_or(q);
        let away = q.distance(start) > 1e-6;
        let on_pad = self.pad_under(bp, self.route_layer).is_some() && away;
        // Back onto a track: done, the new route replacing what it bypasses.
        let on_track = away && self.on_route_track(q, 1e-3).is_some();
        if on_pad || on_track || ev.click_count >= 2 {
            self.finish_route(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn finish_route(&mut self, cx: &mut Context<Self>) {
        let points = std::mem::take(&mut self.route_pending);
        self.route_cursor = None;
        let mut clean: Vec<Pt> = Vec::new();
        for p in points {
            if clean.last().is_none_or(|l| l.distance(p) > 0.001) {
                clean.push(p);
            }
        }
        if clean.len() >= 2 {
            let width = self.board_ref().map(|b| b.track_width).unwrap_or(0.25);
            let layer = self.route_layer;
            self.push_undo();
            let track = ecad_core::Track::new(layer, width, clean);
            let id = track.id;
            if let Some(board) = self.board_mut() {
                // Routed from one point on a track to another: the new route
                // takes the place of the stretch between.
                let (from, to) = (track.points[0], track.points[track.points.len() - 1]);
                board.replace_stretch(layer, from, to);
                board.tracks.push(track);
            }
            self.tidy_board_tracks(&[id]);
        }
        cx.notify();
    }

    /// Tidy tracks `only` (and what they merge with;
    /// [`ecad_core::Board::tidy_tracks`]): around the footprints' pads, the
    /// selection following tracks that merge.
    pub(crate) fn tidy_board_tracks(&mut self, only: &[Uuid]) {
        let footprints: HashMap<String, Footprint> = self
            .footprint_cache
            .iter()
            .filter_map(|(name, f)| Some((name.clone(), f.clone()?)))
            .collect();
        let pads: Vec<Anchor> = ecad_core::BoardCopper::new(&self.drawing, &footprints)
            .pads
            .iter()
            .map(|pad| {
                // A rectangular pad reaches out to its corners.
                let reach = pad.corners.map_or(pad.radius, |corners| {
                    corners
                        .iter()
                        .map(|c| c.distance(pad.center))
                        .fold(pad.radius, f64::max)
                });
                Anchor::disc(pad.center, reach)
            })
            .collect();
        let Some(board) = self.board_mut() else {
            return;
        };
        let only: HashSet<Uuid> = only.iter().copied().collect();
        for (from, into) in board.tidy_tracks(&pads, Some(&only)) {
            if self.board_selection.remove(&from) {
                self.board_selection.insert(into);
            }
        }
    }

    pub(crate) fn add_via(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.route_pending.last().copied() else {
            self.route_layer = self.via_layer();
            cx.notify();
            return;
        };
        self.finish_route(cx);
        self.push_undo();
        if let Some(board) = self.board_mut() {
            if !board.vias.iter().any(|v| v.at.distance(last) < 0.01) {
                board.vias.push(ecad_core::Via {
                    id: Uuid::new_v4(),
                    at: last,
                    diameter: 0.6,
                    drill: 0.3,
                });
            }
        }
        self.route_layer = self.via_layer();
        self.route_pending = vec![last];
        self.route_cursor = Some(last);
        cx.notify();
    }

    pub(crate) fn cycle_route_layer(&mut self, cx: &mut Context<Self>) {
        self.step_route_layer(true, cx);
    }

    /// Route on the next layer down (`forward`) or up, wrapping round.
    pub(crate) fn step_route_layer(&mut self, forward: bool, cx: &mut Context<Self>) {
        let layers = self
            .board_ref()
            .map(|b| b.layers())
            .unwrap_or_else(|| vec![CopperLayer::Top, CopperLayer::Bottom]);
        let n = layers.len();
        let i = layers
            .iter()
            .position(|l| *l == self.route_layer)
            .unwrap_or(0);
        let next = if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        };
        self.set_active_layer(ecad_core::BoardLayer::Copper(layers[next]));
        cx.notify();
    }

    /// The layer a via from the routing layer leads to.
    fn via_layer(&self) -> CopperLayer {
        self.board_ref()
            .map_or(CopperLayer::Top, |board| board.via_layer(self.route_layer))
    }
}
