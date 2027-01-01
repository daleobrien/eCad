//! The edits: what an agent changes in a drawing, each as one undo step or
//! not at all, through the same core calls as the app's keys and cards.
//! `board` has those that change the board, `edge` its outline and holes, `schematic` those that change
//! parts and nets, and `names` finds what a call names.
//!
//! Here is what they share: the checks before (no job running, the
//! revision the client saw), the change, and the reply saying what it did
//! to the board's routing.

mod board;
mod edge;
mod names;
mod schematic;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_core::derived::Derived;
use ecad_core::laid::{LaidRoute, LeftWhy, Reflow};
use ecad_core::Drawing;
use uuid::Uuid;

use crate::copper::copper_nets;
use crate::error::{ApiError, ApiResult};
use crate::reply::{BoardEffect, Edited, LeftReason, LeftRoute, Relaid};
use crate::session::Session;
use crate::Api;

/// The most a length or place may be, millimetres: past any board.
const FARTHEST: f64 = 10_000.0;

/// What an edit's change made of the drawing, for the reply.
struct Done<T> {
    notes: Vec<String>,
    /// The routes the parts moved carry.
    reflow: Reflow,
    /// The edit's own part of the reply.
    out: T,
}

impl<T> Done<T> {
    fn new(out: T) -> Done<T> {
        Done {
            notes: Vec::new(),
            reflow: Reflow::default(),
            out,
        }
    }
}

/// The session an edit is of, and the revision it was read at.
struct On<'a> {
    session: &'a str,
    base_revision: Option<u64>,
}

impl Api {
    /// The session of `on`, if it can be changed now.
    fn editable(&mut self, on: &On) -> ApiResult<&mut Session> {
        let session = self.session(on.session)?;
        session.check_idle()?;
        session.check_revision(on.base_revision)?;
        Ok(session)
    }

    /// Change the schematic of `on`: `edit` gives `None` when there was
    /// nothing to change. The reply, and the edit's own part of it.
    fn edit<T>(
        &mut self,
        on: On,
        edit: impl FnOnce(&mut Drawing) -> ApiResult<Option<Done<T>>>,
    ) -> ApiResult<(Edited, Option<T>)> {
        let library = self.library.clone();
        let session = self.editable(&on)?;
        let done = session.change(library.as_deref(), edit)?;
        Ok(self.told(&on, done, None))
    }

    /// [`Api::edit`] of the board: `edit` is given what's worked out from
    /// it as it is, and the reply says what became of its routing.
    fn edit_board<T>(
        &mut self,
        on: On,
        edit: impl FnOnce(&Derived, &mut Drawing) -> ApiResult<Option<Done<T>>>,
    ) -> ApiResult<(Edited, Option<T>)> {
        let library = self.library.clone();
        let session = self.editable(&on)?;
        if session.drawing.board_page_index().is_none() {
            return Err(ApiError::not_found("the drawing has no board"));
        }
        let before = session.derived();
        let done = session.change(library.as_deref(), |drawing| edit(&before, drawing))?;
        let effect = done
            .as_ref()
            .map(|done| effect(&before, &session.derived(), &done.reflow));
        Ok(self.told(&on, done, effect))
    }

    fn told<T>(
        &self,
        on: &On,
        done: Option<Done<T>>,
        board: Option<BoardEffect>,
    ) -> (Edited, Option<T>) {
        let changed = done.is_some();
        let (notes, out) = match done {
            Some(done) => (done.notes, Some(done.out)),
            None => (Vec::new(), None),
        };
        let edited = Edited {
            session: self.info_by_id(on.session),
            changed,
            notes,
            board,
        };
        (edited, out)
    }
}

/// What an edit did to the board's routing: `before` and `after` are what's
/// worked out from it, and `reflow` the routes it carried.
fn effect(before: &Arc<Derived>, after: &Arc<Derived>, reflow: &Reflow) -> BoardEffect {
    let nets = copper_nets(before);
    let net = |route: &LaidRoute| net_of(before, &nets, route);
    let relaid = reflow.laid.iter().map(|r| Relaid {
        route: r.old.id.to_string(),
        net: net(&r.old),
        same_way: r.kept,
        tracks: r.laying.tracks.iter().map(|t| t.id.to_string()).collect(),
    });
    let left = reflow.left.iter().map(|(route, why)| LeftRoute {
        route: route.id.to_string(),
        net: net(route),
        reason: match why {
            LeftWhy::ChangedByHand => LeftReason::ChangedByHand,
            LeftWhy::NoWay => LeftReason::NoWay,
        },
    });
    let (open_before, open) = (open_by_net(before), open_by_net(after));
    let more = |(net, count): (&String, &usize)| {
        let was = open_before.get(net).copied().unwrap_or(0);
        (*count > was).then(|| net.clone())
    };
    BoardEffect {
        relaid: relaid.collect(),
        left: left.collect(),
        unrouted_before: before.connections.list.len(),
        unrouted: after.connections.list.len(),
        opened: open.iter().filter_map(more).collect(),
    }
}

/// How many connections each net has still to route.
fn open_by_net(derived: &Derived) -> BTreeMap<String, usize> {
    let mut open = BTreeMap::new();
    for connection in &derived.connections.list {
        if let Some(net) = derived.netlist.nets.get(connection.net) {
            *open.entry(net.name.clone()).or_default() += 1;
        }
    }
    open
}

/// The net of `route`, from any of its copper; `nets` is each piece's.
fn net_of(derived: &Derived, nets: &HashMap<Uuid, usize>, route: &LaidRoute) -> Option<String> {
    let mut copper = route.tracks.iter().chain(&route.vias);
    let net = copper.find_map(|id| nets.get(id))?;
    Some(derived.netlist.nets.get(*net)?.name.clone())
}

/// `value` if it's a number that can be a length or place on a board.
fn length(what: &str, value: f64) -> ApiResult<f64> {
    if value.is_finite() && value.abs() <= FARTHEST {
        return Ok(value);
    }
    Err(ApiError::bad_argument(format!(
        "{what} must be a number of millimetres within ±{FARTHEST}"
    )))
}
