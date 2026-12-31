//! Manufacturing checks (P9, DFM): things a fab can make, but badly, judged
//! by the board's fab profile ([`crate::rules::FabLimits`]). Each is a
//! warning in Design Check:
//!
//! - **Acid trap:** a track meeting another, or a pad or via, on one layer at
//!   less than a right angle, at its end or part way along. Etchant pools in the
//!   narrow wedge and eats it away. One under another pad or via, or filled by a
//!   teardrop or a pour, is no gap.
//! - **Sliver:** a piece of a pour thinner than the fab's narrowest track
//!   (judged by twice its area over its perimeter, its width when long and
//!   thin): it may peel off or not etch at all.
//! - **Silkscreen on a pad:** a footprint's silkscreen line over another
//!   part's pad on its face, or the user's own text over any pad: it isn't
//!   printed there, so some goes missing. A footprint's own pads are left out:
//!   its drawing is always cut round them, and moving the part changes nothing.
//! - **Copper near the edge:** a track, pad or via closer to the board's
//!   outline than the fab's edge clearance: routing the edge can cut it.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::board::Board;
use crate::board_copper::{BoardCopper, PadSite, Problem};
use crate::checks::Rule;
use crate::footprint::{Footprint, FootprintLayer};
use crate::geometry::{polygon_contains, Geometry, Pt};
use crate::gerber::styled_polylines;
use crate::pour::Fill;
use crate::teardrop::Teardrop;
use crate::wedge::{wedges, Kind, Wedge};

/// The board's manufacturing problems, with its teardrops (`drops`).
pub fn problems(
    board: &Board,
    copper: &BoardCopper,
    footprints: &HashMap<String, Footprint>,
    drops: &[Teardrop],
    fills: Option<&[Fill]>,
) -> Vec<Problem> {
    let limits = board.limits();
    let mut out = acid_traps(copper, drops, fills.unwrap_or_default());
    out.extend(near_edge(board, copper, limits.edge));
    out.extend(silk_on_pads(board, copper, footprints));
    out.extend(text_on_pads(board, copper));
    if let Some(fills) = fills {
        out.extend(slivers(fills, limits.track));
    }
    out
}

/// A layer as a number, top first.
fn rank(layer: crate::board::CopperLayer) -> u8 {
    use crate::board::CopperLayer;
    match layer {
        CopperLayer::Top => 0,
        CopperLayer::Inner(n) => n.saturating_add(1),
        CopperLayer::Bottom => u8::MAX,
    }
}

/// A point rounded to a micron, which a problem is known by.
fn spot(p: Pt) -> (i64, i64) {
    ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64)
}

