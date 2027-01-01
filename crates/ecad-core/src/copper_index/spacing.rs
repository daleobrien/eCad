//! Design Check's spacing rules: copper of different nets closer than the
//! larger of their two gaps (or the fab's minimum for holes, vias and
//! pads), or closer to each other's holes than the board lets copper be. A
//! pad's own clearance is in place of the nets' gaps. Each track piece and
//! pad is measured only against the copper the index files near it.

use super::{CopperIndex, Item, Shape};
use crate::board_copper::{layer_bit, BoardCopper, PadSite, Problem};
use crate::findings::Rule;
use crate::geometry::segment_distance;
use crate::geometry::Geometry;
use crate::rules::NetLimits;

/// Every pair of copper too close, as problems.
pub(crate) fn too_close(copper: &BoardCopper, limits: &NetLimits) -> Vec<Problem> {
    let index = CopperIndex::new(copper, limits.widest_gap().max(limits.fab.hole_gap));
    let mut found = Vec::new();
    for shape in &index.shapes {
        match shape.item {
            Item::Track { track, piece } => {
                piece_too_close(copper, limits, &index, shape, (track, piece), &mut found);
            }
            Item::Pad(pad) => pad_too_close(copper, limits, &index, shape, pad, &mut found),
            Item::Via(via) => via_too_close(copper, limits, &index, shape, via, &mut found),
            // A keep-out has its own rule (see `crate::keepout`).
            Item::Keepout(_) => {}
        }
    }
    found
}

fn mm(v: f64) -> String {
    format!("{v:.2}")
}

/// The gap wanted, if `gap` from a plated hole's edge to another net's
/// copper is under the fab's `plated_hole`.
fn short_of_hole(limits: &NetLimits, gap: f64) -> Option<f64> {
    limits.fab.plated_hole.filter(|needs| gap < needs - 0.001)
}

fn pad_name(copper: &BoardCopper, i: usize) -> String {
    let pad = &copper.pads[i];
    if pad.unplated {
        format!("a hole in {}", pad.reference)
    } else {
        format!("{} pad {}", pad.reference, pad.number)
    }
}

/// Piece `piece` of track `t` against the pads, later tracks' pieces and
/// vias near it.
fn piece_too_close(
    copper: &BoardCopper,
    limits: &NetLimits,
    index: &CopperIndex,
    shape: &Shape,
    (t, piece): (usize, usize),
    found: &mut Vec<Problem>,
) {
    let track = &copper.tracks[t];
    let (a, b) = (track.points[piece], track.points[piece + 1]);
    let layer = track.layer.title().to_lowercase();
    for near in index.near(layer_bit(track.layer), shape.bounds) {
        let other = &index.shapes[near];
        if shape.joined_to(other) {
            continue;
        }
        let needs = limits.gap_between(shape.net, other.net);
        match other.item {
            Item::Pad(p) => {
                let pad = &copper.pads[p];
                let gap = pad.exact_distance_to_segment(a, b) - track.width / 2.0;
                // A hole wants more room than the net's gap.
                let hole = if pad.unplated {
                    limits.fab.to_bare_hole()
                } else if pad.drill.is_some() {
                    limits.fab.hole_track
                } else {
                    0.0
                };
                let needs = limits
                    .gap_by_pad(shape.net, other.net, pad.clearance)
                    .max(hole);
                let name = pad_name(copper, p);
                let from_hole = pad.hole_distance(a, b) - track.width / 2.0;
                let plated = pad.drill.is_some() && !pad.unplated;
                let short = if gap < needs - 0.001 {
                    Some((gap, needs, name))
                } else {
                    short_of_hole(limits, from_hole)
                        .filter(|_| plated)
                        .map(|needs| (from_hole, needs, format!("the hole of {name}")))
                };
                if let Some((gap, needs, name)) = short {
                    found.push(Problem {
                        tracks: vec![track.id],
                        error: true,
                        message: format!(
                            "Too close: a {layer} track and {name} are {} mm apart ({} mm needed)",
                            mm(gap.max(0.0)),
                            mm(needs),
                        ),
                        at: pad.center,
                        rule: Rule::TooClose,
                        fix: None,
                        key: Rule::TooClose
                            .key(format!("{}:{}.{}", track.id, pad.placement, pad.number)),
                    });
                }
            }
            Item::Track { track: u, piece: q } if u > t => {
                let other = &copper.tracks[u];
                let (c, d) = (other.points[q], other.points[q + 1]);
                let gap = segment_distance(a, b, c, d) - (track.width + other.width) / 2.0;
                if gap < needs - 0.001 {
                    found.push(Problem {
                        tracks: vec![track.id, other.id],
                        error: true,
                        message: format!(
                            "Too close: two {layer} tracks are {} mm apart ({} mm needed)",
                            mm(gap.max(0.0)),
                            mm(needs),
                        ),
                        at: c,
                        rule: Rule::TooClose,
                        fix: None,
                        key: Rule::TooClose.key(format!("{}:{}", track.id, other.id)),
                    });
                }
            }
            Item::Track { .. } | Item::Keepout(_) => {}
            Item::Via(v) => {
                let via = &copper.vias[v];
                let apart = Geometry::distance_to_segment(via.at, a, b) - track.width / 2.0;
                let gap = apart - via.diameter / 2.0;
                let from_hole = apart - via.drill / 2.0;
                let needs = needs.max(limits.fab.via_gap);
                let short = if gap < needs - 0.001 {
                    Some((gap, needs, "a via"))
                } else {
                    short_of_hole(limits, from_hole)
                        .map(|needs| (from_hole, needs, "the hole of a via"))
                };
                if let Some((gap, needs, what)) = short {
                    found.push(Problem {
                        tracks: vec![track.id],
                        error: true,
                        message: format!(
                            "Too close: a track and {what} are {} mm apart ({} mm needed)",
                            mm(gap.max(0.0)),
                            mm(needs),
                        ),
                        at: via.at,
                        rule: Rule::TooClose,
                        fix: None,
                        key: Rule::TooClose.key(format!("{}:{}", track.id, via.id)),
                    });
                }
            }
        }
    }
}

