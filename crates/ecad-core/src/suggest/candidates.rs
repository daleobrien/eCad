//! Candidates (P6): the connections asked for routed two or three ways, to
//! compare before choosing one. Each way is the new router's, round the
//! ones before as Suggest does, but in another order or steered onto
//! another layer:
//!
//! - **Shortest first**: the short hops first, so they take the direct ways.
//! - **Longest first**: the long runs first, so they get the open space.
//! - **Bottom first** (two or more layers): every track steered onto the
//!   bottom layer, leaving the top for parts and short hops.
//!
//! Each is scored on how many it routed, their length, their vias, and the
//! closest any of its copper comes to another net's beyond the gap it
//! needs (its rule margin). Two ways that lay the same copper are shown
//! once.

use std::collections::HashMap;

use super::{put, suggest_steered, Suggestion};
use crate::board::CopperLayer;
use crate::board_copper::{segment_distance, BoardCopper};
use crate::connections::End;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::rules::NetLimits;
use crate::topo::{LayerPaint, Steer};

/// One way of routing the connections asked for, and how it scores.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// "Shortest first", "Longest first", "Bottom first".
    pub name: String,
    pub suggestions: Vec<Suggestion>,
    /// How many found a way.
    pub routed: usize,
    /// Their tracks' length in all, millimetres.
    pub length: f64,
    pub vias: usize,
    /// How much room its copper has to spare beyond the gap it needs, at
    /// its closest to another net's, millimetres; `None` with no copper
    /// near another net's.
    pub margin: Option<f64>,
}

impl Candidate {
    /// The routes it found: their copper, millimetres of track and vias,
    /// e.g. "12 of 14 routed, 86.2 mm, 3 vias, 0.12 mm to spare".
    pub fn summary(&self) -> String {
        let mut out = format!(
            "{} of {} routed, {:.1} mm, {} via{}",
            self.routed,
            self.suggestions.len(),
            self.length,
            self.vias,
            if self.vias == 1 { "" } else { "s" }
        );
        if let Some(margin) = self.margin {
            out.push_str(&format!(", {margin:.2} mm to spare"));
        }
        out
    }
}

/// The ways to try on a board with `layers` copper layers.
fn ways(layers: usize) -> Vec<&'static str> {
    let mut out = vec!["Shortest first", "Longest first"];
    if layers >= 2 {
        out.push("Bottom first");
    }
    out
}

/// `wanted` routed each way on the board in `drawing`, each scored; ways
/// that lay the same copper as one before are left out. `each` hears of
/// every suggestion as it's found, and stops the work when it says not
/// to go on (the ways done so far are kept); `done` is handed each
/// candidate as soon as it's scored.
pub fn candidates_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    let Some(page) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return Vec::new();
    };
    // Covering the whole board, for steering onto the bottom.
    let bounds = board
        .outline
        .iter()
        .fold(None::<(Pt, Pt)>, |b, p| {
            Some(match b {
                None => (*p, *p),
                Some((lo, hi)) => (
                    Pt::new(lo.x.min(p.x), lo.y.min(p.y)),
                    Pt::new(hi.x.max(p.x), hi.y.max(p.y)),
                ),
            })
        })
        .unwrap_or((Pt::ORIGIN, Pt::ORIGIN));
    let bottom = LayerPaint {
        stroke: vec![bounds.0, bounds.1],
        radius: bounds.0.distance(bounds.1) + 1.0,
        layer: CopperLayer::Bottom,
    };
    let length = |(a, b): &(End, End)| a.at.distance(b.at);
    let mut out: Vec<Candidate> = Vec::new();
    for name in ways(board.layer_count.max(1) as usize) {
        let mut order = wanted.to_vec();
        let steer = match name {
            "Longest first" => {
                order.sort_by(|a, b| length(b).total_cmp(&length(a)));
                Steer::default()
            }
            "Bottom first" => {
                order.sort_by(|a, b| length(a).total_cmp(&length(b)));
                Steer {
                    guide: None,
                    paint: Some(&bottom),
                    engine: None,
                }
            }
            _ => {
                order.sort_by(|a, b| length(a).total_cmp(&length(b)));
                Steer::default()
            }
        };
        let mut found = Vec::new();
        let mut stopped = false;
        suggest_steered(drawing, footprints, &order, steer, &mut |s| {
            found.push(s);
            stopped = !each();
            !stopped
        });
        if stopped && found.len() < order.len() {
            break;
        }
        let candidate = score(drawing, footprints, name, found);
        if !out.iter().any(|c| same_copper(c, &candidate)) {
            done(&candidate);
            out.push(candidate);
        }
    }
    out
}

