//! Waypoints and nudges (P5): drag a track the new router laid and the
//! route is laid again to pass where it's dragged ([`ecad_core::suggest::nudge`]):
//! drag it over a part to take it round the other side. While dragging, the
//! new way shows as a ghost (worked out on a background thread, catching up
//! with the pointer) over the old tracks, faded; letting go lays it, as one
//! undo. A click just selects the track, and a selected track's corner
//! handles still move corners by hand (which pins the route).

use std::sync::Weak;

use super::*;
use ecad_core::laid::Reflowed;
use ecad_core::suggest::nudge_using;

/// The ghost of the route being dragged, and where it was worked out for.
#[derive(Default)]
pub(crate) struct NudgeState {
    ghost: Arc<Vec<Reflowed>>,
    /// The drawing and the point the ghost was worked out for.
    made_for: Option<(Weak<Drawing>, Pt)>,
    running: bool,
}

/// How far, in screen pixels, the pointer must move before a press on a
/// route becomes a drag.
const DRAG_PIXELS: f64 = 4.0;

impl SheetView {
    /// The route (by id) whose track is `track`, if it can still re-route.
    fn route_of_track(&self, track: Uuid) -> Option<Uuid> {
        let board = self.board_ref()?;
        board
            .routes
            .iter()
            .find(|r| r.tracks.contains(&track) && r.intact(board))
            .map(|r| r.id)
    }

    /// A press at `bp` on a laid route's track (not on a corner handle of
    /// the track selected alone): select the track and get ready to drag
    /// the route. Whether it was one.
    pub(crate) fn press_route(&mut self, bp: Pt) -> bool {
        // A pad under the pointer goes on picking its footprint.
        if self.board_pad_at(bp).is_some() {
            return false;
        }
        let reach = self.board_reach(5.0);
        if let Some(track) = self.lone_track() {
            if track.points.iter().any(|p| p.distance(bp) <= reach) {
                return false;
            }
        }
        let Some(track) = self.board_copper_at(bp) else {
            return false;
        };
        let Some(route) = self.route_of_track(track) else {
            return false;
        };
        self.pcb.selection.clear();
        self.pcb.selection.insert(track);
        self.show_properties();
        self.routing.nudge = NudgeState::default();
        self.pcb.drag = BoardDrag::Nudge {
            route,
            grab: bp,
            at: bp,
        };
        true
    }

    /// Carry a route drag on to `bp`. Whether one is going.
    pub(crate) fn drag_route(&mut self, bp: Pt) -> bool {
        let BoardDrag::Nudge { route, grab, .. } = self.pcb.drag else {
            return false;
        };
        self.pcb.drag = BoardDrag::Nudge {
            route,
            grab,
            at: bp,
        };
        true
    }

    /// Whether a route drag from `grab` to `at` has gone far enough to
    /// count.
    pub(crate) fn dragged_far(&self, grab: Pt, at: Pt) -> bool {
        grab.distance(at) >= self.board_reach(DRAG_PIXELS)
    }

    /// The route being dragged, laid again where it'd go, as last worked
    /// out; a new working-out starts when the pointer has moved on and
    /// none is running. `None` when no route is being dragged.
    pub(crate) fn nudge_ghost(&mut self, cx: &mut Context<Self>) -> Option<Arc<Vec<Reflowed>>> {
        let BoardDrag::Nudge { route, grab, at } = self.pcb.drag else {
            return None;
        };
        if !self.dragged_far(grab, at) {
            return Some(Arc::default());
        }
        let current = self.routing.nudge.made_for.as_ref().is_some_and(|(d, p)| {
            d.upgrade().is_some_and(|d| Arc::ptr_eq(&d, &self.drawing)) && *p == at
        });
        if !current && !self.routing.nudge.running {
            self.start_nudge(route, grab, at, cx);
        }
        Some(self.routing.nudge.ghost.clone())
    }

    /// Work out the route dragged to `at`, away from the screen.
    fn start_nudge(&mut self, route: Uuid, grab: Pt, at: Pt, cx: &mut Context<Self>) {
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let made_for = (Arc::downgrade(&self.drawing), at);
        self.routing.nudge.running = true;
        let engine = self.steering_engine("Nudge").0;
        let task = cx
            .background_executor()
            .spawn(async move { nudge_using(&drawing, &loaded, route, grab, at, Some(engine)) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // A drag that ended meanwhile has laid it for real.
                    if matches!(view.pcb.drag, BoardDrag::Nudge { .. }) {
                        view.routing.nudge = NudgeState {
                            // No way there: the old route stays as it is.
                            ghost: Arc::new(found.into_iter().collect()),
                            made_for: Some(made_for),
                            running: false,
                        };
                    } else {
                        view.routing.nudge = NudgeState::default();
                    }
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Letting go of a route drag: lay the route the new way, as one undo,
    /// or say why it can't go there. The ghost is used if it was worked
    /// out for where it was let go; else it's worked out away from the
    /// screen. Whether one was going.
    pub(crate) fn release_route(&mut self, cx: &mut Context<Self>) -> bool {
        let BoardDrag::Nudge { route, grab, at } = self.pcb.drag else {
            return false;
        };
        self.pcb.drag = BoardDrag::Idle;
        let nudge_state = std::mem::take(&mut self.routing.nudge);
        if !self.dragged_far(grab, at) {
            return true;
        }
        let ready = nudge_state.made_for.as_ref().is_some_and(|(d, p)| {
            d.upgrade().is_some_and(|d| Arc::ptr_eq(&d, &self.drawing)) && *p == at
        });
        // An empty ghost found no way: worked out again, to say why.
        if let Some(relaid) = nudge_state.ghost.first().filter(|_| ready) {
            self.lay_nudge(relaid);
            return true;
        }
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let engine = self.steering_engine("Nudge").0;
        self.run_routing(
            "Re-routing",
            1,
            move |_| nudge_using(&drawing, &loaded, route, grab, at, Some(engine)),
            |view, found, current, cx| {
                if current {
                    match found {
                        Ok(relaid) => view.lay_nudge(&relaid),
                        Err(why) => {
                            let note = view.steering_engine("Nudge").1;
                            view.routing.lay_note = Some(super::guide::with_note(why.reason, note));
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        true
    }

    /// Put `relaid` in place of the route it lays again, as one undo.
    fn lay_nudge(&mut self, relaid: &Reflowed) {
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.apply_reflows(std::slice::from_ref(relaid));
        }
        self.file.dirty = true;
        self.pcb.selection.clear();
        // Nudging steers the route, so it says when it can't use the
        // engine chosen.
        self.routing.lay_note = self.steering_engine("Nudge").1;
    }
}