/// Via `a` against pads near it (see [`via_pad_too_close`]) and
/// the later vias, of any net: any two want the
/// fab's hole gap between their holes (closer, the drill wanders into the
/// other hole), as KiCad's hole-to-hole rule; of different nets, their
/// copper wants the larger of the fab's via gap and the nets' gap too, and
/// the fab's `plated_hole` from the other's hole.
/// (Tracks are measured against vias from the track's side.)
fn via_too_close(
    copper: &BoardCopper,
    limits: &NetLimits,
    index: &CopperIndex,
    shape: &Shape,
    a: usize,
    found: &mut Vec<Problem>,
) {
    let va = &copper.vias[a];
    for near in index.near(va.layers(), shape.bounds) {
        let other = &index.shapes[near];
        if let Item::Pad(p) = other.item {
            let same = shape.joined_to(other);
            let own = copper.pads[p].clearance;
            let gap = limits.gap_by_pad(shape.net, other.net, own);
            found.extend(via_pad_too_close(copper, limits, (a, p), (same, gap)));
        }
        let Item::Via(b) = other.item else {
            continue;
        };
        let vb = &copper.vias[b];
        if b <= a || va.layers() & vb.layers() == 0 {
            continue;
        }
        let same = shape.joined_to(other);
        // Every two vias' holes want the fab's hole gap between them;
        // of different nets, their copper the nets' gap too.
        let holes = va.at.distance(vb.at) - (va.drill + vb.drill) / 2.0;
        let copper = va.at.distance(vb.at) - (va.diameter + vb.diameter) / 2.0;
        // From the hole with the narrower ring to the other via's copper.
        let from_hole = copper + va.ring().min(vb.ring());
        let short = short_of_hole(limits, from_hole).filter(|_| !same);
        let copper_needs = limits
            .gap_between(shape.net, other.net)
            .max(limits.fab.via_gap);
        let (gap, needs, what) = if !same && copper < copper_needs - 0.001 {
            (copper, copper_needs, "two vias")
        } else if let Some(needs) = short {
            (from_hole, needs, "a via and the hole of another")
        } else if holes < limits.fab.hole_gap - 0.001 {
            let what = if same {
                "the holes of two vias of one net"
            } else {
                "the holes of two vias"
            };
            (holes, limits.fab.hole_gap, what)
        } else {
            continue;
        };
        {
            found.push(Problem {
                tracks: Vec::new(),
                error: true,
                message: format!(
                    "Too close: {what} are {} mm apart ({} mm needed)",
                    mm(gap.max(0.0)),
                    mm(needs),
                ),
                at: va.at,
                rule: Rule::TooClose,
                fix: None,
                key: Rule::TooClose.key(format!("{}:{}", va.id, vb.id)),
            });
        }
    }
}

