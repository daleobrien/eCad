//! Re-flowing a route: laying it again after its parts (or the copper it
//! wraps) moved, the same way round. Each bend's obstacle is found where it
//! is now; the route goes from its start, by each bend in turn, to its
//! end, on each layer; then it's pulled tight again and given its style.
//! If that can't be done (a bend now lands in copper, a via is gone, or the
//! old way round now clashes), the route is found afresh and the topology
//! is lost.

use super::{Anchor, LaidRoute, PadRef};
use crate::band::{banded, finish, pull, tighten, Banded, Piece};
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::geometry::Pt;
use crate::route::Router;
use crate::topo::{Map, Plan};

/// How far out past its obstacle's room a bend is aimed, millimetres, so
/// that it's in free space even after rounding.
const CLEAR: f64 = 0.01;

/// A route laid again.
#[derive(Clone, Debug, PartialEq)]
pub struct Relaid {
    pub banded: Banded,
    /// Whether it kept its topology (it went the same way round).
    pub kept: bool,
    /// The plan found afresh, when it didn't.
    pub plan: Option<Plan>,
    /// Where it starts and ends now.
    pub from: Pt,
    pub to: Pt,
}

/// `route` laid again on the board `router` knows now, on `map` (made for
/// the route's net and width).
pub fn reflow(route: &LaidRoute, router: &Router, map: &Map) -> Result<Relaid, String> {
    let copper = router.copper();
    let pad_at = |pad: PadRef| {
        copper
            .pads
            .iter()
            .find(|p| p.placement == pad.placement && p.index == pad.pad)
            .map(|p| p.center)
    };
    let from = route.from_pad.and_then(pad_at).unwrap_or(route.from);
    let to = route.to_pad.and_then(pad_at).unwrap_or(route.to);
    match along(route, router, map, from, to) {
        Some(banded) => Ok(Relaid {
            banded,
            kept: true,
            plan: None,
            from,
            to,
        }),
        None => {
            let first = route.legs.first().map_or(CopperLayer::Top, |l| l.layer);
            let last = route.legs.last().map_or(first, |l| l.layer);
            let plan = map.search(router, from, layer_bit(first), to, layer_bit(last))?;
            let banded = crate::band::band(router, map.start(), map.half(), &plan, route.style);
            Ok(Relaid {
                banded,
                kept: false,
                plan: Some(plan),
                from,
                to,
            })
        }
    }
}

/// The route from `from` to `to` by its bends where their obstacles are
/// now, if every piece has a way.
pub(super) fn along(
    route: &LaidRoute,
    router: &Router,
    map: &Map,
    from: Pt,
    to: Pt,
) -> Option<Banded> {
    let copper = router.copper();
    let vias: Option<Vec<Pt>> = route
        .vias
        .iter()
        .map(|id| copper.vias.iter().find(|v| v.id == *id).map(|v| v.at))
        .collect();
    let vias = vias?;
    if vias.len() + 1 != route.legs.len() {
        return None;
    }
    let centre = |anchor: Anchor| -> Option<Pt> {
        match anchor {
            Anchor::Pad { placement, pad } => copper
                .pads
                .iter()
                .find(|p| p.placement == placement && p.index == pad)
                .map(|p| p.center),
            Anchor::Via { id } => copper.vias.iter().find(|v| v.id == id).map(|v| v.at),
            Anchor::Track { id } => copper
                .tracks
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.points.first().copied()),
            Anchor::Board => Some(Pt::ORIGIN),
        }
    };
    let ends: Vec<Pt> = std::iter::once(from)
        .chain(vias.iter().copied())
        .chain(std::iter::once(to))
        .collect();
    let start = map.start();
    let half = map.half();
    let mut pieces = Vec::new();
    for (i, leg) in route.legs.iter().enumerate() {
        let mut stops = vec![ends[i]];
        for wrap in &leg.wraps {
            let Some(at) = centre(wrap.around) else {
                continue;
            };
            let out = wrap.offset.unit().unwrap_or(Pt::ORIGIN) * CLEAR;
            stops.push(at + wrap.offset + out);
        }
        stops.push(ends[i + 1]);
        let mut path: Vec<Pt> = vec![stops[0]];
        for pair in stops.windows(2) {
            let piece = map.search_on(router, pair[0], pair[1], leg.layer).ok()?;
            path.extend(pull(&piece).into_iter().skip(1));
        }
        let tight = tighten(router, start, (leg.layer, half), &path);
        let (points, _) = finish(router, start, (leg.layer, half), tight, route.style);
        if !route.style.allows(&points) {
            return None;
        }
        pieces.push(Piece {
            layer: leg.layer,
            points,
        });
    }
    for piece in &pieces {
        let (first, rest) = piece.points.split_first()?;
        let end = *piece.points.last()?;
        // Going the same way round now clashes: better found afresh.
        if router
            .in_the_way(start, piece.layer, half, *first, rest, end)
            .is_some()
            || !router.clear_of_edge(half, *first, rest)
        {
            return None;
        }
    }
    Some(banded(pieces, vias, Vec::new()))
}
