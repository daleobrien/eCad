//! Filling one pour: its area, less what other nets need room from, with
//! thermal spokes to its own pads and islands taken out. It's cut back
//! further than that by the radius its corners are rounded to, then grown
//! again ([`super::rounding`]), and once more by less where its thin necks
//! may matter ([`super::necks`]).
//!
//! Only copper that reaches its area counts, and [`FillMemo`] keeps a pour's
//! last fill while that stays the same (a board being routed refills after
//! each route). On a board of many pours nearly all stay the same, so what's
//! too far from one is left out before its shape is made ([`Near`]). One
//! filled again keeps the parts of it nothing new is near
//! ([`crate::cutout`]).

use std::collections::HashMap;
use std::sync::Arc;

use i_overlay::core::overlay_rule::OverlayRule;
use uuid::Uuid;

use super::dead::{anchors, Anchor};
use super::necks::{with_necks, INTO};
use super::smooth::{smoothed, SMOOTH};
use super::{rounding, unite, Fill, SPOKE};
use crate::board::{outline_of, Board, Zone};
use crate::board_copper::{BoardCopper, PadSite};
use crate::cutout::{
    capsule_cut, circle_cut, cut_out, edge_cuts, fine_circle_cut, less, rounded_cut, steady_grid,
    Cut, Grid,
};
use crate::fast_hash::FastMap;
use crate::geometry::Pt;
use crate::outlines::{edge_strips, overlay, piece_area, polygon, ring_holds, spoke, Contour};
use crate::pad_polygon::{edge_distance, room_round};
use crate::rules::NetLimits;

/// Pieces of copper, each an outline then its holes.
type Shapes = Vec<Vec<Contour>>;

/// Fill `zone` (on net `net`) round `copper`, whose groups are on `nets`
/// ([`BoardCopper::net_of_group`]), keeping clear of the pours `above` it;
/// kept from `memo` when made from the same as last time. `smooth` for its
/// edges to be ([`super::smooth`]).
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
    memo: Option<&mut FillMemo>,
    smooth: bool,
) -> Fill {
    let around = Around {
        board,
        copper,
        nets,
        limits,
        zone,
        net,
        above,
        teardrops,
        smooth,
    };
    let neck = narrowest(zone, limits);
    let (wide, thin) = rounding::radii(neck, spoke_width(zone, limits));
    let mut none = FillMemo::default();
    let memo = memo.unwrap_or(&mut none);
    // The same inputs fill the same: the last fill, when nothing near the
    // pour has changed since.
    let inputs = around.cut_back(thin - INTO, thin, memo);
    if let Some((was, fill)) = memo.fills.get(&zone.id) {
        if *was == inputs {
            return fill.clone();
        }
    }
    let fill = fill_from(zone, &around.cut_back(wide, wide, memo), &inputs, smooth);
    memo.fills.insert(zone.id, (inputs, fill.clone()));
    fill
}

/// The thinnest neck `zone` may have: its own, or the fab's narrowest track.
fn narrowest(zone: &Zone, limits: &NetLimits) -> f64 {
    zone.neck.unwrap_or(0.0).max(limits.fab.track)
}

/// How wide `zone`'s spokes are: no thinner than its necks may be, or they'd
/// be taken out with them.
fn spoke_width(zone: &Zone, limits: &NetLimits) -> f64 {
    zone.spoke.unwrap_or(SPOKE).max(narrowest(zone, limits))
}

/// What a pour is filled round, as [`fill_zone`] is given it.
struct Around<'a> {
    board: &'a Board,
    copper: &'a BoardCopper,
    nets: &'a FastMap<usize, usize>,
    limits: &'a NetLimits,
    zone: &'a Zone,
    net: Option<usize>,
    above: &'a [&'a Zone],
    teardrops: &'a [crate::teardrop::Teardrop],
    /// To look at, so what's round is drawn finely: routing does without.
    smooth: bool,
}

