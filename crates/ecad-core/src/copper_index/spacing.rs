//! Design Check's spacing rules: copper of different nets closer than the
//! larger of their two gaps (or the fab's minimum for holes, vias and
//! pads). Each track piece and pad is measured only against the copper the
//! index files near it.

use super::{CopperIndex, Item, Shape};
use crate::board_copper::{layer_bit, segment_distance, BoardCopper, Problem};
use crate::checks::Rule;
use crate::geometry::Geometry;
use crate::rules::NetLimits;

/// Every pair of copper too close, as problems.
pub(crate) fn too_close(copper: &BoardCopper, limits: &NetLimits) -> Vec<Problem> {
    let index = CopperIndex::new(copper, limits.widest_gap());
    let mut found = Vec::new();
    for shape in &index.shapes {
        match shape.item {
            Item::Track { track, piece } => {
                piece_too_close(copper, limits, &index, shape, (track, piece), &mut found);
            }
            Item::Pad(pad) => pad_too_close(copper, limits, &index, shape, pad, &mut found),
            // A via is measured from the tracks and pads round it; a
            // keep-out has its own rule (see `crate::keepout`).
            Item::Via(_) | Item::Keepout(_) => {}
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
                let gap = pad.distance_to_segment(a, b) - track.width / 2.0;
                // A plated hole's pad wants more room than the net's gap.
                let hole = if pad.drill.is_some() {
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
        let gap = pa.distance_to_segment(pb.center, pb.center) - pb.radius;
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
