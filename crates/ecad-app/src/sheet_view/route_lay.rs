//! Laying routes with the new router (P4): **Tab** while routing lays its
//! way from the last corner to the pad the guide points at, and the
//! Connections card's Route buttons lay a connection, a bundle or all of
//! them. Each route goes on the board as plain tracks and vias, drawn in
//! its net class's style, with a record of the obstacles it wraps so it
//! can re-flow when its parts move (see [`ecad_core::laid`]).

use super::*;
use ecad_core::connections::End;
use ecad_core::laid::Laying;
use ecad_core::suggest::{plan_route, put, Request};
use ecad_core::BoardCopper;

/// The copper layers (a bitmask) of the pad centred at `at`, or `layer`.
fn layers_at(copper: &BoardCopper, at: Pt, layer: CopperLayer) -> u32 {
    copper
        .pads
        .iter()
        .find(|pad| pad.center.distance(at) < 1e-6)
        .map_or(1 << layer.depth(), |pad| pad.layers)
}

impl SheetView {
    /// The new router's route for `request`, ready to lay; or why there's
    /// none.
    fn plan_laying(&self, request: Request) -> Result<Laying, String> {
        let derived = self.derived();
        plan_route(
            &self.drawing,
            &derived.footprints,
            &derived.netlist,
            request,
        )
        .map_err(|why| why.reason)
    }

    /// Put `laying` on the board (with no undo of its own).
    pub(super) fn put_laying(&mut self, laying: &Laying) {
        self.dirty = true;
        put(Arc::make_mut(&mut self.drawing), laying);
    }

    /// **Tab** while routing: lay the new router's way from the last corner
    /// to the pad the guide points at. If it finds none, its ghost comes on
    /// to show why.
    pub(crate) fn accept_topo(&mut self, cx: &mut Context<Self>) {
        let (Some(&from), Some(cursor)) = (self.route_pending.last(), self.route_cursor) else {
            return;
        };
        let Some(session) = self.route_session.as_ref() else {
            return;
        };
        let Some(to) = session.router.guide(session.start, cursor) else {
            return;
        };
        let width = Some(session.width);
        let derived = self.derived();
        let Some(copper) = derived.copper.as_ref() else {
            return;
        };
        let request = Request {
            from,
            from_layers: Some(1 << self.route_layer.depth()),
            to,
            to_layers: Some(layers_at(copper, to, self.route_layer)),
            width,
        };
        match self.plan_laying(request) {
            Ok(laying) => {
                // The corners clicked so far stay as a track of their own.
                if self.route_pending.len() >= 2 {
                    self.finish_route(cx);
                } else {
                    self.route_pending.clear();
                    self.route_cursor = None;
                    self.push_undo();
                }
                self.put_laying(&laying);
            }
            Err(_) => self.show_topo = true,
        }
        cx.notify();
    }

    /// The new router's route from pad `from` to pad `to`.
    fn lay_connection(&self, from: &End, to: &End) -> Result<Laying, String> {
        self.plan_laying(Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        })
    }

    /// The Connections card's Route buttons: lay each of `connections`
    /// (indices into the connections still to route, as they are now) in
    /// turn, each round the ones before, as one undo; and say how it went.
    pub(crate) fn route_connections(&mut self, connections: Vec<usize>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let list = self.derived().connections.list.clone();
        let wanted: Vec<(End, End)> = connections
            .into_iter()
            .filter_map(|c| list.get(c))
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect();
        let mut laid = 0;
        let mut failed: Vec<String> = Vec::new();
        let mut undone = false;
        for (from, to) in &wanted {
            // Skip one an earlier route already joined.
            let still = self.derived().connections.list.iter().any(|c| {
                (c.from.placement, c.from.pad, c.to.placement, c.to.pad)
                    == (from.placement, from.pad, to.placement, to.pad)
            });
            if !still {
                continue;
            }
            match self.lay_connection(from, to) {
                Ok(laying) => {
                    if !undone {
                        self.push_undo();
                        undone = true;
                    }
                    self.put_laying(&laying);
                    laid += 1;
                }
                Err(why) => failed.push(format!("{} → {}: {why}", from.label(), to.label())),
            }
        }
        self.lay_note = Some(match (laid, failed.first()) {
            (_, None) => format!("Routed {laid}."),
            (_, Some(first)) => format!(
                "Routed {laid} of {}. {first}{}",
                laid + failed.len(),
                if failed.len() > 1 {
                    format!(" (and {} more)", failed.len() - 1)
                } else {
                    String::new()
                }
            ),
        });
        cx.notify();
    }
}
