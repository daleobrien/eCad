//! Suggested routes (P5): the new router's way for each connection asked
//! for, each round the ones before, ready to show as ghosts and accept;
//! and, for one it can't route, why, in plain words, with a fix to try
//! where there's one ("A track needs 0.65 mm between U3 pad 2 and U3 pad 3;
//! there's 0.40 mm", "Move J1 0.3 mm right").

mod candidates;
mod nudge;
mod paint;
pub mod pair;
mod pour_link;
mod reroute;
mod sketch;
#[cfg(test)]
mod tests;
mod why;

pub use candidates::{candidates_each, Candidate};
pub use nudge::{nudge, nudge_with};
pub use paint::{paint_layer, paint_with, Painted};
pub use pour_link::{cost, plan_connection, plan_connection_along, Pours};
pub use reroute::{reroute, Reroute};
pub use sketch::{picked, sketch, sketch_each};
pub use why::diagnose;

use std::collections::HashMap;

use uuid::Uuid;

use crate::band::Style;
use crate::board::CopperLayer;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::connections::End;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::laid::{lay, Ends, Laying, PadRef};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
use crate::rules::{guessed_base, net_style};
use crate::topo::{Map, Steer};

/// The vias the new router adds (diameter and drill, millimetres), unless
/// the fab's least are bigger.
const VIA: (f64, f64) = (0.6, 0.3);

/// Why a route couldn't be found, where, and what might fix it.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub reason: String,
    /// Where it got stuck, board millimetres.
    pub at: Option<Pt>,
    pub fix: Option<MoveFix>,
}

impl Why {
    fn plain(reason: &str) -> Self {
        Self {
            reason: reason.to_string(),
            at: None,
            fix: None,
        }
    }
}

/// A fix to try: move a footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveFix {
    pub placement: Uuid,
    /// How far, board millimetres.
    pub by: Pt,
    /// In plain words: "Move J1 0.3 mm right".
    pub label: String,
}

/// A route asked for: from and to, on the layers given (a bitmask), or on
/// the pad's there when none are, `width` wide or its net's width.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Request {
    pub from: Pt,
    pub from_layers: Option<u32>,
    pub to: Pt,
    pub to_layers: Option<u32>,
    pub width: Option<f64>,
}

/// What the router needs of the board besides its copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub outline: Vec<Pt>,
    pub stack: Vec<CopperLayer>,
    /// The board's track width, for copper on no net with a width.
    pub track_width: f64,
    /// Its vias' diameter and drill.
    pub via: (f64, f64),
}

/// A suggestion: a connection, and its route or why there's none.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub from: End,
    pub to: End,
    pub result: Result<Laying, Why>,
}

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

/// The copper layers of the pad centred at `at` (a bitmask), or the top.
fn layers_at(copper: &BoardCopper, at: Pt) -> u32 {
    copper
        .pads
        .iter()
        .find(|pad| pad.center.distance(at) < 1e-6)
        .map_or(layer_bit(CopperLayer::Top), |pad| pad.layers)
}

/// The route `request` asks for, round the copper `router` knows, styled by
/// `style_of` its net; or why there's none.
pub fn route_with(
    router: &Router,
    setup: &Setup,
    style_of: impl Fn(usize) -> Style,
    request: Request,
) -> Result<Laying, Why> {
    route_along(router, setup, style_of, request, Steer::default())
}

/// The route `request` asks for as [`route_with`] finds it, steered by
/// `steer` (a guide to keep near, a layer painted on).
pub fn route_along(
    router: &Router,
    setup: &Setup,
    style_of: impl Fn(usize) -> Style,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let copper = router.copper();
    let from_layers = request
        .from_layers
        .unwrap_or_else(|| layers_at(copper, request.from));
    let to_layers = request
        .to_layers
        .unwrap_or_else(|| layers_at(copper, request.to));
    let layer = setup
        .stack
        .iter()
        .copied()
        .find(|layer| from_layers & layer_bit(*layer) != 0)
        .unwrap_or(CopperLayer::Top);
    let start = router.start_at(request.from, layer);
    let net = start
        .net
        .ok_or_else(|| Why::plain("The route doesn't start on a net"))?;
    let width = request
        .width
        .or_else(|| router.limits().width(Some(net)))
        .unwrap_or(setup.track_width);
    let half = width / 2.0;
    let map = Map::new(
        router,
        start,
        half,
        setup.via.0,
        &setup.outline,
        &setup.stack,
    );
    let (from, to) = ((request.from, from_layers), (request.to, to_layers));
    let plan = map
        .search_along(router, from, to, steer)
        .map_err(|no| diagnose(router, start, half, no))?;
    let ends = Ends {
        from: request.from,
        from_pad: pad_ref(copper, request.from),
        to: request.to,
        to_pad: pad_ref(copper, request.to),
    };
    Ok(lay(
        router,
        &map,
        &plan,
        (style_of(net), width),
        ends,
        setup.via,
    ))
}

