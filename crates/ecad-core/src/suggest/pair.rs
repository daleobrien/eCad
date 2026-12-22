//! Routing a differential pair as one (P8): each connection of the pair's
//! first net is matched with the connection of its partner whose pads lie
//! beside it, and the two are routed together. First a **corridor**: one
//! route wide enough for both tracks and the gap between them, either side
//! of the first track, found with the partner's copper counted as the
//! first net's (so it can leave pads lying side by side). Then each track
//! is routed kept along the corridor, the partner round the first, so they
//! run side by side at the nets' gap rather than each finding a way of its
//! own. Where no corridor fits, the first is routed plainly and its partner
//! along it.

use std::collections::HashMap;

use super::{plan_route_with, put, route_along, setup, Request, Setup, Suggestion, Why};
use crate::band::Style;
use crate::connections::{Connection, End};
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
use crate::rules::{guessed_base, net_style};
use crate::topo::{Guide, Steer};

/// How far from the first route the partner may stray for nothing.
const SLACK: f64 = 0.5;

/// Room left for the partner beyond what it needs, so it isn't too tight
/// to search, millimetres.
const SPARE: f64 = 0.05;

/// A connection, as its two ends.
pub type Ends = (End, End);

/// The connections of net `a` in `list`, each with the connection of net
/// `b` whose ends lie nearest its own, turned the same way round; a
/// connection of `a` with none of `b` left is left out.
pub fn matched(list: &[Connection], a: usize, b: usize) -> Vec<(Ends, Ends)> {
    let mut partners: Vec<&Connection> = list.iter().filter(|c| c.net == b).collect();
    let mut out = Vec::new();
    for c in list.iter().filter(|c| c.net == a) {
        let apart = |p: &Connection| {
            let same = c.from.at.distance(p.from.at) + c.to.at.distance(p.to.at);
            let turned = c.from.at.distance(p.to.at) + c.to.at.distance(p.from.at);
            (same.min(turned), turned < same)
        };
        let Some((k, _)) = partners
            .iter()
            .enumerate()
            .min_by(|(_, x), (_, y)| apart(x).0.total_cmp(&apart(y).0))
        else {
            break;
        };
        let p = partners.remove(k);
        let partner = if apart(p).1 {
            (p.to.clone(), p.from.clone())
        } else {
            (p.from.clone(), p.to.clone())
        };
        out.push(((c.from.clone(), c.to.clone()), partner));
    }
    out
}

/// The way `laying` goes, as one stroke: its tracks' points in turn.
pub fn stroke(laying: &Laying) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for p in laying.tracks.iter().flat_map(|t| t.points.iter()) {
        if out.last().is_none_or(|q| q.distance(*p) > 1e-9) {
            out.push(*p);
        }
    }
    out
}

/// A guide keeping a route along `laying`.
pub fn along(laying: &Laying) -> Guide {
    Guide::new(stroke(laying), SLACK)
}

/// `router` with net `b`'s pads counted as net `a`'s.
pub fn merged(router: &Router, a: usize, b: usize) -> Router {
    let mut copper = router.copper().clone();
    for pad in &mut copper.pads {
        if pad.net == Some(b) {
            pad.net = Some(a);
        }
    }
    Router::from_parts(copper, router.limits().clone(), router.names().to_vec())
        .on_board(router.outline())
}

