//! Net-aware routing in the app: a route remembers what it started on
//! ([`ecad_core::route`]) and the board's copper then, so each step to the
//! cursor is bent round other nets' copper or refused with the reason, and
//! a guide points to the nearest pad of its net not yet joined.

use super::*;
use ecad_core::route::{Router, Start, Step};

/// A route in progress: the board's copper and rules when it started, what
/// it started on, and its width.
pub(crate) struct RouteSession {
    pub(super) router: Arc<Router>,
    pub(super) start: Start,
    pub(super) width: f64,
    /// The new router's map and ghost, when shown (see `topo_preview`).
    pub(super) topo: super::topo_preview::TopoCell,
}

impl SheetView {
    /// Start a route at `at` (board millimetres): it takes up the net of the
    /// copper there, and that net's width.
    pub(crate) fn begin_route(&mut self, at: Pt) {
        self.ensure_board_footprints();
        let derived = self.derived();
        let width = self.route_width(at);
        self.route_session = Router::new(&self.drawing, &derived.footprints).map(|router| {
            let start = router.start_at(at, self.route_layer);
            RouteSession {
                router: Arc::new(router),
                start,
                width,
                topo: Default::default(),
            }
        });
    }

    /// The step from the route's last corner to `to`, if a route is going.
    pub(crate) fn route_step_to(&self, to: Pt) -> Option<Step> {
        let from = *self.route_pending.last()?;
        let session = self.route_session.as_ref()?;
        Some(session.router.step(
            session.start,
            self.route_layer,
            session.width / 2.0,
            from,
            to,
        ))
    }

    /// The width of the route going, if one is.
    pub(crate) fn route_session_width(&self) -> Option<f64> {
        self.route_session.as_ref().map(|s| s.width)
    }

    /// From `cursor` to the nearest pad of the route's net not yet joined.
    pub(crate) fn route_guide(&self, cursor: Pt) -> Option<(Pt, Pt)> {
        if self.route_pending.is_empty() {
            return None;
        }
        let session = self.route_session.as_ref()?;
        let to = session.router.guide(session.start, cursor)?;
        (to.distance(cursor) > 1e-6).then_some((cursor, to))
    }

    /// The track so far with the step to the cursor, and, when that step
    /// is refused, where the copper in the way is and why.
    pub(crate) fn route_preview_points(&self) -> (Vec<Pt>, Option<(Pt, String)>) {
        let mut points = self.route_pending.clone();
        let Some(cursor) = self.route_cursor else {
            return (points, None);
        };
        match points.last().copied() {
            None => {
                points.push(cursor);
                (points, None)
            }
            Some(last) if last.distance(cursor) <= 1e-6 => (points, None),
            Some(last) => match self.route_step_to(cursor) {
                Some(Step::Clear(way)) => {
                    points.extend(way);
                    (points, None)
                }
                Some(Step::Blocked(blocked)) => {
                    points.extend(blocked.points);
                    (points, Some((blocked.at, blocked.reason)))
                }
                None => {
                    points.extend(route45(last, cursor));
                    (points, None)
                }
            },
        }
    }
}
