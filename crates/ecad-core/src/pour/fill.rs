//! Filling one pour: its area, less what other nets need room from, with
//! thermal spokes to its own pads and islands taken out.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;

use super::outlines::{
    capsule, circle, edge_strips, grown_rectangle, polygon, shape_area, shape_contains, spoke,
    Contour,
};
use super::{outline_of, Fill, SPOKE};
use crate::board::{Board, Zone};
use crate::board_copper::{BoardCopper, PadSite};
use crate::geometry::Pt;
use crate::rules::NetLimits;

/// Pieces of copper, each an outline then its holes.
type Shapes = Vec<Vec<Contour>>;

/// Fill `zone` (on net `net`) round `copper`, keeping clear of the pours
/// `above` it.
pub(super) fn fill_zone(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    zone: &Zone,
    net: Option<usize>,
    above: &[&Zone],
    teardrops: &[crate::teardrop::Teardrop],
) -> Fill {
    let nets = copper.net_of_group();
    let net_at = |i: usize| nets.get(&copper.group[i]).copied();
    let ours = |other: Option<usize>| net.is_some() && other == net;
    let gap_to = |other: Option<usize>| limits.gap_between(net, other).max(zone.gap.unwrap_or(0.0));
    let layer = zone.layer;

    // Where it may fill: its outline on the board, clear of the edge.
    let board_shape: Shapes = vec![vec![polygon(&board.outline)]];
    let area: Shapes = board_shape.overlay(
        &vec![polygon(outline_of(zone, board))],
        OverlayRule::Intersect,
        FillRule::NonZero,
    );
    let area: Shapes = area.overlay(
        &edge_strips(&board.outline, limits.fab.edge),
        OverlayRule::Difference,
        FillRule::NonZero,
    );

    // Room for everything not on its net (`others`), and round its own
    // pads (`rings`, which its spokes cross).
    let mut others: Vec<Contour> = Vec::new();
    let mut rings: Vec<Contour> = Vec::new();
    let mut own_pads: Vec<&PadSite> = Vec::new();
    for (p, pad) in copper.pads.iter().enumerate() {
        if pad.unplated {
            if let Some(drill) = pad.drill {
                others.push(circle(pad.hole, drill / 2.0 + gap_to(None)));
            }
            continue;
        }
        if !pad.has_layer(layer) {
            continue;
        }
        let other = net_at(p);
        let mut gap = gap_to(other);
        if pad.drill.is_some() {
            gap = gap.max(limits.fab.hole_track);
        }
        if ours(other) {
            rings.push(grown_pad(pad, gap));
            own_pads.push(pad);
        } else {
            others.push(grown_pad(pad, gap));
        }
    }
    let base = copper.track_base();
    for (t, track) in copper.tracks.iter().enumerate() {
        let other = net_at(base + t);
        if track.layer != layer || ours(other) {
            continue;
        }
        let radius = track.width / 2.0 + gap_to(other);
        for (a, b) in track.segments() {
            others.push(capsule(a, b, radius));
        }
    }
    let base = base + copper.tracks.len();
    for (v, via) in copper.vias.iter().enumerate() {
        let other = net_at(base + v);
        if ours(other) || !via.on(layer) {
            continue;
        }
        let gap = gap_to(other).max(limits.fab.via_gap);
        others.push(circle(via.at, via.diameter / 2.0 + gap));
    }
    // Other nets' teardrops, grown by the gap.
    for drop in teardrops {
        if drop.layer != layer || ours(drop.net) {
            continue;
        }
        let gap = gap_to(drop.net);
        others.push(polygon(&drop.outline));
        let n = drop.outline.len();
        for i in 0..n {
            others.push(capsule(drop.outline[i], drop.outline[(i + 1) % n], gap));
        }
    }
    // Keep-outs that keep pours out, on its layer.
    for keepout in &board.keepouts {
        if keepout.pours && keepout.is_area() && keepout.on(layer) {
            others.push(polygon(&keepout.outline));
        }
    }
    for higher in above {
        let outline = outline_of(higher, board);
        others.push(polygon(outline));
        others.extend(edge_strips(outline, gap_to(None)));
    }
    let keep_out: Vec<Contour> = others.iter().chain(&rings).cloned().collect();
    let mut filled: Shapes = area.overlay(&keep_out, OverlayRule::Difference, FillRule::NonZero);

    // Thermal spokes from its own pads out into the fill, kept clear of
    // everything else.
    if !own_pads.is_empty() {
        let width = zone.spoke.unwrap_or(SPOKE).max(limits.fab.track);
        let spokes: Vec<Contour> = own_pads
            .iter()
            .flat_map(|pad| spokes(pad, gap_to(net) + width, width))
            .collect();
        let spokes: Shapes =
            vec![spokes].overlay(&others, OverlayRule::Difference, FillRule::NonZero);
        let spokes: Shapes = spokes.overlay(&area, OverlayRule::Intersect, FillRule::NonZero);
        filled = filled.overlay(&spokes, OverlayRule::Union, FillRule::NonZero);
    }

    // Islands: pieces that reach none of its pads, tracks or vias.
    let mut islands = 0;
    if !zone.keep_islands && net.is_some() {
        let anchors = anchors(copper, &own_pads, net, &nets, layer);
        let before = filled.len();
        filled.retain(|shape| anchors.iter().any(|a| shape_contains(shape, *a)));
        islands = before - filled.len();
    }

    let area = filled.iter().map(|s| shape_area(s)).sum();
    Fill {
        zone: zone.id,
        layer,
        net,
        priority: 0,
        shapes: filled
            .into_iter()
            .map(|shape| {
                shape
                    .into_iter()
                    .map(|c| c.into_iter().map(|[x, y]| Pt::new(x, y)).collect())
                    .collect()
            })
            .collect(),
        islands,
        area,
    }
}

