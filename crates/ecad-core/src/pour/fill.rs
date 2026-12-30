//! Filling one pour: its area, less what other nets need room from, with
//! thermal spokes to its own pads and islands taken out. Only copper that
//! reaches its area counts, and [`FillMemo`] keeps a pour's last fill while
//! that stays the same (a board being routed refills after each route). On a
//! board of many pours nearly all stay the same, so what's too far from one
//! is left out before its shape is made ([`Near`]). One filled again keeps
//! the parts of it nothing new is near ([`super::cutout`]).

use std::collections::HashMap;
use std::sync::Arc;

use i_overlay::core::overlay_rule::OverlayRule;
use uuid::Uuid;

use super::cutout::{capsule_cut, circle_cut, cut_out, less, rectangle_cut, steady_grid, Cut};
use super::outlines::{edge_strips, overlay, polygon, shape_area, shape_contains, spoke, Contour};
use super::{cutout, outline_of, Fill, SPOKE};
use crate::board::{Board, Zone};
use crate::board_copper::{BoardCopper, PadSite};
use crate::fast_hash::FastMap;
use crate::geometry::{Geometry, Pt};
use crate::pad_polygon::room_round;
use crate::rules::NetLimits;

/// Pieces of copper, each an outline then its holes.
type Shapes = Vec<Vec<Contour>>;

