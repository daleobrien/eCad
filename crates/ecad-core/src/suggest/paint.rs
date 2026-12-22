//! Layer painting (P5): brush an area onto a layer to say "routes go on
//! this layer here", and the routes the new router laid through it on
//! other layers are laid again, each keeping its way round things
//! elsewhere (its own centre line guides it), changing layer by vias to be
//! on the painted layer inside the area.
//!
//! The paint isn't kept: once laid, each route's record holds its layers,
//! so it stays on them when its parts move.

use std::collections::HashMap;

use super::nudge::{centre_line, relay, SLACK};
use super::{setup, Setup, Why};
use crate::board::Track;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::laid::{LaidRoute, Laying, Reflowed};
use crate::model::Drawing;
use crate::route::Router;
use crate::topo::{Guide, LayerPaint, Steer};

/// What painting did: the routes laid again, and why any couldn't be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Painted {
    pub relaid: Vec<Reflowed>,
    pub failed: Vec<Why>,
}

/// Whether `route` (its copper among `tracks`) runs through `paint` on a
/// layer other than the painted one.
fn crosses_off_layer(route: &LaidRoute, tracks: &[Track], paint: &LayerPaint) -> bool {
    route
        .tracks
        .iter()
        .filter_map(|id| tracks.iter().find(|t| t.id == *id))
        .filter(|track| track.layer != paint.layer)
        .any(|track| track.points.windows(2).any(|w| paint.touches(w[0], w[1])))
}

/// `route` (its copper among `tracks`) laid again to be on `paint`'s layer
/// where it's painted, keeping its way elsewhere, round the copper
/// `router` knows; or why it can't be.
pub fn paint_with(
    router: &Router,
    setup: &Setup,
    route: &LaidRoute,
    tracks: &[Track],
    paint: &LayerPaint,
) -> Result<Laying, Why> {
    paint_using(router, setup, route, tracks, paint, None)
}

/// [`paint_with`], laid by `engine` (`None` is the default engine).
fn paint_using(
    router: &Router,
    setup: &Setup,
    route: &LaidRoute,
    tracks: &[Track],
    paint: &LayerPaint,
    engine: Option<&'static dyn RouteEngine>,
) -> Result<Laying, Why> {
    let guide = Guide::new(centre_line(route, tracks), SLACK);
    let steer = Steer {
        guide: Some(&guide),
        paint: Some(paint),
        engine,
        push: None,
        demand: None,
    };
    relay(router, setup, route, steer)
}

/// The routes on the board in `drawing` that run through `paint` on
/// another layer, each laid again in turn (round the ones before) to be on
/// its layer there, ready to put in place of the old
/// ([`crate::board::Board::apply_reflows`]).
pub fn paint_layer(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    paint: &LayerPaint,
) -> Painted {
    paint_layer_using(drawing, footprints, paint, None)
}

/// [`paint_layer`], each route laid by `engine` (`None` is the default
/// engine).
pub fn paint_layer_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    paint: &LayerPaint,
    engine: Option<&'static dyn RouteEngine>,
) -> Painted {
    let mut out = Painted::default();
    let Some(setup) = setup(drawing) else {
        return out;
    };
    let Some(page) = drawing.board_page_index() else {
        return out;
    };
    let mut drawing = drawing.clone();
    let painted: Vec<LaidRoute> = match drawing.pages[page].board.as_ref() {
        Some(board) => board
            .routes
            .iter()
            .filter(|r| r.intact(board) && crosses_off_layer(r, &board.tracks, paint))
            .cloned()
            .collect(),
        None => return out,
    };
    for route in painted {
        let Some(router) = Router::new(&drawing, footprints) else {
            break;
        };
        let Some(board) = drawing.pages[page].board.as_ref() else {
            break;
        };
        match paint_using(&router, &setup, &route, &board.tracks, paint, engine) {
            Ok(laying) => {
                let relaid = Reflowed {
                    old: route,
                    laying,
                    kept: false,
                };
                if let Some(board) = drawing.pages[page].board.as_mut() {
                    board.apply_reflows(std::slice::from_ref(&relaid));
                }
                out.relaid.push(relaid);
            }
            Err(why) => out.failed.push(why),
        }
    }
    out
}