/// The board's setup in `drawing`, if it has a board.
pub(super) fn setup(drawing: &Drawing) -> Option<Setup> {
    let page = drawing.board_page_index()?;
    let board = drawing.pages[page].board.as_ref()?;
    let limits = board.limits();
    Some(Setup {
        outline: board.outline.clone(),
        stack: CopperLayer::stack(board.layer_count),
        track_width: board.track_width,
        via: (VIA.0.max(limits.via_diameter), VIA.1.max(limits.drill)),
    })
}

/// The route `request` asks for on the board in `drawing` (whose nets are
/// `netlist`), in its net class's style; or why there's none.
pub fn plan_route(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    request: Request,
) -> Result<Laying, Why> {
    plan_along(drawing, footprints, netlist, request, Steer::default())
}

/// The route `request` asks for as [`plan_route`] finds it, steered by
/// `steer`.
fn plan_along(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let setup = setup(drawing).ok_or_else(|| Why::plain("There's no board"))?;
    let router = Router::new(drawing, footprints).ok_or_else(|| Why::plain("There's no board"))?;
    let style_of = |net: usize| {
        netlist
            .nets
            .get(net)
            .map(|n| net_style(drawing, &n.name, guessed_base(drawing, n)))
            .unwrap_or_default()
    };
    route_along(&router, &setup, style_of, request, steer)
}

/// A suggestion for each of `wanted` (pairs of pads) on the board in
/// `drawing`, in turn, each round the ones before; on a net with a pour,
/// through the pour where that's shorter. One an earlier one (or the pour)
/// already joined is left out.
pub fn suggest(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
) -> Vec<Suggestion> {
    let mut out = Vec::new();
    suggest_each(drawing, footprints, wanted, &mut |s| {
        out.push(s);
        true
    });
    out
}

/// [`suggest`], handing each suggestion to `each` as soon as it's worked
/// out; it stops when `each` says not to go on.
pub fn suggest_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    suggest_steered(drawing, footprints, wanted, Steer::default(), each);
}

/// [`suggest_each`], each track steered by `steer`.
pub fn suggest_steered(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    steer: Steer<'_>,
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    let mut pours = Pours::default();
    for (from, to) in wanted {
        if joined(&drawing, footprints, &mut pours, from.at, to.at) {
            continue;
        }
        let request = Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        };
        let result =
            plan_connection_along(&drawing, footprints, &netlist, &mut pours, request, steer);
        if let Ok(laying) = &result {
            pours.put(&mut drawing, laying);
        }
        let go_on = each(Suggestion {
            from: from.clone(),
            to: to.clone(),
            result,
        });
        if !go_on {
            return;
        }
    }
}

/// Whether the pads centred at `a` and `b` on the board in `drawing` are
/// joined already, by copper or a pour.
pub fn joined(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    pours: &mut Pours,
    a: Pt,
    b: Pt,
) -> bool {
    let fills = pours.of(drawing, footprints);
    let copper = BoardCopper::with_fills(drawing, footprints, Some(fills));
    let group = |at: Pt| {
        copper
            .pads
            .iter()
            .position(|pad| pad.center.distance(at) < 1e-6)
            .map(|i| copper.group[i])
    };
    matches!((group(a), group(b)), (Some(x), Some(y)) if x == y)
}

/// Put `laying` on the board in `drawing`.
pub fn put(drawing: &mut Drawing, laying: &Laying) {
    let Some(page) = drawing.board_page_index() else {
        return;
    };
    if let Some(board) = drawing.pages[page].board.as_mut() {
        board.tracks.extend(laying.tracks.iter().cloned());
        board.vias.extend(laying.vias.iter().cloned());
        board.routes.extend(laying.records().cloned());
        board.forget_pinned_routes();
    }
}
