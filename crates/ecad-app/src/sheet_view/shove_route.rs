//! The Route tool's shoves (R16a): with Push copper aside on, a step
//! blocked by other nets' laid tracks or vias pushes them aside
//! ([`ecad_core::shove`]). The preview shows the step clear, the moved
//! copper as ghosts and a note by the cursor; a click lays the step and
//! keeps the shove with the route, after Design Check finds it breaks no
//! rule. Nothing moves on the board until the track is finished, and then
//! the track and everything it pushed are one undo.

use std::cell::RefCell;

use super::route_plan::Pushed;
use super::*;
use ecad_core::checks::check_shove;
use ecad_core::laid::Reflowed;
use ecad_core::shove::{shove_step, Shoved};
use ecad_core::suggest::Why;

/// What a shove was worked out for: the corners pending, the last of
/// them, the cursor and the layer.
type ShoveKey = (usize, Pt, Pt, CopperLayer);

/// The preview's last shove, and a click's refusal there when Design Check
/// refused it.
pub(crate) struct ShoveCache {
    key: ShoveKey,
    found: Result<(Vec<Pt>, Shoved), Why>,
    refused: Option<Why>,
}

/// The cache a route session keeps.
pub(crate) type ShoveCell = RefCell<Option<ShoveCache>>;

impl SheetView {
    /// What a shove of the step to `to` would be worked out for.
    fn shove_key(&self, to: Pt) -> Option<ShoveKey> {
        let last = *self.tool.route_points().last()?;
        Some((self.tool.route_points().len(), last, to, self.routing.layer))
    }

    /// The step to `to` pushing copper aside (the corners after the last
    /// pending, and the shove of the whole track), as last worked out
    /// there or worked out now; none when Push copper aside is off or no
    /// route is going.
    fn shove_found(&self, to: Pt) -> Option<Result<(Vec<Pt>, Shoved), Why>> {
        if !self.routing.push_aside {
            return None;
        }
        let session = self.routing.session.as_ref()?;
        let board = self.board_ref()?;
        let key = self.shove_key(to)?;
        let mut cell = session.shove.borrow_mut();
        if let Some(cache) = cell.as_ref().filter(|c| c.key == key) {
            return Some(cache.found.clone());
        }
        // From the board as the route started: the whole track so far and
        // the step, so later steps can't push copper back into earlier
        // pieces.
        let found = shove_step(
            board,
            &session.router,
            session.start,
            (self.routing.layer, session.width, session.track),
            (self.tool.route_points(), to),
            &session.may,
        );
        *cell = Some(ShoveCache {
            key,
            found: found.clone(),
            refused: None,
        });
        Some(found)
    }

    /// The preview of a blocked step to `to`: the way and a note of what
    /// it pushes, or why it can't (Design Check's reason, when a click
    /// there was refused by it).
    pub(crate) fn shove_preview(&self, to: Pt) -> Option<Result<(Vec<Pt>, String), Why>> {
        let found = self.shove_found(to)?;
        let key = self.shove_key(to);
        let refused = self
            .routing
            .session
            .as_ref()?
            .shove
            .borrow()
            .as_ref()
            .filter(|c| Some(c.key) == key)
            .and_then(|c| c.refused.clone());
        if let Some(why) = refused {
            return Some(Err(why));
        }
        Some(found.map(|(way, shoved)| (way, shoved.note())))
    }

    /// A click at `q` whose step is blocked: push copper aside if it can
    /// and Design Check finds no new error, laying the step and keeping
    /// the shove with the route. Whether it did.
    pub(crate) fn try_shove(&mut self, q: Pt) -> bool {
        let Some(Ok((way, shoved))) = self.shove_found(q) else {
            return false;
        };
        let Some(session) = self.routing.session.as_ref() else {
            return false;
        };
        let mut points = self.tool.route_points().to_vec();
        points.extend(way.iter().copied());
        points.dedup_by(|p, q| p.distance(*q) < 1e-9);
        let track = ecad_core::Track {
            id: session.track,
            ..ecad_core::Track::new(self.routing.layer, session.width, points)
        };
        let derived = self.derived();
        if let Err(why) = check_shove(
            &self.drawing,
            &derived.footprints,
            &shoved,
            (std::slice::from_ref(&track), &[]),
        ) {
            if let Some(cache) = session.shove.borrow_mut().as_mut() {
                cache.refused = Some(why);
            }
            return false;
        }
        let router = Arc::new(session.router.shoved(&shoved));
        if let Some(line) = self.tool.route_mut() {
            line.points.extend(way);
        }
        let pending = self.tool.route_points().len();
        if let Some(session) = self.routing.session.as_mut() {
            session.pushed.push(Pushed {
                pending,
                shoved,
                router,
            });
        }
        true
    }

    /// While routing, the copper a shove moves, as routes laid again: the
    /// step to the cursor's when it pushes, else the last click's.
    pub(crate) fn shove_ghosts(&self) -> Option<Vec<Reflowed>> {
        if !self.tool.is_route() || self.tool.route_points().is_empty() {
            return None;
        }
        let board = self.board_ref()?;
        let session = self.routing.session.as_ref()?;
        let key = self
            .tool
            .route_cursor()
            .and_then(|cursor| self.shove_key(cursor));
        let cell = session.shove.borrow();
        let at_cursor = cell
            .as_ref()
            .filter(|c| Some(c.key) == key && c.refused.is_none())
            .and_then(|c| c.found.as_ref().ok())
            .map(|(_, shoved)| shoved)
            .filter(|shoved| !shoved.is_empty());
        let shoved = match at_cursor {
            Some(shoved) => shoved,
            None => &self.route_pushed()?.shoved,
        };
        Some(shoved.ghosts(board))
    }

    /// Push copper aside or not, from now on, and remember it.
    pub(crate) fn toggle_push_aside(&mut self, cx: &mut Context<Self>) {
        self.routing.push_aside = !self.routing.push_aside;
        crate::push_aside::remember(self.routing.push_aside);
        if let Some(session) = self.routing.session.as_ref() {
            *session.shove.borrow_mut() = None;
        }
        cx.notify();
    }
}
