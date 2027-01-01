//! Design Check's rule for keep-out areas ([`crate::keepout`]): tracks, vias
//! and parts inside one that keeps them out.

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::Board;
use crate::board_copper::BoardCopper;
use crate::findings::{Problem, Rule};
use crate::footprint::Footprint;
use crate::geometry::Pt;

/// Everything inside a keep-out that it keeps out, as Design Check errors.
pub fn problems(
    board: &Board,
    copper: &BoardCopper,
    footprints: &HashMap<String, Footprint>,
) -> Vec<Problem> {
    let mut out = Vec::new();
    for keepout in board.keepouts.iter().filter(|k| k.is_area()) {
        let problem = |message: String, at: Pt, what: String, tracks: Vec<Uuid>| Problem {
            tracks,
            error: true,
            message,
            at,
            rule: Rule::InKeepout,
            fix: None,
            key: Rule::InKeepout.key(format!("{}:{what}", keepout.id)),
        };
        let title = keepout.title();
        if keepout.tracks {
            for track in board.tracks.iter().filter(|t| keepout.on(t.layer)) {
                let half = track.width / 2.0;
                let hit = track
                    .segments()
                    .into_iter()
                    .find(|(a, b)| keepout.distance_to_segment(*a, *b) < half - 1e-6);
                if let Some((a, b)) = hit {
                    out.push(problem(
                        format!(
                            "A {} track runs into {title}",
                            track.layer.title().to_lowercase()
                        ),
                        Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
                        format!("track:{}", track.id),
                        vec![track.id],
                    ));
                }
            }
        }
        if keepout.vias {
            for via in &board.vias {
                let on = match keepout.layer {
                    None => true,
                    Some(layer) => via.on(layer),
                };
                if on && keepout.distance_to_segment(via.at, via.at) < via.diameter / 2.0 - 1e-6 {
                    out.push(problem(
                        format!("A via is inside {title}"),
                        via.at,
                        format!("via:{}", via.id),
                        Vec::new(),
                    ));
                }
            }
        }
        if keepout.parts {
            for placement in &board.placements {
                if !keepout.on_side(placement.is_bottom()) {
                    continue;
                }
                let Some(footprint) = footprints.get(&placement.footprint) else {
                    continue;
                };
                let area = placement.world_rect(footprint.keep_out());
                if keepout.overlaps(area) {
                    let name = copper
                        .pads
                        .iter()
                        .find(|p| p.placement == placement.id)
                        .map(|p| p.reference.clone())
                        .unwrap_or_else(|| placement.footprint.clone());
                    out.push(problem(
                        format!("{name} is inside {title}"),
                        area.center(),
                        format!("part:{}", placement.id),
                        Vec::new(),
                    ));
                }
            }
        }
    }
    out
}
