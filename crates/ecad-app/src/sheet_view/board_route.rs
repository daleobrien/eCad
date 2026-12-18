//! Routing tracks on the PCB: the routing tool, snapping to pads, tracks
//! and vias, finishing a route, vias, and the layer being routed on.

use super::*;
use ecad_core::laid::lay_drawn;
use ecad_core::path_tidy::Anchor;
use ecad_core::route::Step;

impl SheetView {
    pub(crate) fn toggle_routing(&mut self, cx: &mut Context<Self>) {
        self.routing = !self.routing;
        self.placing_via = false;
        self.via_cursor = None;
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
            // The copper here gives the route its net and width.
            self.begin_route(q);
            self.route_pending = vec![q];
            self.route_cursor = Some(q);
            cx.notify();
            return;
        }
        let last = *self.route_pending.last().unwrap();
        if last.distance(q) > 1e-6 {
            match self.route_step_to(q) {
                // Copper pushed aside, the step laid.
                Some(Step::Blocked(_)) if self.try_shove(q) => {}
                // Refused: the reason shows by the cursor.
                Some(Step::Blocked(_)) => {
                    self.route_cursor = Some(q);
                    cx.notify();
                    return;
                }
                Some(Step::Clear(way)) => self.route_pending.extend(way),
                None => self.route_pending.extend(route45(last, q)),
            }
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

    /// Finish the route going: its corners as a track, recorded as a laid
    /// route (so it follows its parts and can be pushed aside later), with
    /// the copper its last shove pushed aside, as one undo.
    pub(crate) fn finish_route(&mut self, cx: &mut Context<Self>) {
        let pending = !self.route_pending.is_empty();
        let pushed = match self.route_session.as_mut() {
            Some(session) => {
                *session.shove.borrow_mut() = None;
                let last = session.pushed.pop();
                session.pushed.clear();
                last.filter(|_| pending)
            }
            None => None,
        };
        let points = std::mem::take(&mut self.route_pending);
        self.route_cursor = None;
        let mut clean: Vec<Pt> = Vec::new();
        for p in points {
            if clean.last().is_none_or(|l| l.distance(p) > 0.001) {
                clean.push(p);
            }
        }
        if clean.len() >= 2 {
            let width = self
                .route_session_width()
                .unwrap_or_else(|| self.route_width(clean[0]));
            let layer = self.route_layer;
            let (from, to) = (clean[0], clean[clean.len() - 1]);
            // Its wraps found round the copper as it will be.
            let laying = self.route_session.as_ref().map(|session| {
                let router = pushed.as_ref().map_or(&session.router, |p| &p.router);
                lay_drawn(
                    router,
                    session.start,
                    (layer, session.style, width),
                    session.track,
                    clean.clone(),
                )
            });
            self.push_undo();
            if let Some(board) = self.board_mut() {
                // Routed from one point on a track to another: the new route
                // takes the place of the stretch between.
                board.replace_stretch(layer, from, to);
                if let Some(pushed) = &pushed {
                    board.apply_shove(&pushed.shoved);
                }
            }
            let id = match laying {
                Some(laying) => {
                    let id = laying.route.tracks.first().copied();
                    self.put_laying(&laying);
                    id
                }
                None => {
                    let track = ecad_core::Track::new(layer, width, clean);
                    let id = track.id;
                    if let Some(board) = self.board_mut() {
                        board.tracks.push(track);
                    }
                    Some(id)
                }
            };
            // A laid route: tidying leaves it be, so it isn't merged.
            self.tidy_board_tracks(&id.into_iter().collect::<Vec<_>>());
        }
        cx.notify();
    }

    /// The width for a track routed from `start` (board millimetres): the
    /// net's, worked out from its class, current and the fab (see
    /// [`ecad_core::rules`]), when it starts on a net's pad or track; the
    /// board's own otherwise.
    pub(crate) fn route_width(&self, start: Pt) -> f64 {
        let Some(board) = self.board_ref() else {
            return 0.25;
        };
        let derived = self.derived();
        let Some(copper) = derived.copper.as_ref() else {
            return board.track_width.max(board.limits().track);
        };
        let nets = copper.net_of_group();
        let pad = copper.pads.iter().position(|pad| pad.contains(start));
        let track = || {
            copper.tracks.iter().position(|track| {
                track
                    .segments()
                    .into_iter()
                    .any(|(a, b)| Geometry::distance_to_segment(start, a, b) < 1e-3)
            })
        };
        let item = pad.or_else(|| track().map(|t| copper.track_base() + t));
        let net = item.and_then(|i| nets.get(&copper.group[i]).copied());
        ecad_core::rules::NetLimits::new(&self.drawing, &derived.netlist, board)
            .width(net)
            .unwrap_or(board.track_width.max(board.limits().track))
    }

    /// Tidy tracks `only` (and what they merge with;
    /// [`ecad_core::Board::tidy_tracks`]): around the footprints' pads, the
    /// selection following tracks that merge.
    pub(crate) fn tidy_board_tracks(&mut self, only: &[Uuid]) {
        let derived = self.derived();
        let pads: Vec<Anchor> = derived
            .copper
            .iter()
            .flat_map(|copper| copper.pads.iter())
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
                    span: None,
                    net: None,
                });
            }
        }
        self.route_layer = self.via_layer();
        self.route_pending = vec![last];
        self.route_cursor = Some(last);
        // Going on from the via: a route of its own, round the copper as
        // it is now (the track just finished, and what it pushed).
        self.begin_route(last);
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
