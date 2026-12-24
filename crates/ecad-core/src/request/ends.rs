//! The pads, and vias in them, at the ends of a route asked for.

use crate::board::CopperLayer;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::geometry::Pt;
use crate::route::Router;

/// The pads centred at `at`: usually one, but footprints on both faces
/// can put a pad on each at one spot.
pub(crate) fn pads_at(copper: &BoardCopper, at: Pt) -> impl Iterator<Item = usize> + '_ {
    copper
        .pads
        .iter()
        .enumerate()
        .filter(move |(_, pad)| pad.center.distance(at) < 1e-6)
        .map(|(i, _)| i)
}

/// The pads a connection from `a` to `b` joins: of the pads centred at
/// each, a pair on one net when there is one (footprints on both faces can
/// stack pads of different nets at one spot), else the first at each. Of
/// such pairs, two pads not joined yet come first: footprints on both
/// faces can also stack two pads of one net at one spot, a connection with
/// `a` and `b` the same that only a via makes, never one pad twice.
pub(crate) fn end_pads(copper: &BoardCopper, a: Pt, b: Pt) -> (Option<usize>, Option<usize>) {
    let pair = |apart: bool| {
        pads_at(copper, a).find_map(|i| {
            let net = copper.pads[i].net?;
            pads_at(copper, b)
                .find(|&j| {
                    copper.pads[j].net == Some(net)
                        && (!apart || copper.group[i] != copper.group[j])
                })
                .map(|j| (Some(i), Some(j)))
        })
    };
    pair(true)
        .or_else(|| pair(false))
        .unwrap_or((pads_at(copper, a).next(), pads_at(copper, b).next()))
}

/// The copper layers (a bitmask) of the pads a connection from `a` to `b`
/// joins (see [`end_pads`]); a via's for an end at one that isn't a pad
/// (a route laid to another's via), else the top.
pub(crate) fn end_layers(copper: &BoardCopper, a: Pt, b: Pt) -> (u32, u32) {
    let (x, y) = end_pads(copper, a, b);
    let layers = |pad: Option<usize>, at: Pt| match pad {
        Some(p) => copper.pads[p].layers,
        None => {
            let via = copper.vias.iter().find(|via| via.at.distance(at) < 1e-6);
            via.map_or(layer_bit(CopperLayer::Top), |via| via.layers())
        }
    };
    (layers(x, a), layers(y, b))
}

/// Where a route ending at pad `pad` ends when a via of the pad's net is
/// in it already, and the copper layers (a bitmask) it may end on there:
/// the via joins the pad to every layer it's on, so the route reaches it
/// on any of them with no via of its own (where it would add a second via
/// beside the first, with a stub of track to the pad's middle). A via
/// whose copper covers the pad's middle is ended at there (with the layers
/// of every such via); else the one nearest the middle, at its own centre.
/// `None` when there's none.
pub(crate) fn pad_via(router: &Router, pad: usize) -> Option<(Pt, u32)> {
    let copper = router.copper();
    let site = &copper.pads[pad];
    let net = site.net?;
    let base = copper.track_base() + copper.tracks.len();
    let vias: Vec<_> = copper
        .vias
        .iter()
        .enumerate()
        .filter(|(v, via)| site.contains(via.at) && router.start_of(base + v).net == Some(net))
        .map(|(_, via)| via)
        .collect();
    let over = vias
        .iter()
        .filter(|via| via.at.distance(site.center) <= via.diameter / 2.0)
        .fold(0, |layers, via| layers | via.layers());
    if over != 0 {
        return Some((site.center, over));
    }
    vias.iter()
        .min_by(|a, b| {
            a.at.distance(site.center)
                .total_cmp(&b.at.distance(site.center))
        })
        .map(|via| (via.at, via.layers()))
}
