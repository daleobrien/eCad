//! Laying routes with the new router (P4): **Tab** while routing lays its
//! way from the last corner to the pad the guide points at, and the
//! Connections card's Route buttons lay a connection, a bundle or all of
//! them. Each route goes on the board as plain tracks and vias, drawn in
//! its net class's style, with a record of the obstacles it wraps so it
//! can re-flow when its parts move (see [`ecad_core::laid`]).

use super::*;
use ecad_core::connections::End;
use ecad_core::laid::{lay, Ends, Laying, PadRef};
use ecad_core::route::Router;
use ecad_core::rules::{guessed_base, net_style};
use ecad_core::topo::Map;
use ecad_core::BoardCopper;

/// The vias the new router adds (diameter and drill, millimetres), unless
/// the fab's least are bigger.
const VIA: (f64, f64) = (0.6, 0.3);

/// The pad centred at `at`, as a reference that moves with its footprint.
fn pad_ref(copper: &BoardCopper, at: Pt) -> Option<PadRef> {
    copper
        .pads
        .iter()
        .find(|pad| pad.center.distance(at) < 1e-6)
        .map(|pad| PadRef {
            placement: pad.placement,
            pad: pad.index,
        })
}

/// The copper layers (a bitmask) of the pad centred at `at`, or `layer`.
fn layers_at(copper: &BoardCopper, at: Pt, layer: CopperLayer) -> u32 {
    copper
        .pads
        .iter()
        .find(|pad| pad.center.distance(at) < 1e-6)
        .map_or(1 << layer.depth(), |pad| pad.layers)
}

impl SheetView {
    /// The board on the board's page.
    fn the_board(&self) -> Option<&ecad_core::Board> {
        let page = self.drawing.board_page_index()?;
        self.drawing.pages[page].board.as_ref()
    }

    /// The new router's route from `from` (on any of `from_layers`) to `to`
    /// (on any of `to_layers`), `width` wide or its net's width, ready to
    /// lay; or why there's none.
    fn plan_laying(
        &self,
        (from, from_layers): (Pt, u32),
        (to, to_layers): (Pt, u32),
        width: Option<f64>,
    ) -> Result<Laying, String> {
        let board = self.the_board().ok_or("There's no board")?;
        let derived = self.derived();
        let router = Router::new(&self.drawing, &derived.footprints).ok_or("There's no board")?;
        let stack = CopperLayer::stack(board.layer_count);
        let layer = stack
            .iter()
            .copied()
            .find(|layer| from_layers & (1 << layer.depth()) != 0)
            .unwrap_or(CopperLayer::Top);
        let start = router.start_at(from, layer);
        let net = start.net.ok_or("The route doesn't start on a net")?;
        let width = width
            .or_else(|| router.limits().width(Some(net)))
            .unwrap_or(board.track_width);
        let style = derived
            .netlist
            .nets
            .get(net)
            .map(|n| net_style(&self.drawing, &n.name, guessed_base(&self.drawing, n)))
            .unwrap_or_default();
        let limits = board.limits();
        let via = (VIA.0.max(limits.via_diameter), VIA.1.max(limits.drill));
        let map = Map::new(&router, start, width / 2.0, via.0, &board.outline, &stack);
        let plan = map.search(&router, from, from_layers, to, to_layers)?;
        let copper = router.copper();
        let ends = Ends {
            from,
            from_pad: pad_ref(copper, from),
            to,
            to_pad: pad_ref(copper, to),
        };
        Ok(lay(&router, &map, &plan, (style, width), ends, via))
    }

    /// Put `laying` on the board (with no undo of its own).
    fn put_laying(&mut self, laying: Laying) {
        let Some(page) = self.drawing.board_page_index() else {
            return;
        };
        self.dirty = true;
        let drawing = Arc::make_mut(&mut self.drawing);
        if let Some(board) = drawing.pages[page].board.as_mut() {
            board.tracks.extend(laying.tracks);
            board.vias.extend(laying.vias);
            board.routes.push(laying.route);
            board.forget_pinned_routes();
        }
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
        let from_layers = 1 << self.route_layer.depth();
        let to_layers = layers_at(copper, to, self.route_layer);
        match self.plan_laying((from, from_layers), (to, to_layers), width) {
            Ok(laying) => {
                // The corners clicked so far stay as a track of their own.
                if self.route_pending.len() >= 2 {
                    self.finish_route(cx);
                } else {
                    self.route_pending.clear();
                    self.route_cursor = None;
                    self.push_undo();
                }
                self.put_laying(laying);
            }
            Err(_) => self.show_topo = true,
        }
        cx.notify();
    }

    /// Lay the connections from pad `from` to pad `to`, given as ends.
    fn lay_connection(&self, from: &End, to: &End) -> Result<Laying, String> {
        let derived = self.derived();
        let copper = derived.copper.as_ref().ok_or("There's no board")?;
        let layers = |end: &End| {
            copper
                .pads
                .iter()
                .find(|p| p.placement == end.placement && p.index == end.pad)
                .map_or(1 << CopperLayer::Top.depth(), |p| p.layers)
        };
        self.plan_laying((from.at, layers(from)), (to.at, layers(to)), None)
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
                    self.put_laying(laying);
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
