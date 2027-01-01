//! Placement nudges (P6): small moves or turns of parts that would leave
//! the board's connections crossing less, or shorter, suggested to be
//! shown as ghosts and made with a click.
//!
//! Each part whose pads nothing is routed to yet (no track or via on them),
//! and that isn't locked where it is, is tried turned a quarter or half turn where it is, and moved 1 or 2 mm
//! each way. A try must stay on the board, keep clear of the other parts'
//! courtyards on its face, and keep its pads clear of other nets' tracks
//! and vias. Each is scored on the ratsnest, as swaps are
//! ([`crate::swaps`]); each part's best try that leaves fewer crossings,
//! or as few and a millimetre or more shorter, is suggested.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI};

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::board_copper::{BoardCopper, RatsnestLine};
use crate::connections::{Routability, Score};
use crate::footprint::Footprint;
use crate::geometry::polygon_contains;
use crate::geometry::{Pt, Rect};

/// How far apart pads must stay from other nets' tracks and vias, beyond
/// the track's half width or the via's radius, in millimetres.
const CLEAR: f64 = 0.2;

/// A suggested nudge.
#[derive(Clone, Debug)]
pub struct Nudge {
    /// The placement as it would be: moved or turned.
    pub placement: BoardPlacement,
    /// e.g. "Move R3 2 mm left", "Turn U1 90°".
    pub text: String,
    pub before: Routability,
    pub after: Routability,
    /// The ratsnest lines of the nets it changes, as they'd be.
    pub lines: Vec<(Pt, Pt)>,
}

impl Nudge {
    /// e.g. "2 fewer crossings, 4.1 mm shorter".
    pub fn gain(&self) -> String {
        let crossings = self.before.crossings as i64 - self.after.crossings as i64;
        let length = self.before.length - self.after.length;
        let mut out = Vec::new();
        match crossings {
            1 => out.push("1 fewer crossing".to_string()),
            n if n > 1 => out.push(format!("{n} fewer crossings")),
            _ => {}
        }
        if length >= 0.05 {
            out.push(format!("{length:.1} mm shorter"));
        }
        out.join(", ")
    }
}

/// One way to nudge a part: turned by `turn` (radians) where it is, then
/// moved by `by`.
#[derive(Copy, Clone, Debug)]
struct Try {
    turn: f64,
    by: Pt,
}

