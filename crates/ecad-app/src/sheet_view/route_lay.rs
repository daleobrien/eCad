//! Laying routes with the new router (P4): **Tab** while routing lays its
//! way from the last corner to the pad the guide points at, and the
//! Connections card's Route buttons lay a connection, a bundle or all of
//! them. Each route goes on the board as plain tracks and vias, drawn in
//! its net class's style, with a record of the obstacles it wraps so it
//! can re-flow when its parts move (see [`ecad_core::laid`]).

use super::routing_job::Progress;
use super::*;
use ecad_core::connections::End;
use ecad_core::engine::RouteEngine;
use ecad_core::laid::Laying;
use ecad_core::suggest::{joined, plan_connection_along, plan_route_with, put, Pours, Request};
use ecad_core::topo::Steer;
use ecad_core::{BoardCopper, Netlist};

/// The copper layers (a bitmask) of the pad centred at `at`, or `layer`.
fn layers_at(copper: &BoardCopper, at: Pt, layer: CopperLayer) -> u32 {
    copper
        .pads
        .iter()
        .find(|pad| pad.center.distance(at) < 1e-6)
        .map_or(1 << layer.depth(), |pad| pad.layers)
}

impl SheetView {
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
        // Worked out away from the screen; used if the route is still
        // where it was when it comes back.
        let drawing = self.drawing.clone();
        let footprints = derived.footprints.clone();
        let steer = Steer::default().with_engine(Some(self.route_engine()));
        self.run_routing(
            "Routing",
            1,
            move |_| {
                let netlist = Netlist::new(&drawing);
                plan_route_with(&drawing, &footprints, &netlist, request, steer)
            },
            move |view, found, current, cx| {
                if !current || !view.routing || view.route_pending.last() != Some(&from) {
                    return;
                }
                match found {
                    Ok(laying) => {
                        // The corners clicked so far stay as a track of
                        // their own.
                        if view.route_pending.len() >= 2 {
                            view.finish_route(cx);
                        } else {
                            view.route_pending.clear();
                            view.route_cursor = None;
                            view.push_undo();
                        }
                        view.put_laying(&laying);
                    }
                    Err(_) => view.show_topo = true,
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The Connections card's Route buttons: lay each of `connections`
    /// (indices into the connections still to route, as they are now) in
    /// turn, each round the ones before, away from the screen, then put
    /// them on the board as one undo; and say how it went.
    pub(crate) fn route_connections(&mut self, connections: Vec<usize>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let derived = self.derived();
        let wanted: Vec<(End, End)> = connections
            .into_iter()
            .filter_map(|c| derived.connections.list.get(c))
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let drawing = self.drawing.clone();
        let footprints = derived.footprints.clone();
        let engine = self.route_engine();
        self.lay_note = None;
        self.run_routing(
            "Routing",
            wanted.len(),
            move |progress| lay_all(&drawing, &footprints, &wanted, engine, progress),
            |view, (layings, failed), current, cx| {
                if !current {
                    view.lay_note =
                        Some("The board changed while routing, so nothing was laid.".into());
                    cx.notify();
                    return;
                }
                if !layings.is_empty() {
                    view.push_undo();
                    for laying in &layings {
                        view.put_laying(laying);
                    }
                }
                let laid = layings.len();
                view.lay_note = Some(match failed.first() {
                    None => format!("Routed {laid}."),
                    Some(first) => format!(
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
            },
            cx,
        );
    }
}

/// `wanted` laid in turn by `engine` on a copy of the board in `drawing`,
/// each round the ones before, skipping any an earlier one already joined:
/// the routes, and why any couldn't be. Stops early if told to.
fn lay_all(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engine: &'static dyn RouteEngine,
    progress: &Progress,
) -> (Vec<Laying>, Vec<String>) {
    let steer = Steer::default().with_engine(Some(engine));
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    let mut layings = Vec::new();
    let mut failed = Vec::new();
    let mut pours = Pours::default();
    for (from, to) in wanted {
        if progress.stopped() {
            break;
        }
        if !joined(&drawing, footprints, &mut pours, from.at, to.at) {
            let request = Request {
                from: from.at,
                from_layers: None,
                to: to.at,
                to_layers: None,
                width: None,
            };
            match plan_connection_along(&drawing, footprints, &netlist, &mut pours, request, steer)
            {
                Ok(laying) => {
                    pours.put(&mut drawing, &laying);
                    layings.push(laying);
                }
                Err(why) => {
                    failed.push(format!("{} → {}: {}", from.label(), to.label(), why.reason))
                }
            }
        }
        progress.step();
    }
    (layings, failed)
}