/// Whether `a` and `b` lay the same copper.
fn same_copper(a: &Candidate, b: &Candidate) -> bool {
    let copper = |c: &Candidate| {
        let mut pieces: Vec<String> = c
            .suggestions
            .iter()
            .filter_map(|s| s.result.as_ref().ok())
            .flat_map(|l| {
                l.tracks
                    .iter()
                    .map(|t| format!("{:?}{:?}", t.layer, round(&t.points)))
                    .chain(l.vias.iter().map(|v| format!("via{:?}", round(&[v.at]))))
            })
            .collect();
        pieces.sort();
        pieces
    };
    copper(a) == copper(b)
}

fn round(points: &[Pt]) -> Vec<(i64, i64)> {
    points
        .iter()
        .map(|p| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64))
        .collect()
}

/// `suggestions` scored as candidate `name`.
fn score(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    name: &str,
    suggestions: Vec<Suggestion>,
) -> Candidate {
    let layings: Vec<_> = suggestions
        .iter()
        .filter_map(|s| s.result.as_ref().ok())
        .collect();
    let routed = layings.len();
    let length = layings.iter().map(|l| l.length()).sum();
    let vias = layings.iter().map(|l| l.vias.len()).sum();
    let mut laid = drawing.clone();
    for laying in &layings {
        put(&mut laid, laying);
    }
    let margin = margin(&laid, footprints, &layings);
    Candidate {
        name: name.to_string(),
        suggestions,
        routed,
        length,
        vias,
        margin,
    }
}

/// How much room the new copper in `layings` has beyond the gap it needs
/// to other nets' copper on the board in `laid` (which has it put), at
/// its closest.
fn margin(
    laid: &Drawing,
    footprints: &HashMap<String, Footprint>,
    layings: &[&crate::laid::Laying],
) -> Option<f64> {
    let page = laid.board_page_index()?;
    let board = laid.pages[page].board.as_ref()?;
    let netlist = Netlist::new(laid);
    let limits = NetLimits::new(laid, &netlist, board);
    let copper = BoardCopper::new(laid, footprints);
    let new_tracks: std::collections::HashSet<uuid::Uuid> = layings
        .iter()
        .flat_map(|l| l.tracks.iter().map(|t| t.id))
        .collect();
    let mut least: Option<f64> = None;
    let mut keep = |room: f64| least = Some(least.map_or(room, |l: f64| l.min(room)));
    for (t, track) in copper.tracks.iter().enumerate() {
        if !new_tracks.contains(&track.id) {
            continue;
        }
        let net = copper.net_of_track(t);
        let half = track.width / 2.0;
        for w in track.points.windows(2) {
            // Other nets' tracks on its layer.
            for (u, other) in copper.tracks.iter().enumerate() {
                let theirs = copper.net_of_track(u);
                if u == t || other.layer != track.layer || theirs == net {
                    continue;
                }
                for v in other.points.windows(2) {
                    let gap = segment_distance(w[0], w[1], v[0], v[1]) - half - other.width / 2.0;
                    keep(gap - limits.gap_between(net, theirs));
                }
            }
            // Other nets' pads on its layer.
            for pad in &copper.pads {
                if pad.net == net || !pad.has_layer(track.layer) {
                    continue;
                }
                let gap = pad.distance_to_segment(w[0], w[1]) - half;
                keep(gap - limits.gap_between(net, pad.net));
            }
            // Other nets' vias.
            for (v, via) in copper.vias.iter().enumerate() {
                let theirs = copper.net_of_via(v);
                if theirs == net || !via.on(track.layer) {
                    continue;
                }
                let gap = segment_distance(w[0], w[1], via.at, via.at) - half - via.diameter / 2.0;
                keep(gap - limits.gap_between(net, theirs));
            }
        }
    }
    // Only near misses matter: copper far apart has room to spare anyway.
    least.filter(|m| *m < 1.0)
}