impl Around<'_> {
    /// What the pour is filled from, cut back `round` further than the gaps it
    /// keeps, to be grown again by `grow` ([`super::rounding`]).
    fn cut_back(&self, grow: f64, round: f64, memo: &mut FillMemo) -> Inputs {
        let Self {
            board,
            copper,
            nets,
            limits,
            zone,
            net,
            above,
            teardrops,
            smooth,
        } = *self;
        let round_cut = if smooth { fine_circle_cut } else { circle_cut };
        let net_at = |i: usize| nets.get(&copper.group[i]).copied();
        let ours = |other: Option<usize>| net.is_some() && other == net;
        let gap_to =
            |other: Option<usize>| limits.gap_between(net, other).max(zone.gap.unwrap_or(0.0));
        // Its own clearance is in place of the nets' gaps, not of the pour's.
        let gap_to_pad = |pad: &PadSite, other: Option<usize>| {
            limits
                .gap_by_pad(net, other, pad.clearance)
                .max(zone.gap.unwrap_or(0.0))
        };
        let layer = zone.layer;

        let width = spoke_width(zone, limits);

        let area = area_of(board, zone, limits.fab.edge, round, memo);
        // Only what reaches its area can take from it: the rest of the board's
        // copper on this layer is left out, so a pour costs what's near it.
        let reach = bounds(area.iter().flatten());
        let near = Near(reach);

        // Room for everything not on its net (`others`), and round its own
        // pads (`rings`, which its spokes cross).
        let mut others: Vec<Arc<Cut>> = Vec::new();
        let mut rings: Vec<Arc<Cut>> = Vec::new();
        let mut own_pads: Vec<(usize, &PadSite)> = Vec::new();
        for (p, pad) in copper.pads.iter().enumerate() {
            if pad.unplated {
                if let Some(drill) = pad.drill {
                    let gap = gap_to_pad(pad, None).max(limits.fab.bare_hole.unwrap_or(0.0));
                    let grow = drill / 2.0 + gap + round;
                    others.push(match pad.slot {
                        Some((a, b)) => capsule_cut(a, b, grow),
                        None => round_cut(pad.hole, grow),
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
            if !ours(other) && !near.pad(pad, gap.max(limits.fab.hole_track).max(hole) + round) {
                continue;
            }
            if pad.drill.is_some() {
                gap = gap.max(limits.fab.hole_track).max(hole);
            }
            if ours(other) {
                rings.extend(grown_pad(pad, gap + round, round_cut));
                own_pads.push((p, pad));
            } else {
                others.extend(grown_pad(pad, gap + round, round_cut));
            }
        }
        let base = copper.track_base();
        for (t, track) in copper.tracks.iter().enumerate() {
            let other = net_at(base + t);
            if track.layer != layer || ours(other) {
                continue;
            }
            let radius = track.width / 2.0 + gap_to(other) + round;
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
            let radius = via.diameter / 2.0 + gap.max(limits.fab.past_ring(via.ring())) + round;
            if near.line(via.at, via.at, radius) {
                others.push(round_cut(via.at, radius));
            }
        }
        // Other nets' teardrops, grown by the gap.
        for drop in teardrops {
            if drop.layer != layer || ours(drop.net) {
                continue;
            }
            let gap = gap_to(drop.net) + round;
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
                others.extend(edge_cuts(&keepout.outline, round));
            }
        }
        for higher in above {
            let (outline, gap) = (outline_of(higher, board), gap_to(None) + round);
            if !near.outline(outline, gap) {
                continue;
            }
            others.extend(room_round(outline, gap).iter().cloned());
        }
        others.retain(|c| meets(c, reach));
        rings.retain(|c| meets(c, reach));
        // Thermal spokes from its own pads out into the fill.
        let spoke_shape = SpokeShape {
            gap: gap_to(net),
            width,
            round,
            outline: (zone.outline.len() >= 3).then_some(&zone.outline),
        };
        let spoke_shapes: Vec<Spoke> = own_pads
            .iter()
            .flat_map(|(_, pad)| spokes(pad, &spoke_shape))
            .collect();
        let near = net.map_or_else(Vec::new, |net| {
            anchors(copper, own_pads.iter().copied(), net, nets, layer)
        });
        let anchors = (net.is_some() && !zone.keep_islands).then(|| near.clone());
        Inputs {
            layer,
            net,
            grow,
            area,
            others,
            rings,
            spokes: spoke_shapes,
            near,
            anchors,
        }
    }
}

/// What a pour's fill is made from, so a fill can be kept while they stay
/// the same.
#[derive(PartialEq)]
struct Inputs {
    layer: crate::board::CopperLayer,
    net: Option<usize>,
    /// How far it's grown once it's cut.
    grow: f64,
    /// Where it may fill.
    area: Shapes,
    /// What it and its spokes keep clear of: other nets' copper and the
    /// pours above.
    others: Vec<Arc<Cut>>,
    /// The room round its own pads, but for the spokes.
    rings: Vec<Arc<Cut>>,
    spokes: Vec<Spoke>,
    /// The copper on its net.
    near: Vec<Anchor>,
    /// What a piece must reach to stay; `None` when islands are kept.
    anchors: Option<Vec<Anchor>>,
}

/// The last fill of each pour and what it was made from, kept across
/// refills of a board being routed: a route put changes the fills of the
/// pours it comes near, and only those are filled again.
#[derive(Default)]
pub struct FillMemo {
    fills: HashMap<Uuid, (Inputs, Fill)>,
    /// Where each may fill, cut back by so much (as bits), and what that was
    /// worked out from.
    areas: HashMap<(Uuid, u64), (AreaOf, Shapes)>,
}

/// What a pour's area is worked out from: its outline, the board's, and how
/// far it keeps from the board's edge and from its own.
type AreaOf = (Vec<Pt>, crate::board_shape::BoardShape, [f64; 2]);

/// Where `zone` may fill: its outline on the board, `edge` clear of the
/// board's edge, and cut back by `round` from both; kept from `memo` while
/// those stay the same.
fn area_of(board: &Board, zone: &Zone, edge: f64, round: f64, memo: &mut FillMemo) -> Shapes {
    let outline = outline_of(zone, board);
    if let Some((of, area)) = memo.areas.get(&(zone.id, round.to_bits())) {
        if of.0 == outline && of.1 == board.area() && of.2 == [edge, round] {
            return area.clone();
        }
    }
    let board_shape: Shapes = vec![vec![polygon(&board.outline)]];
    let area: Shapes = overlay(
        &board_shape,
        &vec![polygon(outline)],
        OverlayRule::Intersect,
    );
    let shape = board.area();
    let mut strips: Vec<Contour> = shape
        .rings()
        .flat_map(|ring| edge_strips(ring, edge + round))
        .collect();
    strips.extend(shape.holes.iter().map(|hole| polygon(hole)));
    if !zone.outline.is_empty() {
        strips.extend(edge_strips(outline, round));
    }
    let area: Shapes = overlay(&area, &strips, OverlayRule::Difference);
    let of = (outline.to_vec(), shape, [edge, round]);
    memo.areas
        .insert((zone.id, round.to_bits()), (of, area.clone()));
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

/// `zone` filled from `wide`, what it's cut from for its corners to be
/// rounded, with the necks that matter from `thin`, for all the fab can make.
fn fill_from(zone: &Zone, wide: &Inputs, thin: &Inputs, smooth: bool) -> Fill {
    // Room for all of it to grow, and to be added up.
    let more = wide.grow.max(SMOOTH) + INTO + unite::ROUND;
    let area = wide.area.iter().chain(&thin.area).flatten();
    let spokes = wide.spokes.iter().chain(&thin.spokes).map(|s| &s.contour);
    let cuts = [wide, thin].into_iter().flat_map(|inputs| {
        let cuts = inputs.others.iter().chain(&inputs.rings);
        cuts.map(|cut| cut.bounds())
    });
    let boxes = area.chain(spokes).map(crate::cutout::bounds).chain(cuts);
    let grid = steady_grid(boxes.map(|b| rounding::wider(b, more)));
    let blocked = blocked(wide, thin);
    let filled = |inputs: &Inputs| cut_from(grid.clone(), inputs, &blocked);
    let (filled, islands) = with_necks(grid.clone(), filled(wide), thin.anchors.as_deref(), || {
        // With as wide a neck asked for as looks well, there are none between.
        if thin.grow + INTO < wide.grow {
            filled(thin)
        } else {
            Shapes::new()
        }
    });

    let filled = if smooth {
        smoothed(grid, filled, &thin.near)
    } else {
        filled
    };
    let shapes: Vec<Vec<Vec<Pt>>> = filled
        .into_iter()
        .map(|shape| {
            let contours = shape.into_iter();
            contours
                .map(|c| c.into_iter().map(|[x, y]| Pt::new(x, y)).collect())
                .collect()
        })
        .collect();
    let area = shapes.iter().map(|s| piece_area(s)).sum();
    Fill {
        zone: zone.id,
        layer: thin.layer,
        net: thin.net,
        priority: 0,
        shapes,
        islands,
        area,
    }
}

/// Which spokes have nothing to join where they come out, and would only stick
/// out of their pads. Where there's only room for a neck, or another pad's own
/// spokes, one does if its pad has no better.
fn blocked(wide: &Inputs, thin: &Inputs) -> Vec<bool> {
    let clear = |cuts: &[Arc<Cut>], p: Pt| !cuts.iter().any(|cut| cut.holds(p));
    // Copper covers a point if there's room for its rounding anywhere so near.
    let around = |p: Pt| {
        let ring = (0..12).map(move |i| {
            let angle = std::f64::consts::TAU * f64::from(i) / 12.0;
            p + Pt::new(angle.cos(), angle.sin()) * (0.95 * wide.grow)
        });
        std::iter::once(p).chain(ring)
    };
    let pads = wide.spokes.chunks(4).zip(thin.spokes.chunks(4));
    pads.flat_map(|(wide_spokes, thin_spokes)| {
        let well: Vec<bool> = wide_spokes
            .iter()
            .map(|s| around(s.out).any(|p| clear(&wide.others, p) && clear(&wide.rings, p)))
            .collect();
        let any = well.contains(&true);
        well.into_iter()
            .zip(thin_spokes)
            .map(|(well, s)| !(well || !any && clear(&thin.others, s.out)))
            .collect::<Vec<bool>>()
    })
    .collect()
}

/// What's left of a pour cut from `inputs`, grown back, without the spokes
/// that are `blocked`.
fn cut_from(grid: Grid, inputs: &Inputs, blocked: &[bool]) -> Shapes {
    let spokes: Vec<Contour> = (inputs.spokes.iter().zip(blocked))
        .filter(|(_, blocked)| !**blocked)
        .map(|(s, _)| s.contour.clone())
        .collect();
    let area: Vec<Contour> = inputs.area.concat();
    // Its rings are cut out but where a spoke crosses them, and the rest
    // wherever it is, spoke or not. The rings and spokes stay as they are
    // while a board is routed.
    let mut clip = inputs.others.clone();
    let rings: Vec<Contour> = (inputs.rings.iter())
        .map(|ring| ring.contour().clone())
        .collect();
    clip.extend(
        less(grid.clone(), &rings, &spokes)
            .into_iter()
            .map(Cut::new),
    );
    let mut left = cut_out(grid.clone(), &area, &clip);
    for _ in 0..2 {
        let apart = rounding::pinches(&left, inputs.grow);
        if apart.is_empty() {
            break;
        }
        clip.extend(
            apart
                .into_iter()
                .map(|p| circle_cut(p, inputs.grow + rounding::PULL)),
        );
        left = cut_out(grid.clone(), &area, &clip);
    }
    rounding::grown_back(grid, left, inputs.grow)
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

/// A pad grown by `gap`, as outlines that add up to it, a round one drawn by
/// `round_cut`.
fn grown_pad(pad: &PadSite, gap: f64, round_cut: fn(Pt, f64) -> Arc<Cut>) -> Vec<Arc<Cut>> {
    match pad.corners {
        Some(_) if !pad.polygon.is_empty() => room_round(&pad.polygon, gap).to_vec(),
        Some(corners) => vec![rounded_cut(corners, gap)],
        None => vec![round_cut(pad.center, pad.radius + gap)],
    }
}

/// How far past the room round its pad a spoke is asked for, millimetres:
/// more than round shapes are drawn outside by.
const PAST: f64 = 0.02;

/// A thermal spoke.
#[derive(PartialEq)]
struct Spoke {
    contour: Contour,
    /// Where it comes out of the room round its pad.
    out: Pt,
}

/// How a pour's spokes are made.
struct SpokeShape<'a> {
    /// The room round its pads that they cross.
    gap: f64,
    width: f64,
    /// How much narrower they're drawn on each side, to be grown back.
    round: f64,
    /// The pour's own outline, if it has one.
    outline: Option<&'a [Pt]>,
}

/// Four spokes from a pad's centre, along its own axes, reaching a spoke's
/// width into the fill.
fn spokes(pad: &PadSite, of: &SpokeShape) -> Vec<Spoke> {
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
    .map(|(way, half)| {
        let out = reach(way, half) + of.gap;
        let from = pad.center + aside(pad.center + way * out, way, of);
        Spoke {
            contour: spoke(from, way, out + of.width, of.width - 2.0 * of.round),
            out: from + way * (out + of.round + PAST),
        }
    })
    .collect()
}

/// How far to the side a spoke going `way` moves to be whole where it meets
/// the fill at `end`: a pour drawn from a pad's middle has its edge along a
/// spoke, which would leave half of it.
fn aside(end: Pt, way: Pt, of: &SpokeShape) -> Pt {
    let Some(outline) = of.outline else {
        return Pt::ORIGIN;
    };
    let half = of.width / 2.0;
    let whole = |by: &Pt| {
        let at = end + *by;
        ring_holds(outline, at) && edge_distance(outline, at) > half - 1e-6
    };
    let left = Pt::new(-way.y, way.x) * half;
    [Pt::ORIGIN, left, -left]
        .into_iter()
        .find(whole)
        .unwrap_or(Pt::ORIGIN)
}
