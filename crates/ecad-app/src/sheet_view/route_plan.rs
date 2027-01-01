//! Net-aware routing in the app: a route remembers what it started on
//! ([`ecad_core::route`]) and the board's copper then, so each step to the
//! cursor is bent round other nets' copper or refused with the reason, and
//! a guide points to the nearest pad of its net not yet joined. With Push
//! copper aside on, a blocked step pushes laid copper aside instead (see
//! `shove_route`).

use super::*;
use ecad_core::band::Style;
use ecad_core::route::{Router, Start, Step};
use ecad_core::shove::{Pushable, Shoved};

/// A shove a click made: the corners pending when it was made, the copper
/// it moves, and the session's router with that copper moved.
pub(crate) struct Pushed {
    pub(super) pending: usize,
    pub(super) shoved: Shoved,
    pub(super) router: Arc<Router>,
}

/// A route in progress: the board's copper and rules when it started, what
/// it started on, and its width.
pub(crate) struct RouteSession {
    pub(super) router: Arc<Router>,
    pub(super) start: Start,
    pub(super) width: f64,
    /// The style its net's tracks are drawn in.
    pub(super) style: Style,
    /// The id the new track will have: shoves anchor round it.
    pub(super) track: Uuid,
    /// What may be pushed aside: laid copper on the board as it started.
    pub(super) may: Pushable,
    /// The shoves clicks made, latest last; each covers the whole track up
    /// to its click.
    pub(super) pushed: Vec<Pushed>,
    /// The preview's last shove (see `shove_route`).
    pub(super) shove: super::shove_route::ShoveCell,
    /// The new router's map and ghost, when shown (see `topo_preview`).
    pub(super) topo: super::topo_preview::TopoCell,
}

impl SheetView {
    /// Start a route at `at` (board millimetres): it takes up the net of the
    /// copper there, and that net's width and style.
    pub(crate) fn begin_route(&mut self, at: Pt) {
        self.ensure_board_footprints();
        let derived = self.derived();
        let width = self.route_width(at);
        let board = self.board_ref();
        let session = Router::new(&self.drawing, &derived.footprints).map(|router| {
            let start = router.start_at(at, self.routing.layer());
            let style = start
                .net
                .and_then(|net| derived.netlist.nets.get(net))
                .map(|net| {
                    ecad_core::rules::net_style(
                        &self.drawing,
                        &net.name,
                        ecad_core::rules::guessed_base(&self.drawing, net),
                    )
                })
                .unwrap_or_default();
            let may = board
                .map(|board| Pushable::on(board, router.copper()))
                .unwrap_or_default();
            RouteSession {
                router: Arc::new(router),
                start,
                width,
                style,
                track: Uuid::new_v4(),
                may,
                pushed: Vec::new(),
                shove: Default::default(),
                topo: Default::default(),
            }
        });
        self.routing.begin_session(session);
    }

    /// The last shove a click made, while corners are pending.
    pub(crate) fn route_pushed(&self) -> Option<&Pushed> {
        if self.hand.tool().route_points().is_empty() {
            return None;
        }
        self.routing.session()?.pushed.last()
    }

    /// Forget shoves made for corners taken back (Backspace).
    pub(crate) fn drop_stale_pushes(&mut self) {
        let pending = self.hand.tool().route_points().len();
        if let Some(session) = self.routing.session_mut() {
            session.pushed.retain(|p| p.pending <= pending);
        }
    }

    /// The router a step goes round: the session's, with the copper the
    /// last shove moves where it goes.
    pub(crate) fn route_router(&self) -> Option<&Arc<Router>> {
        match self.route_pushed() {
            Some(pushed) => Some(&pushed.router),
            None => self.routing.session().map(|s| &s.router),
        }
    }

    /// The step from the route's last corner to `to`, if a route is going.
    pub(crate) fn route_step_to(&self, to: Pt) -> Option<Step> {
        let from = *self.hand.tool().route_points().last()?;
        let session = self.routing.session()?;
        Some(self.route_router()?.step(
            session.start,
            self.routing.layer(),
            session.width / 2.0,
            from,
            to,
        ))
    }

    /// The width of the route going, if one is.
    pub(crate) fn route_session_width(&self) -> Option<f64> {
        self.routing.session().map(|s| s.width)
    }

    /// From `cursor` to the nearest pad of the route's net not yet joined.
    pub(crate) fn route_guide(&self, cursor: Pt) -> Option<(Pt, Pt)> {
        if self.hand.tool().route_points().is_empty() {
            return None;
        }
        let session = self.routing.session()?;
        let to = session.router.guide(session.start, cursor)?;
        (to.distance(cursor) > 1e-6).then_some((cursor, to))
    }

    /// The track so far with the step to the cursor; when that step is
    /// refused, where the copper in the way is and why; and when it pushes
    /// copper aside, what it pushes.
    pub(crate) fn route_preview_points(&self) -> (Vec<Pt>, Option<(Pt, String)>, Option<String>) {
        let mut points = self.hand.tool().route_points().to_vec();
        let Some(cursor) = self.hand.tool().route_cursor() else {
            return (points, None, None);
        };
        match points.last().copied() {
            None => {
                points.push(cursor);
                (points, None, None)
            }
            Some(last) if last.distance(cursor) <= 1e-6 => (points, None, None),
            Some(last) => match self.route_step_to(cursor) {
                Some(Step::Clear(way)) => {
                    points.extend(way);
                    (points, None, None)
                }
                Some(Step::Blocked(blocked)) => match self.shove_preview(cursor) {
                    Some(Ok((way, note))) => {
                        points.extend(way);
                        (points, None, Some(note))
                    }
                    Some(Err(why)) => {
                        points.extend(blocked.points);
                        let at = why.at.unwrap_or(blocked.at);
                        (points, Some((at, why.reason)), None)
                    }
                    None => {
                        points.extend(blocked.points);
                        (points, Some((blocked.at, blocked.reason)), None)
                    }
                },
                None => {
                    points.extend(route45(last, cursor));
                    (points, None, None)
                }
            },
        }
    }
}