/// The wedges between tracks, or a track and a pad or via, that nothing
/// covers: no other pad or via, teardrop or pour of their net's. The sharpest
/// at each joint of tracks, and at each pad and via on a layer.
fn acid_traps(copper: &BoardCopper, drops: &[Teardrop], fills: &[Fill]) -> Vec<Problem> {
    let nets = copper.net_of_group();
    // By layer and what it's known by.
    let mut worst: BTreeMap<(u8, String), (Pt, String, Wedge)> = BTreeMap::new();
    for wedge in wedges(copper, Vec::new()) {
        let net = nets.get(&wedge.group).copied();
        let filled = drops.iter().any(|drop| {
            drop.layer == wedge.layer
                && drop.net == net
                && polygon_contains(&drop.outline, wedge.mouth)
        }) || fills.iter().any(|fill| {
            // In its outline and none of its holes.
            let inside = |piece: &Vec<Vec<Pt>>| {
                piece
                    .iter()
                    .filter(|c| polygon_contains(c, wedge.mouth))
                    .count()
                    % 2
                    == 1
            };
            net.is_some()
                && fill.layer == wedge.layer
                && fill.net == net
                && fill.shapes.iter().any(inside)
        });
        if filled {
            continue;
        }
        let layer = wedge.layer.title().to_lowercase();
        let known = |p: Pt| {
            let (x, y) = spot(p);
            format!("{x}:{y}")
        };
        let [a, b] = wedge.kinds();
        let (at, about, met) = match (a, b) {
            (Kind::Pad(p), _) | (_, Kind::Pad(p)) => {
                let pad = &copper.pads[p];
                (
                    wedge.tip,
                    format!("pad:{}:{}", pad.placement, pad.index),
                    format!(
                        "A track on the {layer} layer meets {} pad {}",
                        pad.reference, pad.number
                    ),
                )
            }
            (Kind::Via(v), _) | (_, Kind::Via(v)) => (
                wedge.tip,
                format!("via:{}", known(copper.vias[v].at)),
                format!("A track on the {layer} layer meets a via"),
            ),
            _ => {
                let at = wedge.joint();
                (at, known(at), format!("Tracks on the {layer} layer meet"))
            }
        };
        match worst.entry((rank(wedge.layer), about)) {
            Entry::Vacant(free) => {
                free.insert((at, met, wedge));
            }
            Entry::Occupied(mut has) => {
                if wedge.angle < has.get().2.angle {
                    has.insert((at, met, wedge));
                }
            }
        }
    }
    let worst = worst.into_iter();
    worst
        .map(|((layer, about), (at, met, wedge))| Problem {
            tracks: Vec::new(),
            error: false,
            message: format!("{met} at {:.0}°, an acid trap", wedge.angle),
            at,
            rule: Rule::AcidTrap,
            fix: None,
            key: Rule::AcidTrap.key(format!("{layer}:{about}")),
        })
        .collect()
}

/// The outline's edges.
fn edges(outline: &[Pt]) -> Vec<(Pt, Pt)> {
    (0..outline.len())
        .map(|i| (outline[i], outline[(i + 1) % outline.len()]))
        .filter(|(a, b)| a.distance(*b) > 1e-9)
        .collect()
}

/// The point on `a`–`b` nearest `p`.
fn nearest_on(p: Pt, a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx * dx + dy * dy;
    if len < 1e-18 {
        return a;
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len).clamp(0.0, 1.0);
    Pt::new(a.x + t * dx, a.y + t * dy)
}

pub(crate) fn near_edge(board: &Board, copper: &BoardCopper, least: f64) -> Vec<Problem> {
    let edges = edges(&board.outline);
    if edges.is_empty() || least <= 0.0 {
        return Vec::new();
    }
    let inside = |p: Pt| crate::geometry::polygon_contains(&board.outline, p);
    let mm = |d: f64| format!("{:.2} mm", d.max(0.0));
    let mut out = Vec::new();
    for track in &copper.tracks {
        // Off the board altogether is its own problem.
        if !track.points.iter().all(|p| inside(*p)) {
            continue;
        }
        let closest = track
            .points
            .windows(2)
            .flat_map(|s| edges.iter().map(move |e| (s, e)))
            .map(|(s, e)| {
                let d = crate::geometry::segment_distance(s[0], s[1], e.0, e.1);
                (d - track.width / 2.0, s, e)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((gap, s, e)) = closest.filter(|c| c.0 < least - 1e-6) {
            let mid = Pt::new((s[0].x + s[1].x) / 2.0, (s[0].y + s[1].y) / 2.0);
            let at = nearest_on(nearest_on(mid, e.0, e.1), s[0], s[1]);
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!(
                    "A {} track is {} from the board's edge (the fab wants {})",
                    track.layer.title().to_lowercase(),
                    mm(gap),
                    mm(least)
                ),
                at,
                rule: Rule::NearEdge,
                fix: None,
                key: Rule::NearEdge.key(track.id),
            });
        }
    }
    let mut flagged: HashSet<(uuid::Uuid, usize)> = HashSet::new();
    for pad in &copper.pads {
        if pad.unplated || !inside(pad.center) {
            continue;
        }
        let closest = edges
            .iter()
            .map(|e| (pad.distance_to_segment(e.0, e.1), e))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((gap, e)) = closest.filter(|c| c.0 < least - 1e-6) {
            if !flagged.insert((pad.placement, pad.index)) {
                continue;
            }
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!(
                    "{} pad {} is {} from the board's edge (the fab wants {})",
                    pad.reference,
                    pad.number,
                    mm(gap),
                    mm(least)
                ),
                at: nearest_on(pad.center, e.0, e.1),
                rule: Rule::NearEdge,
                fix: None,
                key: Rule::NearEdge.key(format!("{}:{}", pad.placement, pad.index)),
            });
        }
    }
    for via in &copper.vias {
        if !inside(via.at) {
            continue;
        }
        let closest = edges
            .iter()
            .map(|e| {
                (
                    Geometry::distance_to_segment(via.at, e.0, e.1) - via.diameter / 2.0,
                    e,
                )
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((gap, e)) = closest.filter(|c| c.0 < least - 1e-6) {
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!(
                    "A via is {} from the board's edge (the fab wants {})",
                    mm(gap),
                    mm(least)
                ),
                at: nearest_on(via.at, e.0, e.1),
                rule: Rule::NearEdge,
                fix: None,
                key: Rule::NearEdge.key(via.id),
            });
        }
    }
    out
}

