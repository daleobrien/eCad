//! One via where one will do: a route that changes layer on its way to a
//! pad an earlier route's via is joined to (just beside it, or further
//! along) ends at that via instead of adding its own.
//!
//! The way is found pad to pad first. Only when it has vias, and a via
//! joined to an end pad is near enough the other end that going there could
//! cost less, is it found again to that via; kept when it has fewer vias
//! and does cost less. A via inside the end pad is the end already
//! ([`crate::request::pad_via`]).
//!
//! PathFinder's own ways are left as its rounds settled them: one ended at a
//! via instead takes room the others were settled round, and more are left
//! open (`quick`: 415, against 385).

use super::{Job, RouteEngine};
use crate::board::Via;
use crate::board_copper::BoardCopper;
use crate::geometry::Pt;
use crate::laid::Laying;
use crate::request::{end_pads, pad_via, Request};
use crate::route::Router;
use crate::topo::Steer;
use crate::tuning;

/// `laying`, the way found for `request`, or the way `engine` finds to a
/// via joined to an end pad, when that saves a via and costs
/// less. A way along a guide (Sketch, Nudge) is left as it was drawn.
pub(super) fn fewer_vias(
    job: &Job,
    engine: &dyn RouteEngine,
    request: Request,
    steer: Steer<'_>,
    laying: Laying,
) -> Laying {
    if laying.vias.is_empty() || steer.guide.is_some() {
        return laying;
    }
    let (Some(from), Some(to)) = end_pads(job.router.copper(), request.from, request.to) else {
        return laying;
    };
    // Each end as it was asked for, its pad named by its layers: pads can be
    // stacked on both faces at one spot, and once one end is a via that
    // alone tells which of them the other is.
    let end = |pad: usize| {
        let site = &job.router.copper().pads[pad];
        match pad_via(job.router, pad) {
            Some((at, more)) => (at, site.layers | more),
            None => (site.center, site.layers),
        }
    };
    let mut ends = [
        request
            .from_layers
            .map_or_else(|| end(from), |on| (request.from, on)),
        request
            .to_layers
            .map_or_else(|| end(to), |on| (request.to, on)),
    ];
    let fixed = [request.from_layers.is_some(), request.to_layers.is_some()];
    let mut best = laying;
    for (i, pad) in [from, to].into_iter().enumerate() {
        if fixed[i] || best.vias.is_empty() {
            continue;
        }
        let far = ends[1 - i].0;
        let Some(via) = via_joined(job.router, pad, far, &best) else {
            continue;
        };
        let mut again = ends;
        again[i] = (via.at, via.layers());
        if again[0].0.distance(again[1].0) < 1e-6 {
            continue;
        }
        let asked = Request {
            from: again[0].0,
            from_layers: Some(again[0].1),
            to: again[1].0,
            to_layers: Some(again[1].1),
            ..request
        };
        if let Ok(found) = engine.route(job, asked, steer) {
            if found.vias.len() < best.vias.len() && cost(&found) < cost(&best) {
                (best, ends) = (found, again);
            }
        }
    }
    best
}

/// A way's length, and what its vias cost.
fn cost(laying: &Laying) -> f64 {
    laying.length() + tuning::current().topo.via_cost * laying.vias.len() as f64
}

/// The via `pad`'s net has outside the pad, joined to it by tracks and
/// vias, that's nearest `far`, the route's other end; `None` when from none
/// of them would even a straight track, with one via fewer than `found`,
/// cost less than it. Room only held for a route to come doesn't count.
fn via_joined<'a>(router: &'a Router, pad: usize, far: Pt, found: &Laying) -> Option<&'a Via> {
    let copper = router.copper();
    let site = &copper.pads[pad];
    let net = site.net?;
    let first_via = copper.track_base() + copper.tracks.len();
    let ours = |item: usize| router.start_of(item).net == Some(net);
    let most = cost(found) - tuning::current().topo.via_cost * (found.vias.len() - 1) as f64;
    let mut near: Vec<(f64, usize)> = copper
        .vias
        .iter()
        .enumerate()
        .map(|(v, via)| (via.at.distance(far), v))
        .filter(|&(gap, v)| {
            gap < most
                && ours(first_via + v)
                && !router.holds(&copper.vias[v].id)
                && !site.contains(copper.vias[v].at)
        })
        .collect();
    if near.is_empty() {
        return None;
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pieces = (copper.track_base()..first_via + copper.vias.len())
        .filter(|&item| {
            let id = match item.checked_sub(first_via) {
                Some(v) => &copper.vias[v].id,
                None => &copper.tracks[item - copper.track_base()].id,
            };
            ours(item) && !router.holds(id)
        })
        .collect();
    let joined = joined_to(copper, pad, pieces);
    near.into_iter()
        .find(|(_, v)| joined.contains(&(first_via + v)))
        .map(|(_, v)| &copper.vias[v])
}

/// Which of `pieces` (tracks and vias of the net of `pad`, as in
/// [`BoardCopper::group`]) join it, through each other. Asked of the
/// copper rather than of its groups: a router grown as routes are laid
/// doesn't join the groups at a route's two ends.
fn joined_to(copper: &BoardCopper, pad: usize, mut pieces: Vec<usize>) -> Vec<usize> {
    let mut reached = vec![pad];
    let mut next = 0;
    while let Some(&at) = reached.get(next) {
        next += 1;
        pieces.retain(|&piece| {
            let touches = copper.touch(at, piece);
            if touches {
                reached.push(piece);
            }
            !touches
        });
    }
    reached
}
