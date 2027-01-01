//! Waypoints and nudges (P5): drag a route the new router laid and it's
//! laid again to pass the point it's dragged to, keeping the rest of its
//! way. Drag it over a part and it goes round the part's other side: the
//! topology changes, and the copper follows, pulled tight.
//!
//! The route's own centre line, bent out through the point, guides the
//! search (a [`Guide`] with a little slack), so it's the same machinery as
//! sketching: the guide picks which side of each obstacle the route
//! passes, and the rubber band does the rest. A point in open board that
//! changes no side changes nothing once the band pulls tight.

use std::collections::HashMap;

use uuid::Uuid;

use super::{route_along, setup, Request, Setup, Why};
use crate::board::Track;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::geometry::{Geometry, Pt};
use crate::laid::{LaidRoute, Laying, Reflowed};
use crate::model::Drawing;
use crate::route::Router;
use crate::topo::{Guide, Steer};

/// How far from the bent centre line a nudged route may stray for nothing.
pub(super) const SLACK: f64 = 0.5;

/// The route's centre line, from its start to its end, through its
/// tracks' corners.
pub(super) fn centre_line(route: &LaidRoute, tracks: &[Track]) -> Vec<Pt> {
    let mut line = vec![route.from];
    for id in &route.tracks {
        if let Some(track) = tracks.iter().find(|t| t.id == *id) {
            line.extend(track.points.iter().copied());
        }
    }
    line.push(route.to);
    line.dedup_by(|a, b| a.distance(*b) < 1e-9);
    line
}

/// How near a corner a grab takes that corner (rather than the piece it
/// begins), millimetres.
const ON_CORNER: f64 = 1.0;

/// `line` pulled out through `through`: the corner nearest `grab` moved
/// there, if the grab was on one (its ends stay put), or `through` put in
/// after the corner that begins the piece nearest `grab`.
fn bent(line: &[Pt], grab: Pt, through: Pt) -> Vec<Pt> {
    let last = line.len().saturating_sub(1);
    let corner = (1..last)
        .min_by(|a, b| line[*a].distance(grab).total_cmp(&line[*b].distance(grab)))
        .filter(|i| line[*i].distance(grab) <= ON_CORNER);
    if let Some(i) = corner {
        let mut out = line.to_vec();
        out[i] = through;
        return out;
    }
    let piece = line
        .windows(2)
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = Geometry::distance_to_segment(grab, a[0], a[1]);
            let db = Geometry::distance_to_segment(grab, b[0], b[1]);
            da.total_cmp(&db)
        })
        .map_or(0, |(i, _)| i);
    let mut out = line.to_vec();
    out.insert((piece + 1).min(out.len()), through);
    out
}

/// `route` (whose copper is among `tracks`) laid again to pass `through`,
/// the piece nearest `grab` pulled out to it, round the copper `router`
/// knows; or why it can't be. Keeps its id, style and width.
pub fn nudge_with(
    router: &Router,
    setup: &Setup,
    route: &LaidRoute,
    tracks: &[Track],
    grab: Pt,
    through: Pt,
) -> Result<Laying, Why> {
    nudged(router, setup, route, tracks, grab, through, None)
}

/// [`nudge_with`], laid by `engine` (`None` is the default engine).
fn nudged(
    router: &Router,
    setup: &Setup,
    route: &LaidRoute,
    tracks: &[Track],
    grab: Pt,
    through: Pt,
    engine: Option<&'static dyn RouteEngine>,
) -> Result<Laying, Why> {
    let guide = Guide::new(bent(&centre_line(route, tracks), grab, through), SLACK);
    relay(
        router,
        setup,
        route,
        Steer::guided(&guide).with_engine(engine),
    )
}

/// `route` laid again from end to end as `steer` steers it, keeping its
/// id, style and width.
pub(super) fn relay(
    router: &Router,
    setup: &Setup,
    route: &LaidRoute,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    let request = Request {
        from: route.from,
        from_layers: None,
        to: route.to,
        to_layers: None,
        width: Some(route.width),
    };
    let mut laying = route_along(router, setup, |_| route.style, request, steer)?;
    laying.route.id = route.id;
    Ok(laying)
}

/// The route `id` on the board in `drawing` laid again to pass `through`,
/// the piece nearest `grab` pulled out to it, ready to put in place of the
/// old ([`crate::board::Board::apply_reflows`]); or why it can't be.
pub fn nudge(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    id: Uuid,
    grab: Pt,
    through: Pt,
) -> Result<Reflowed, Why> {
    nudge_using(drawing, footprints, id, grab, through, None)
}

/// [`nudge`], the route laid by `engine` (`None` is the default engine).
pub fn nudge_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    id: Uuid,
    grab: Pt,
    through: Pt,
    engine: Option<&'static dyn RouteEngine>,
) -> Result<Reflowed, Why> {
    let board = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
        .ok_or_else(|| Why::plain("There's no board"))?;
    let route = board
        .routes
        .iter()
        .find(|r| r.id == id && r.intact(board))
        .ok_or_else(|| Why::plain("That track was changed by hand, so it no longer re-routes"))?;
    let setup = setup(drawing).ok_or_else(|| Why::plain("There's no board"))?;
    let router = Router::new(drawing, footprints).ok_or_else(|| Why::plain("There's no board"))?;
    let laying = nudged(&router, &setup, route, &board.tracks, grab, through, engine)?;
    Ok(Reflowed {
        old: route.clone(),
        laying,
        kept: false,
    })
}
