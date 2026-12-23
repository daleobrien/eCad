//! One connection routed by the engine its [`Steer`] names: by a via alone
//! where its pads overlap ([`overlap`]), else by the engine, else with
//! narrow ends ([`neck`]).

use super::{default_engine, neck, overlap, Job};
use crate::band::Style;
use crate::laid::Laying;
use crate::request::{Request, Setup, Why};
use crate::route::Router;
use crate::topo::Steer;

/// The route `request` asks for, round the copper `router` knows, styled by
/// `style_of` its net; or why there's none.
pub fn route_with(
    router: &Router,
    setup: &Setup,
    style_of: impl Fn(usize) -> Style + Sync,
    request: Request,
) -> Result<Laying, Why> {
    route_along(router, setup, style_of, request, Steer::default())
}

/// The route `request` asks for as [`route_with`] finds it, steered by
/// `steer` (a guide to keep near, a layer painted on). With no way at its
/// net's width, one with narrow ends at its pads ([`neck`]), unless
/// `steer` says full width only.
pub fn route_along(
    router: &Router,
    setup: &Setup,
    style_of: impl Fn(usize) -> Style + Sync,
    request: Request,
    steer: Steer<'_>,
) -> Result<Laying, Why> {
    // Pads overlapping on opposite faces: one via in both makes it.
    if let Some(laying) = overlap::overlap_laying(router, setup, &style_of, request) {
        return Ok(laying);
    }
    let job = Job {
        router,
        setup,
        style_of: &style_of,
    };
    let engine = steer.engine.unwrap_or_else(default_engine);
    engine.route(&job, request, steer).or_else(|why| {
        let narrow = (!steer.full_width)
            .then(|| neck::with_narrow_ends(&job, engine, request, steer))
            .flatten();
        narrow.ok_or(why)
    })
}