/// Fill `zone` (on net `net`) round `copper`, whose groups are on `nets`
/// ([`BoardCopper::net_of_group`]), keeping clear of the pours `above` it;
/// kept from `memo` when made from the same as last time.
#[allow(clippy::too_many_arguments)]
pub(super) fn fill_zone(
    board: &Board,
    copper: &BoardCopper,
    nets: &FastMap<usize, usize>,
    limits: &NetLimits,
    zone: &Zone,
    net: Option<usize>,
    above: &[&Zone],
    teardrops: &[crate::teardrop::Teardrop],
    mut memo: Option<&mut FillMemo>,
) -> Fill {
    let net_at = |i: usize| nets.get(&copper.group[i]).copied();
    let ours = |other: Option<usize>| net.is_some() && other == net;
    let gap_to = |other: Option<usize>| limits.gap_between(net, other).max(zone.gap.unwrap_or(0.0));
    // Its own clearance is in place of the nets' gaps, not of the pour's.
    let gap_to_pad = |pad: &PadSite, other: Option<usize>| {
        limits
            .gap_by_pad(net, other, pad.clearance)
            .max(zone.gap.unwrap_or(0.0))
    };
    let layer = zone.layer;

    let area = area_of(board, zone, limits.fab.edge, memo.as_deref_mut());
    // Only what reaches its area can take from it: the rest of the board's
    // copper on this layer is left out, so a pour costs what's near it.
    let reach = bounds(area.iter().flatten());
    let near = Near(reach);

    // Room for everything not on its net (`others`), and round its own
    // pads (`rings`, which its spokes cross).
    let mut others: Vec<Arc<Cut>> = Vec::new();
    let mut rings: Vec<Arc<Cut>> = Vec::new();
    let mut own_pads: Vec<&PadSite> = Vec::new();
    for (p, pad) in copper.pads.iter().enumerate() {
        if pad.unplated {
            if let Some(drill) = pad.drill {
                let gap = gap_to_pad(pad, None).max(limits.fab.bare_hole.unwrap_or(0.0));
                let grow = drill / 2.0 + gap;
                others.push(match pad.slot {
                    Some((a, b)) => capsule_cut(a, b, grow),
                    None => circle_cut(pad.hole, grow),
                });
            }
            continue;
        }
        if !pad.has_layer(layer) {
            continue;
        }
        let other = net_at(p);
        // Its own pads' holes may be as near as their rings let them.
        let hole = match pad.ring() {
            Some(ring) if !ours(other) => limits.fab.past_ring(ring),
            _ => 0.0,
        };
        // Round its own pads it's the pour's gap that a spoke crosses.
        let mut gap = if ours(other) {
            gap_to(other)
        } else {
            gap_to_pad(pad, other)
        };
        if !ours(other) && !near.pad(pad, gap.max(limits.fab.hole_track).max(hole)) {
            continue;
        }
        if pad.drill.is_some() {
            gap = gap.max(limits.fab.hole_track).max(hole);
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
            if near.line(a, b, radius) {
                others.push(capsule_cut(a, b, radius));
            }
        }
    }
    let base = base + copper.tracks.len();
    for (v, via) in copper.vias.iter().enumerate() {
        let other = net_at(base + v);
        if ours(other) || !via.on(layer) {
            continue;
        }
        let gap = gap_to(other).max(limits.fab.via_gap);
        let radius = via.diameter / 2.0 + gap.max(limits.fab.past_ring(via.ring()));
        if near.line(via.at, via.at, radius) {
            others.push(circle_cut(via.at, radius));
        }
    }
    // Other nets' teardrops, grown by the gap.
    for drop in teardrops {
        if drop.layer != layer || ours(drop.net) {
            continue;
        }
        let gap = gap_to(drop.net);
        others.push(Cut::new(polygon(&drop.outline)));
        let n = drop.outline.len();
        for i in 0..n {
            let (a, b) = (drop.outline[i], drop.outline[(i + 1) % n]);
            if near.line(a, b, gap) {
                others.push(capsule_cut(a, b, gap));
            }
        }
    }
    // Keep-outs that keep pours out, on its layer.
    for keepout in &board.keepouts {
        if keepout.pours && keepout.is_area() && keepout.on(layer) {
            others.push(Cut::new(polygon(&keepout.outline)));
        }
    }
    for higher in above {
        let (outline, gap) = (outline_of(higher, board), gap_to(None));
        if !near.outline(outline, gap) {
            continue;
        }
        others.extend(room_round(outline, gap).iter().cloned());
    }
    others.retain(|c| meets(c, reach));
    rings.retain(|c| meets(c, reach));
    // Thermal spokes from its own pads out into the fill.
    let width = zone.spoke.unwrap_or(SPOKE).max(limits.fab.track);
    let spoke_shapes: Vec<Contour> = own_pads
        .iter()
        .flat_map(|pad| spokes(pad, gap_to(net) + width, width))
        .collect();
    let anchors = if !zone.keep_islands && net.is_some() {
        Some(anchors(copper, &own_pads, net, nets, layer))
    } else {
        None
    };
    // The same inputs fill the same: the last fill, when nothing near the
    // pour has changed since.
    let inputs = Inputs {
        layer,
        net,
        area,
        others,
        rings,
        spokes: spoke_shapes,
        anchors,
    };
    if let Some((was, fill)) = memo.as_deref().and_then(|m| m.fills.get(&zone.id)) {
        if *was == inputs {
            return fill.clone();
        }
    }
    let fill = fill_from(zone, &inputs);
    if let Some(memo) = memo {
        memo.fills.insert(zone.id, (inputs, fill.clone()));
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
    /// What it and its spokes keep clear of: other nets' copper and the
    /// pours above.
    others: Vec<Arc<Cut>>,
    /// The room round its own pads, but for the spokes.
    rings: Vec<Arc<Cut>>,
    spokes: Vec<Contour>,
    /// What a piece must reach to stay; `None` when islands are kept.
    anchors: Option<Vec<Pt>>,
}

/// The last fill of each pour and what it was made from, kept across
/// refills of a board being routed: a route put changes the fills of the
/// pours it comes near, and only those are filled again.
#[derive(Default)]
pub struct FillMemo {
    fills: HashMap<Uuid, (Inputs, Fill)>,
    /// Where each may fill, and what that was worked out from.
    areas: HashMap<Uuid, (AreaOf, Shapes)>,
}

/// What a pour's area is worked out from: its outline, the board's, and how
/// far it keeps from the edge.
type AreaOf = (Vec<Pt>, Vec<Pt>, f64);

/// Where `zone` may fill: its outline on the board, `edge` clear of the
/// board's edge; kept from `memo` while those stay the same.
fn area_of(board: &Board, zone: &Zone, edge: f64, memo: Option<&mut FillMemo>) -> Shapes {
    let outline = outline_of(zone, board);
    if let Some((of, area)) = memo.as_deref().and_then(|m| m.areas.get(&zone.id)) {
        if of.0 == outline && of.1 == board.outline && of.2 == edge {
            return area.clone();
        }
    }
    let board_shape: Shapes = vec![vec![polygon(&board.outline)]];
    let area: Shapes = overlay(
        &board_shape,
        &vec![polygon(outline)],
        OverlayRule::Intersect,
    );
    let area: Shapes = overlay(
        &area,
        &edge_strips(&board.outline, edge),
        OverlayRule::Difference,
    );
    if let Some(memo) = memo {
        let of = (outline.to_vec(), board.outline.clone(), edge);
        memo.areas.insert(zone.id, (of, area.clone()));
    }
    area
}

/// Tells copper too far from a pour to matter before its shape is made, by
/// the box round where the pour may fill. It lets a little too much by,
/// never too little: [`meets`] then goes by the shapes themselves.
struct Near(Option<[f64; 4]>);

impl Near {
    /// Whether copper within `by` of `points` may reach the pour.
    fn points(&self, points: impl Iterator<Item = Pt>, by: f64) -> bool {
        // Round shapes are drawn a little outside, and square corners reach
        // past `by` by √2.
        let by = by * 1.5 + 1e-6;
        let (Some([a, b, c, d]), Some([x0, y0, x1, y1])) = (self.0, box_round(points)) else {
            return false;
        };
        x0 - by <= c && x1 + by >= a && y0 - by <= d && y1 + by >= b
    }

    fn line(&self, a: Pt, b: Pt, by: f64) -> bool {
        self.points([a, b].into_iter(), by)
    }

    fn outline(&self, outline: &[Pt], by: f64) -> bool {
        self.points(outline.iter().copied(), by)
    }

    fn pad(&self, pad: &PadSite, by: f64) -> bool {
        match pad.corners {
            Some(_) if !pad.polygon.is_empty() => self.outline(&pad.polygon, by),
            Some(corners) => self.outline(&corners, by),
            None => self.line(pad.center, pad.center, pad.radius + by),
        }
    }
}

/// `zone` filled from `inputs`.
fn fill_from(zone: &Zone, inputs: &Inputs) -> Fill {
    let Inputs {
        layer,
        net,
        area,
        others,
        rings,
        spokes,
        anchors,
    } = inputs;
    let area: Vec<Contour> = area.concat();
    let cuts = others.iter().chain(rings).map(|cut| cut.bounds());
    let grid = steady_grid(area.iter().chain(spokes).map(cutout::bounds).chain(cuts));
    // Its rings are cut out but where a spoke crosses them, and the rest
    // wherever it is, spoke or not. The rings and spokes stay as they are
    // while a board is routed.
    let mut clip = others.clone();
    let rings: Vec<Contour> = rings.iter().map(|ring| ring.contour().clone()).collect();
    clip.extend(less(grid.clone(), &rings, spokes).into_iter().map(Cut::new));
    let mut filled: Shapes = cut_out(grid, &area, &clip);

    // Islands: pieces that reach none of its pads, tracks or vias.
    let mut islands = 0;
    if let Some(anchors) = anchors {
        let before = filled.len();
        filled.retain(|shape| anchors.iter().any(|a| reaches(shape, *a)));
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

/// Whether a piece of fill reaches `p`: it's in it, or on its edge, where
/// which side it falls is down to rounding.
fn reaches(shape: &[Contour], p: Pt) -> bool {
    /// A few steps of the grid fills are worked out on, millimetres.
    const ON: f64 = 1e-6;
    let on_edge = |c: &Contour| {
        let point = |i: usize| Pt::new(c[i % c.len()][0], c[i % c.len()][1]);
        (0..c.len()).any(|i| Geometry::distance_to_segment(p, point(i), point(i + 1)) < ON)
    };
    shape_contains(shape, p) || shape.iter().any(on_edge)
}

/// The box round `contours`, as (least x, least y, most x, most y); `None`
/// round nothing.
fn bounds<'a>(contours: impl Iterator<Item = &'a Contour>) -> Option<[f64; 4]> {
    box_round(contours.flatten().map(|&[x, y]| Pt::new(x, y)))
}

/// [`bounds`], round points.
fn box_round(points: impl Iterator<Item = Pt>) -> Option<[f64; 4]> {
    points.fold(None, |b, Pt { x, y }| {
        Some(match b {
            None => [x, y, x, y],
            Some([a, b, c, d]) => [a.min(x), b.min(y), c.max(x), d.max(y)],
        })
    })
}

/// Whether `contour`'s box meets `reach` (none meets nothing).
fn meets(cut: &Cut, reach: Option<[f64; 4]>) -> bool {
    let [x0, y0, x1, y1] = cut.bounds();
    reach.is_some_and(|[a, b, c, d]| x0 <= c && x1 >= a && y0 <= d && y1 >= b)
}

/// A pad grown by `gap`, as outlines that add up to it.
fn grown_pad(pad: &PadSite, gap: f64) -> Vec<Arc<Cut>> {
    match pad.corners {
        Some(_) if !pad.polygon.is_empty() => room_round(&pad.polygon, gap).to_vec(),
        Some(corners) => vec![rectangle_cut(corners, gap)],
        None => vec![circle_cut(pad.center, pad.radius + gap)],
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
    nets: &FastMap<usize, usize>,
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