/// Via `v` too near pad `p`. Whatever their nets, their holes want the fab's
/// hole gap between them (a slot is milled, not drilled, so doesn't count),
/// and the via's copper the gap an unplated hole needs, or the hole's own
/// clearance if that's more. But for the `same` net's, their copper wants
/// `gap`, the nets' or the pad's own in its place, or the fab's for a via or
/// a drilled pad if that's more, as routing keeps; and the copper of each the
/// fab's `plated_hole` from the other's hole.
fn via_pad_too_close(
    copper: &BoardCopper,
    limits: &NetLimits,
    (v, p): (usize, usize),
    (same, gap): (bool, f64),
) -> Option<Problem> {
    let (via, pad) = (&copper.vias[v], &copper.pads[p]);
    let fab = &limits.fab;
    let short = |gap: f64| short_of_hole(limits, gap).filter(|_| !same);
    // The pad's hole, drilled or milled, to the via's middle.
    let apart = pad.drill.map(|_| pad.hole_distance(via.at, via.at));
    let ring = apart.map(|apart| apart - via.diameter / 2.0);
    let hole = apart
        .filter(|_| pad.slot.is_none())
        .map(|apart| apart - via.drill / 2.0);
    let to_copper = pad.exact_distance_to_segment(via.at, via.at);
    let from_via = to_copper - via.drill / 2.0;
    let copper_gap = to_copper - via.diameter / 2.0;
    let of_pad = pad.drill.map_or(0.0, |_| fab.hole_track);
    let copper_needs = gap.max(fab.via_gap).max(of_pad);
    let to_bare = fab.to_bare_hole().max(pad.clearance.map_or(0.0, |_| gap));
    let bare = |ring: &f64| pad.unplated && *ring < to_bare - 0.001;
    let too_near = !same && !pad.unplated && copper_gap < copper_needs - 0.001;
    let (gap, needs, what, of_hole) = if too_near {
        (copper_gap, copper_needs, "a via", false)
    } else if let Some(ring) = ring.filter(bare) {
        (ring, to_bare, "a via", true)
    } else if let Some(hole) = hole.filter(|hole| *hole < fab.hole_gap - 0.001) {
        (hole, fab.hole_gap, "a via's hole", true)
    } else if pad.unplated {
        return None;
    } else if let Some((ring, needs)) = ring.and_then(|ring| Some((ring, short(ring)?))) {
        (ring, needs, "a via", true)
    } else {
        (from_via, short(from_via)?, "a via's hole", false)
    };
    let other = if of_hole && !pad.unplated {
        format!("the hole of {}", pad_name(copper, p))
    } else {
        pad_name(copper, p)
    };
    Some(Problem {
        tracks: Vec::new(),
        error: true,
        message: format!(
            "Too close: {what} and {other} are {} mm apart ({} mm needed)",
            mm(gap.max(0.0)),
            mm(needs),
        ),
        at: via.at,
        rule: Rule::TooClose,
        fix: None,
        key: Rule::TooClose.key(format!("{}:{}.{}", via.id, pad.placement, pad.number)),
    })
}

/// Pad `a` against the later pads of other footprints near it, copper from
/// copper and from each other's holes.
fn pad_too_close(
    copper: &BoardCopper,
    limits: &NetLimits,
    index: &CopperIndex,
    shape: &Shape,
    a: usize,
    found: &mut Vec<Problem>,
) {
    let pa = &copper.pads[a];
    for near in index.near(pa.layers, shape.bounds) {
        let other = &index.shapes[near];
        let Item::Pad(b) = other.item else {
            continue;
        };
        let pb = &copper.pads[b];
        if b <= a || shape.joined_to(other) || pa.placement == pb.placement || pb.unplated {
            continue;
        }
        let gap = match pb.edges() {
            // Measured edge to edge where either is a polygon, whose centre
            // says little about where its edges are.
            Some(edges) if !(pa.polygon.is_empty() && pb.polygon.is_empty()) => (0..edges.len())
                .map(|i| pa.exact_distance_to_segment(edges[i], edges[(i + 1) % edges.len()]))
                .fold(f64::MAX, f64::min),
            _ => pa.exact_distance_to_segment(pb.center, pb.center) - pb.radius,
        };
        // The wider of the two's own clearances, where either has one.
        let own = [pa.clearance, pb.clearance]
            .into_iter()
            .flatten()
            .reduce(f64::max);
        let needs = limits
            .gap_by_pad(shape.net, other.net, own)
            .max(limits.fab.pad_gap);
        // From the hole of `of` to the copper of `pad`.
        let from_hole = |of: &PadSite, pad: &PadSite| {
            let drill = of.drill.filter(|_| !of.unplated && !pad.unplated)?;
            let (c, d) = of.slot.unwrap_or((of.hole, of.hole));
            let gap = pad.exact_distance_to_segment(c, d) - drill / 2.0;
            short_of_hole(limits, gap).map(|needs| (gap, needs))
        };
        let short = if gap < needs - 0.001 {
            Some((gap, needs, "", ""))
        } else if let Some((gap, needs)) = from_hole(pa, pb) {
            Some((gap, needs, "the hole of ", ""))
        } else {
            from_hole(pb, pa).map(|(gap, needs)| (gap, needs, "", "the hole of "))
        };
        if let Some((gap, needs, of_a, of_b)) = short {
            found.push(Problem {
                tracks: Vec::new(),
                error: true,
                message: format!(
                    "Too close: {of_a}{} and {of_b}{} are {} mm apart ({} mm needed)",
                    pad_name(copper, a),
                    pad_name(copper, b),
                    mm(gap.max(0.0)),
                    mm(needs),
                ),
                at: pa.center,
                rule: Rule::TooClose,
                fix: None,
                key: Rule::TooClose.key(format!(
                    "{}.{}:{}.{}",
                    pa.placement, pa.number, pb.placement, pb.number
                )),
            });
        }
    }
}
