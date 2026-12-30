//! Design Check's spacing rules: copper of different nets closer than the
//! larger of their two gaps (or the fab's minimum for holes, vias and
//! pads). Each track piece and pad is measured only against the copper the
//! index files near it.

use super::{CopperIndex, Item, Shape};
use crate::board_copper::{layer_bit, BoardCopper, Problem};
use crate::checks::Rule;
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
                let needs = needs.max(hole);
                if gap < needs - 0.001 {
                    found.push(Problem {
                        tracks: vec![track.id],
                        error: true,
                        message: format!(
                            "Too close: a {layer} track and {} are {} mm apart ({} mm needed)",
                            pad_name(copper, p),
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
                let gap = Geometry::distance_to_segment(via.at, a, b)
                    - via.diameter / 2.0
                    - track.width / 2.0;
                let needs = needs.max(limits.fab.via_gap);
                if gap < needs - 0.001 {
                    found.push(Problem {
                        tracks: vec![track.id],
                        error: true,
                        message: format!(
                            "Too close: a track and a via are {} mm apart ({} mm needed)",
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

/// Via `a` against pads' holes near it (see [`pad_hole_too_close`]) and
/// the later vias, of any net: any two want the
/// fab's hole gap between their holes (closer, the drill wanders into the
/// other hole), as KiCad's hole-to-hole rule; of different nets, their
/// copper wants the larger of the fab's via gap and the nets' gap too.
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
            found.extend(pad_hole_too_close(copper, limits, a, p));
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
        let copper_needs = limits
            .gap_between(shape.net, other.net)
            .max(limits.fab.via_gap);
        let (gap, needs, what) = if !same && copper < copper_needs - 0.001 {
            (copper, copper_needs, "two vias")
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

/// Via `v` too near the hole of pad `p`, of any net: their holes want the
/// fab's hole gap between them (a slot is milled, not drilled, so doesn't
/// count), and the via's copper the gap an unplated hole needs.
fn pad_hole_too_close(
    copper: &BoardCopper,
    limits: &NetLimits,
    v: usize,
    p: usize,
) -> Option<Problem> {
    let (via, pad) = (&copper.vias[v], &copper.pads[p]);
    let drill = pad.drill?;
    let (a, b) = pad.slot.unwrap_or((pad.hole, pad.hole));
    let apart = Geometry::distance_to_segment(via.at, a, b) - drill / 2.0;
    let (ring, hole) = (apart - via.diameter / 2.0, apart - via.drill / 2.0);
    let (gap, needs, what) = if pad.unplated && ring < limits.fab.to_bare_hole() - 0.001 {
        (ring, limits.fab.to_bare_hole(), "a via")
    } else if pad.slot.is_none() && hole < limits.fab.hole_gap - 0.001 {
        (hole, limits.fab.hole_gap, "a via's hole")
    } else {
        return None;
    };
    let other = if pad.unplated {
        pad_name(copper, p)
    } else {
        format!("the hole of {}", pad_name(copper, p))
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

/// Pad `a` against the later pads of other footprints near it.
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
        let needs = limits
            .gap_between(shape.net, other.net)
            .max(limits.fab.pad_gap);
        if gap < needs - 0.001 {
            found.push(Problem {
                tracks: Vec::new(),
                error: true,
                message: format!(
                    "Too close: {} and {} are {} mm apart ({} mm needed)",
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