/// A pad grown by `gap`.
fn grown_pad(pad: &PadSite, gap: f64) -> Contour {
    match pad.corners {
        Some(corners) => grown_rectangle(corners, gap),
        None => circle(pad.center, pad.radius + gap),
    }
}

/// Four spokes from a pad's centre, along its own axes, reaching `beyond`
/// past its edge.
fn spokes(pad: &PadSite, beyond: f64, width: f64) -> Vec<Contour> {
    let (half_w, half_h) = match pad.corners {
        Some(_) => (pad.size.0 / 2.0, pad.size.1 / 2.0),
        None => (pad.radius, pad.radius),
    };
    let along = Pt::new(pad.rotation.cos(), pad.rotation.sin());
    let up = Pt::new(-along.y, along.x);
    [
        (along, half_w),
        (-along, half_w),
        (up, half_h),
        (-up, half_h),
    ]
    .into_iter()
    .map(|(direction, half)| spoke(pad.center, direction, half + beyond, width))
    .collect()
}

/// Points on the pour's net that a piece of fill must reach to stay: its
/// pads' centres (the spokes start there), and its tracks' and vias'
/// points on this layer.
fn anchors(
    copper: &BoardCopper,
    own_pads: &[&PadSite],
    net: Option<usize>,
    nets: &std::collections::HashMap<usize, usize>,
    layer: crate::board::CopperLayer,
) -> Vec<Pt> {
    let Some(net) = net else {
        return Vec::new();
    };
    let on_net = |i: usize| nets.get(&copper.group[i]) == Some(&net);
    let mut points: Vec<Pt> = own_pads.iter().map(|pad| pad.center).collect();
    let base = copper.track_base();
    for (t, track) in copper.tracks.iter().enumerate() {
        if track.layer == layer && on_net(base + t) {
            points.extend(track.points.iter().copied());
        }
    }
    let base = base + copper.tracks.len();
    for (v, via) in copper.vias.iter().enumerate() {
        if on_net(base + v) {
            points.push(via.at);
        }
    }
    points
}
