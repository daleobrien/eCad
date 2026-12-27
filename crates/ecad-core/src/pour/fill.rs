//! Filling one pour: its area, less what other nets need room from, with
//! thermal spokes to its own pads and islands taken out. Only copper that
//! reaches its area counts, and [`FillMemo`] keeps a pour's last fill while
//! that stays the same (a board being routed refills after each route).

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
/// `above` it; kept from `memo` when made from the same as last time.
#[allow(clippy::too_many_arguments)]
pub(super) fn fill_zone(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    zone: &Zone,
    net: Option<usize>,
    above: &[&Zone],
    teardrops: &[crate::teardrop::Teardrop],
    memo: Option<&mut FillMemo>,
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
            rings.extend(grown_pad(pad, gap));
            own_pads.push(pad);
        } else {
            others.extend(grown_pad(pad, gap));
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
    // Only what reaches its area can take from it: the rest of the board's
    // copper on this layer is left out, so a pour costs what's near it.
    let reach = bounds(area.iter().flatten());
    others.retain(|c| meets(c, reach));
    rings.retain(|c| meets(c, reach));
    let keep_out: Vec<Contour> = others.iter().chain(&rings).cloned().collect();
    // Thermal spokes from its own pads out into the fill.
    let width = zone.spoke.unwrap_or(SPOKE).max(limits.fab.track);
    let spoke_shapes: Vec<Contour> = own_pads
        .iter()
        .flat_map(|pad| spokes(pad, gap_to(net) + width, width))
        .collect();
    let anchors = if !zone.keep_islands && net.is_some() {
        Some(anchors(copper, &own_pads, net, &nets, layer))
    } else {
        None
    };
    // The same inputs fill the same: the last fill, when nothing near the
    // pour has changed since.
    let inputs = Inputs {
        layer,
        net,
        area: area.clone(),
        keep_out,
        others,
        spokes: spoke_shapes,
        anchors,
    };
    if let Some((was, fill)) = memo.as_deref().and_then(|m| m.0.get(&zone.id)) {
        if *was == inputs {
            return fill.clone();
        }
    }
    let fill = fill_from(zone, &inputs);
    if let Some(memo) = memo {
        memo.0.insert(zone.id, (inputs, fill.clone()));
    }
    fill
}

/// What a pour's fill is made from, so a fill can be kept while they stay
/// the same.
#[derive(PartialEq)]
struct Inputs {
    layer: crate::board::CopperLayer,
    net: Option<usize>,
    /// Where it may fill.
    area: Shapes,
    /// What it keeps clear of, its own pads' rings with the rest.
    keep_out: Vec<Contour>,
    /// What its spokes keep clear of: other nets' copper and the pours above.
    others: Vec<Contour>,
    spokes: Vec<Contour>,
    /// What a piece must reach to stay; `None` when islands are kept.
    anchors: Option<Vec<Pt>>,
}

/// The last fill of each pour and what it was made from, kept across
/// refills of a board being routed: a route put changes the fills of the
/// pours it comes near, and only those are filled again.
#[derive(Default)]
pub struct FillMemo(std::collections::HashMap<uuid::Uuid, (Inputs, Fill)>);

/// `zone` filled from `inputs`.
fn fill_from(zone: &Zone, inputs: &Inputs) -> Fill {
    let Inputs {
        layer,
        net,
        area,
        keep_out,
        others,
        spokes,
        anchors,
    } = inputs;
    let mut filled: Shapes = area.overlay(keep_out, OverlayRule::Difference, FillRule::NonZero);
    // The spokes, kept clear of everything else.
    if !spokes.is_empty() {
        let spokes: Shapes =
            vec![spokes.clone()].overlay(others, OverlayRule::Difference, FillRule::NonZero);
        let spokes: Shapes = spokes.overlay(area, OverlayRule::Intersect, FillRule::NonZero);
        filled = filled.overlay(&spokes, OverlayRule::Union, FillRule::NonZero);
    }

    // Islands: pieces that reach none of its pads, tracks or vias.
    let mut islands = 0;
    if let Some(anchors) = anchors {
        let before = filled.len();
        filled.retain(|shape| anchors.iter().any(|a| shape_contains(shape, *a)));
        islands = before - filled.len();
    }

    let area = filled.iter().map(|s| shape_area(s)).sum();
    Fill {
        zone: zone.id,
        layer: *layer,
        net: *net,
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

/// The box round `contours`, as (least x, least y, most x, most y); `None`
/// round nothing.
fn bounds<'a>(contours: impl Iterator<Item = &'a Contour>) -> Option<[f64; 4]> {
    contours.flatten().fold(None, |b, &[x, y]| {
        Some(match b {
            None => [x, y, x, y],
            Some([a, b, c, d]) => [a.min(x), b.min(y), c.max(x), d.max(y)],
        })
    })
}

/// Whether `contour`'s box meets `reach` (none meets nothing).
fn meets(contour: &Contour, reach: Option<[f64; 4]>) -> bool {
    match (reach, bounds(std::iter::once(contour))) {
        (Some([a, b, c, d]), Some([x0, y0, x1, y1])) => x0 <= c && x1 >= a && y0 <= d && y1 >= b,
        _ => false,
    }
}

/// A pad grown by `gap`, as outlines that add up to it.
fn grown_pad(pad: &PadSite, gap: f64) -> Vec<Contour> {
    match pad.corners {
        Some(_) if !pad.polygon.is_empty() => {
            let mut out = edge_strips(&pad.polygon, gap);
            out.push(polygon(&pad.polygon));
            out
        }
        Some(corners) => vec![grown_rectangle(corners, gap)],
        None => vec![circle(pad.center, pad.radius + gap)],
    }
}

/// Four spokes from a pad's centre, along its own axes, reaching `beyond`
/// past its edge.
fn spokes(pad: &PadSite, beyond: f64, width: f64) -> Vec<Contour> {
    let along = Pt::new(pad.rotation.cos(), pad.rotation.sin());
    let up = Pt::new(-along.y, along.x);
    // How far its copper goes from its centre that way.
    let reach = |direction: Pt, half: f64| {
        let far = |p: &Pt| (*p - pad.center).dot(direction);
        match pad.corners {
            Some(_) if !pad.polygon.is_empty() => pad.polygon.iter().map(far).fold(0.0, f64::max),
            Some(_) => half,
            None => pad.radius,
        }
    };
    let (half_w, half_h) = (pad.size.0 / 2.0, pad.size.1 / 2.0);
    [
        (along, half_w),
        (-along, half_w),
        (up, half_h),
        (-up, half_h),
    ]
    .into_iter()
    .map(|(way, half)| spoke(pad.center, way, reach(way, half) + beyond, width))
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