/// The tries for each part: three turns, and moves of 1 and 2 mm each of
/// eight ways.
fn tries() -> Vec<Try> {
    let mut out: Vec<Try> = [FRAC_PI_2, PI, -FRAC_PI_2]
        .into_iter()
        .map(|turn| Try {
            turn,
            by: Pt::ORIGIN,
        })
        .collect();
    for step in [1.0, 2.0] {
        for (dx, dy) in [
            (1.0, 0.0),
            (-1.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (1.0, 1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
        ] {
            out.push(Try {
                turn: 0.0,
                by: Pt::new(dx * step, dy * step),
            });
        }
    }
    out
}

/// `placement` nudged by `t`.
fn nudged(placement: &BoardPlacement, t: Try) -> BoardPlacement {
    BoardPlacement {
        offset: placement.offset + t.by,
        rotation: placement.rotation + t.turn,
        ..placement.clone()
    }
}

/// What a nudge does, in words.
fn describe(reference: &str, t: Try) -> String {
    if t.turn != 0.0 {
        let degrees = t.turn.to_degrees().round() as i64;
        return format!("Turn {reference} {degrees}°");
    }
    let mm = t.by.x.abs().max(t.by.y.abs());
    let x = match t.by.x {
        x if x > 0.0 => Some("right"),
        x if x < 0.0 => Some("left"),
        _ => None,
    };
    let y = match t.by.y {
        y if y > 0.0 => Some("down"),
        y if y < 0.0 => Some("up"),
        _ => None,
    };
    let way = match (y, x) {
        (Some(y), Some(x)) => format!("{y} and {x}"),
        (Some(w), None) | (None, Some(w)) => w.to_string(),
        (None, None) => String::new(),
    };
    format!("Move {reference} {mm:.0} mm {way}")
}

/// The area a placement keeps others out of, on the board.
fn keep_out(placement: &BoardPlacement, footprint: &Footprint) -> Rect {
    placement.world_rect(footprint.keep_out())
}

/// Whether rectangles `a` and `b` overlap by more than touching.
fn overlap(a: Rect, b: Rect) -> bool {
    a.x.max(b.x) < a.max_x().min(b.max_x()) - 1e-6 && a.y.max(b.y) < a.max_y().min(b.max_y()) - 1e-6
}

/// The nudges worth making on `board` (with its copper in `copper`), best
/// first: one per part at most.
pub fn suggest(
    board: &Board,
    copper: &BoardCopper,
    footprints: &HashMap<String, Footprint>,
) -> Vec<Nudge> {
    let board_area = board.area();
    let score = Score::new(copper);
    let before = score.before;
    // Groups with a track or via in them: their pads are routed.
    let routed: HashSet<usize> = copper.group[copper.track_base()..]
        .iter()
        .copied()
        .collect();
    let net_of_group = copper.net_of_group();
    let mut by_placement: HashMap<Uuid, Vec<usize>> = HashMap::new();
    for (i, pad) in copper.pads.iter().enumerate() {
        by_placement.entry(pad.placement).or_default().push(i);
    }
    let areas: Vec<(Uuid, bool, Rect)> = board
        .placements
        .iter()
        .filter_map(|p| {
            let footprint = footprints.get(&p.footprint)?;
            Some((p.id, p.is_bottom(), keep_out(p, footprint)))
        })
        .collect();
    let tracks: Vec<(usize, Option<usize>)> = (0..copper.tracks.len())
        .map(|t| {
            let net = net_of_group
                .get(&copper.group[copper.track_base() + t])
                .copied();
            (t, net)
        })
        .collect();
    let via_base = copper.track_base() + copper.tracks.len();
    let vias: Vec<(usize, Option<usize>)> = (0..copper.vias.len())
        .map(|v| (v, net_of_group.get(&copper.group[via_base + v]).copied()))
        .collect();

    let mut work = copper.clone();
    let mut out: Vec<Nudge> = Vec::new();
    for placement in board.placements.iter().filter(|p| !p.locked) {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let Some(pads) = by_placement.get(&placement.id) else {
            continue;
        };
        if pads.iter().any(|&i| routed.contains(&copper.group[i])) {
            continue;
        }
        let nets: HashSet<usize> = pads.iter().filter_map(|&i| copper.pads[i].net).collect();
        if nets.is_empty() {
            continue;
        }
        let reference = copper.pads[pads[0]].reference.clone();
        let mut best: Option<Nudge> = None;
        for t in tries() {
            let moved = nudged(placement, t);
            // Each pad point moved as the placement is.
            let map = |q: Pt| moved.offset + (q - placement.offset).rotated(t.turn, Pt::ORIGIN);
            // On the board.
            let area = keep_out(&moved, footprint);
            if board_area.is_area() {
                let corners = [
                    Pt::new(area.x, area.y),
                    Pt::new(area.max_x(), area.y),
                    Pt::new(area.max_x(), area.max_y()),
                    Pt::new(area.x, area.max_y()),
                ];
                if !corners
                    .iter()
                    .all(|c| polygon_contains(&board_area.outline, *c))
                {
                    continue;
                }
            }
            // No pad over a hole: the part itself may reach across one.
            if pads
                .iter()
                .any(|&i| board_area.in_hole(map(copper.pads[i].center)))
            {
                continue;
            }
            // Clear of keep-outs that keep parts out.
            if crate::keepout::keeps_parts_from(&board.keepouts, area, moved.is_bottom()) {
                continue;
            }
            // Clear of the other parts on its face.
            if areas.iter().any(|(id, bottom, other)| {
                *id != placement.id && *bottom == placement.is_bottom() && overlap(area, *other)
            }) {
                continue;
            }
            for &i in pads {
                let site = &mut work.pads[i];
                site.center = map(copper.pads[i].center);
                site.hole = map(copper.pads[i].hole);
                site.corners = copper.pads[i].corners.map(|c| c.map(map));
                site.polygon = copper.pads[i].polygon.iter().map(|p| map(*p)).collect();
            }
            // Clear of other nets' tracks and vias.
            let clashes = pads.iter().any(|&i| {
                let site = &work.pads[i];
                let other = |net: Option<usize>| net.is_none() || net != site.net;
                tracks.iter().any(|&(t, net)| {
                    let track = &copper.tracks[t];
                    other(net)
                        && site.has_layer(track.layer)
                        && track.points.windows(2).any(|w| {
                            site.distance_to_segment(w[0], w[1]) < track.width / 2.0 + CLEAR
                        })
                }) || vias.iter().any(|&(v, net)| {
                    let via = &copper.vias[v];
                    other(net)
                        && site.distance_to_segment(via.at, via.at) < via.diameter / 2.0 + CLEAR
                })
            });
            let result = (!clashes).then(|| score.after(&work, &nets));
            for &i in pads {
                let from = &copper.pads[i];
                let site = &mut work.pads[i];
                site.center = from.center;
                site.hole = from.hole;
                site.corners = from.corners;
                site.polygon.clone_from(&from.polygon);
            }
            let Some((after, lines)) = result else {
                continue;
            };
            if !score.better(after, 1.0) {
                continue;
            }
            let beats = best.as_ref().is_none_or(|b| {
                (after.crossings, after.length) < (b.after.crossings, b.after.length)
            });
            if beats {
                best = Some(Nudge {
                    text: describe(&reference, t),
                    placement: moved,
                    before,
                    after,
                    lines: lines
                        .iter()
                        .map(|l: &RatsnestLine| (l.from, l.to))
                        .collect(),
                });
            }
        }
        out.extend(best);
    }
    out.sort_by(|a, b| {
        a.after
            .crossings
            .cmp(&b.after.crossings)
            .then(a.after.length.total_cmp(&b.after.length))
    });
    out
}

/// Make `nudge` on `board`. Returns whether anything changed.
pub fn apply(board: &mut Board, nudge: &Nudge) -> bool {
    let Some(placement) = board
        .placements
        .iter_mut()
        .find(|p| p.id == nudge.placement.id)
    else {
        return false;
    };
    if placement.offset == nudge.placement.offset && placement.rotation == nudge.placement.rotation
    {
        return false;
    }
    placement.offset = nudge.placement.offset;
    placement.rotation = nudge.placement.rotation;
    true
}