/// Whether `pad` has copper on the board's bottom face (`bottom`) or top.
fn pad_on(pad: &PadSite, bottom: bool) -> bool {
    if pad.unplated {
        return false;
    }
    pad.drill.is_some() || pad.bottom == bottom
}

/// Footprints' silkscreen over other parts' pads, one problem for each two
/// parts.
fn silk_on_pads(
    board: &Board,
    copper: &BoardCopper,
    footprints: &HashMap<String, Footprint>,
) -> Vec<Problem> {
    // One the mask covers can be printed on.
    let bare = |pad: &PadSite, bottom| pad_on(pad, bottom) && pad.mask_grow.is_some();
    let mut out = Vec::new();
    for placement in &board.placements {
        let bare = |pad: &PadSite, bottom| pad.placement != placement.id && bare(pad, bottom);
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let own = copper
            .pads
            .iter()
            .find(|p| p.placement == placement.id)
            .map(|p| p.reference.clone())
            .unwrap_or_else(|| placement.footprint.clone());
        // The pads crossed, by whose they are: one problem for each part.
        let mut crossed: HashSet<usize> = HashSet::new();
        for graphic in footprint
            .graphics
            .iter()
            .filter(|g| g.layer == FootprintLayer::Silk)
        {
            let bottom = placement.is_bottom() != graphic.back;
            let half = graphic.item.line_width / 2.0;
            // A pad wholly inside a filled shape crosses none of its edge.
            if let Some(edge) = crate::gerber::silk_fill(&graphic.item) {
                let edge = edge.placed(|p| placement.world(p)).flat();
                crossed.extend(copper.pads.iter().enumerate().filter_map(|(i, pad)| {
                    (bare(pad, bottom) && polygon_contains(&edge, pad.center)).then_some(i)
                }));
            }
            for run in styled_polylines(&graphic.item, 24) {
                let pts: Vec<Pt> = run.iter().map(|p| placement.world(*p)).collect();
                for s in pts.windows(2) {
                    for (i, pad) in copper.pads.iter().enumerate() {
                        if !crossed.contains(&i)
                            && bare(pad, bottom)
                            && pad.distance_to_segment(s[0], s[1]) < half - 1e-6
                        {
                            crossed.insert(i);
                        }
                    }
                }
            }
        }
        let mut by_owner: Vec<(uuid::Uuid, Vec<&PadSite>)> = Vec::new();
        let mut crossed: Vec<usize> = crossed.into_iter().collect();
        crossed.sort_unstable();
        for i in crossed {
            let pad = &copper.pads[i];
            match by_owner.iter_mut().find(|(o, _)| *o == pad.placement) {
                Some((_, pads)) => pads.push(pad),
                None => by_owner.push((pad.placement, vec![pad])),
            }
        }
        for (owner, mut pads) in by_owner {
            pads.sort_by_key(|p| p.number);
            let numbers: Vec<String> = pads.iter().map(|p| p.number.to_string()).collect();
            let shown = if numbers.len() > 6 {
                format!("{}…", numbers[..6].join(", "))
            } else {
                numbers.join(", ")
            };
            let whose = match pads.len() {
                1 => format!("{} pad {shown}", pads[0].reference),
                n => format!("{n} of {}'s pads: {shown}", pads[0].reference),
            };
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!("{own}'s silkscreen runs over {whose}"),
                at: pads[0].center,
                rule: Rule::SilkOnPad,
                fix: None,
                key: Rule::SilkOnPad.key(format!("{}:{owner}", placement.id)),
            });
        }
    }
    out
}