/// Net `a`'s route for the pair of nets `a` and `b` along `request` (`a`'s
/// connection), keeping room for `b` beside it: found and pulled tight as
/// if wide enough for a track either side with the gap between (with `b`'s
/// pads counted as `a`'s), then laid at `a`'s own width. Fails if it
/// leaves no room, or would pass too near one of `b`'s pads. `steer`
/// steers it (a sketched stroke).
pub fn lead(
    router: &Router,
    setup: &Setup,
    style: Style,
    (a, b): (usize, usize),
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let limits = router.limits();
    let width = |n| limits.width(Some(n)).unwrap_or(setup.track_width);
    let gap = limits.gap_between(Some(a), Some(b));
    let pitch = (width(a) + width(b)) / 2.0 + gap;
    let own = request.width.unwrap_or(width(a));
    let wide = Request {
        width: Some(own + 2.0 * (pitch + SPARE)),
        ..request
    };
    let mut laying = route_along(&merged(router, a, b), setup, |_| style, wide, steer)?;
    for track in &mut laying.tracks {
        track.width = own;
    }
    laying.route.width = own;
    laying.route.fingerprint = crate::laid::fingerprint(&laying.tracks, &laying.vias);
    let near = router
        .copper()
        .pads
        .iter()
        .filter(|pad| pad.net == Some(b))
        .any(|pad| {
            laying.tracks.iter().any(|t| {
                t.segments()
                    .iter()
                    .any(|(p, q)| pad.distance_to_segment(*p, *q) < own / 2.0 + gap - 1e-6)
            })
        });
    if near {
        return Err(Why::plain(
            "The pair's first track would pass its partner's pad",
        ));
    }
    Ok(laying)
}

/// Suggestions for `pairs` (from [`matched`]) on the board in `drawing`:
/// for each, the first connection routed, then its partner along it,
/// handing each to `each` as it's worked out; it stops when `each` says
/// not to go on.
pub fn route_pairs_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    pairs: &[(Ends, Ends)],
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    route_pairs_using(drawing, footprints, pairs, None, each);
}

/// [`route_pairs_each`], each route laid by `engine` (`None` is the
/// default engine).
pub fn route_pairs_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    pairs: &[(Ends, Ends)],
    engine: Option<&'static dyn RouteEngine>,
    each: &mut dyn FnMut(Suggestion) -> bool,
) {
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    for (first, second) in pairs {
        let go_on = route_pair(
            &mut drawing,
            footprints,
            &netlist,
            (first, second),
            Steer::default().with_engine(engine),
            each,
        );
        if !go_on {
            return;
        }
    }
}

/// One pair of connections routed as one on the board in `drawing` (whose
/// nets are `netlist`), each laid on it as it's found: `first` leaving
/// room for its partner, steered by `steer`, then `second` along it (or
/// the other way round, where only that leaves room). Each is handed to
/// `each`; returns whether it said to go on.
pub(super) fn route_pair(
    drawing: &mut Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    (first, second): (&Ends, &Ends),
    steer: Steer<'_>,
    each: &mut dyn FnMut(Suggestion) -> bool,
) -> bool {
    let request = |(from, to): &Ends| Request {
        from: from.at,
        from_layers: None,
        to: to.at,
        to_layers: None,
        width: None,
    };
    // The first, leaving room for its partner, if there's room; the other
    // first if not (where the way bends round the partner's pad, the
    // inner of the two must lead).
    let lead_with = |first: &Ends, second: &Ends| {
        let router = Router::new(drawing, footprints)?;
        let setup = setup(drawing)?;
        let a = router
            .start_at(first.0.at, crate::board::CopperLayer::Top)
            .net?;
        let b = router
            .start_at(second.0.at, crate::board::CopperLayer::Top)
            .net?;
        let style = netlist
            .nets
            .get(a)
            .map(|n| net_style(drawing, &n.name, guessed_base(drawing, n)))
            .unwrap_or_default();
        lead(&router, &setup, style, (a, b), request(first), steer).ok()
    };
    let (led, first, second) = match lead_with(first, second) {
        Some(laying) => (Ok(laying), first, second),
        None => match lead_with(second, first) {
            Some(laying) => (Ok(laying), second, first),
            None => (
                plan_route_with(drawing, footprints, netlist, request(first), steer),
                first,
                second,
            ),
        },
    };
    let guide = led.as_ref().ok().map(along);
    if let Ok(laying) = &led {
        put(drawing, laying);
    }
    if !each(Suggestion {
        from: first.0.clone(),
        to: first.1.clone(),
        result: led,
    }) {
        return false;
    }
    let steer = guide
        .as_ref()
        .map(|g| Steer::guided(g).with_engine(steer.engine))
        .unwrap_or(steer);
    let followed = plan_route_with(drawing, footprints, netlist, request(second), steer);
    if let Ok(laying) = &followed {
        put(drawing, laying);
    }
    each(Suggestion {
        from: second.0.clone(),
        to: second.1.clone(),
        result: followed,
    })
}