/// The user's own silkscreen text over a pad, one problem for each text.
fn text_on_pads(board: &Board, copper: &BoardCopper) -> Vec<Problem> {
    let mut out = Vec::new();
    for text in &board.texts {
        if text.layer != FootprintLayer::Silk {
            continue;
        }
        let half = text.pen() / 2.0;
        let runs: Vec<Vec<Pt>> = text.strokes().iter().map(|run| run.flat()).collect();
        let crossed = |pad: &&PadSite| {
            pad_on(pad, text.back)
                && pad.mask_grow.is_some()
                && runs
                    .iter()
                    .flat_map(|run| run.windows(2))
                    .any(|s| pad.distance_to_segment(s[0], s[1]) < half - 1e-6)
        };
        let pads: Vec<&PadSite> = copper.pads.iter().filter(crossed).collect();
        let Some(first) = pads.first() else {
            continue;
        };
        let more = match pads.len() {
            1 => String::new(),
            2 => " and another pad".to_string(),
            n => format!(" and {} other pads", n - 1),
        };
        out.push(Problem {
            tracks: Vec::new(),
            error: false,
            message: format!(
                "The text “{}” runs over {} pad {}{more}, where it isn't printed",
                text.text, first.reference, first.number
            ),
            at: first.center,
            rule: Rule::SilkOnPad,
            fix: None,
            key: Rule::SilkOnPad.key(text.id.to_string()),
        });
    }
    out
}

/// A ring's area (shoelace, signed) and perimeter.
fn ring(points: &[Pt]) -> (f64, f64) {
    let n = points.len();
    let mut area = 0.0;
    let mut perimeter = 0.0;
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        area += a.x * b.y - b.x * a.y;
        perimeter += a.distance(b);
    }
    (area / 2.0, perimeter)
}

fn slivers(fills: &[Fill], least: f64) -> Vec<Problem> {
    let mut out = Vec::new();
    for fill in fills {
        for shape in &fill.shapes {
            let Some(outline) = shape.first() else {
                continue;
            };
            let mut area = ring(outline).0.abs();
            let mut perimeter = 0.0;
            for (k, r) in shape.iter().enumerate() {
                let (a, p) = ring(r);
                if k > 0 {
                    area -= a.abs();
                }
                perimeter += p;
            }
            if perimeter <= 0.0 || area <= 0.0 {
                continue;
            }
            let width = 2.0 * area / perimeter;
            if width >= least {
                continue;
            }
            let (sx, sy) = outline
                .iter()
                .fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
            let at = Pt::new(sx / outline.len() as f64, sy / outline.len() as f64);
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!(
                    "A sliver of {} pour about {:.2} mm wide (the fab's narrowest is {:.2} mm)",
                    fill.layer.title().to_lowercase(),
                    width,
                    least
                ),
                at,
                rule: Rule::Sliver,
                fix: None,
                key: Rule::Sliver.key(format!("{}:{}:{}", fill.zone, spot(at).0, spot(at).1)),
            });
        }
    }
    out
}
