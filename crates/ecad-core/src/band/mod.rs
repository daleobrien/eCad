//! The rubber band (the P4 spike): a route's topology ([`crate::topo`])
//! turned into copper. Each leg is pulled tight into the shortest path
//! through its corridor ([`pull`]), then given a style: left any-angle, or
//! redrawn in level, upright and 45° pieces where they stay clear.

mod diagonal;
mod funnel;
#[cfg(test)]
mod tests;

pub use funnel::pull;

use serde::{Deserialize, Serialize};

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::route::{Router, Start};
use crate::topo::Plan;

/// How the copper is drawn: set for each net class (see
/// [`crate::rules::net_style`]).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// The shortest path, at any angle.
    AnyAngle,
    /// Level, upright and 45° pieces.
    #[default]
    Diagonal,
}

/// One layer's piece of a banded route: its corners, start to end.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub layer: CopperLayer,
    pub points: Vec<Pt>,
}

/// A route's copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Banded {
    pub pieces: Vec<Piece>,
    pub vias: Vec<Pt>,
    /// Its length, millimetres, not counting vias.
    pub length: f64,
    /// What isn't right with it, in plain words (empty when it's clear).
    pub problems: Vec<String>,
}

impl Style {
    pub const ALL: [Style; 2] = [Style::Diagonal, Style::AnyAngle];

    /// Its name, short enough for a row of choices.
    pub fn label(self) -> &'static str {
        match self {
            Style::AnyAngle => "Any",
            Style::Diagonal => "45°",
        }
    }
}

/// The length of the path through `points`.
pub fn length(points: &[Pt]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// `plan` as copper in `style`, for a route started on `start`, `half` its
/// width either side, checked against the copper `router` knows.
pub fn band(router: &Router, start: Start, half: f64, plan: &Plan, style: Style) -> Banded {
    let mut problems = Vec::new();
    let pieces: Vec<Piece> = plan
        .legs
        .iter()
        .map(|leg| {
            let (points, all) = finish(router, start, (leg.layer, half), pull(leg), style);
            if !all {
                problems.push("Some corners couldn't be made 45°".to_string());
            }
            Piece {
                layer: leg.layer,
                points,
            }
        })
        .collect();
    for piece in &pieces {
        let Some((&from, rest)) = piece.points.split_first() else {
            continue;
        };
        let end = *piece.points.last().unwrap_or(&from);
        if let Some(clash) = router.in_the_way(start, piece.layer, half, from, rest, end) {
            problems.push(router.reason(&clash));
        }
    }
    problems.dedup();
    banded(pieces, plan.vias(), problems)
}

/// A banded route of `pieces` and `vias`, with its length.
pub(crate) fn banded(pieces: Vec<Piece>, vias: Vec<Pt>, problems: Vec<String>) -> Banded {
    Banded {
        length: pieces.iter().map(|piece| length(&piece.points)).sum(),
        vias,
        pieces,
        problems,
    }
}

/// A tight any-angle path on `layer`, `half` either side, given `style`,
/// and whether every piece could take it.
pub fn finish(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    tight: Vec<Pt>,
    style: Style,
) -> (Vec<Pt>, bool) {
    match style {
        Style::AnyAngle => (tight, true),
        Style::Diagonal => diagonal::redraw(router, start, (layer, half), &tight),
    }
}

/// `points` on `layer`, `half` either side, with every corner that can go
/// taken out: from each corner, straight on to the furthest one that's
/// clear of copper and the board's edge. For a path through points that were pushed about (a re-flow).
pub fn tighten(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    points: &[Pt],
) -> Vec<Pt> {
    let Some((&first, _)) = points.split_first() else {
        return Vec::new();
    };
    let end = *points.last().unwrap_or(&first);
    let mut out = vec![first];
    let mut i = 0;
    while i + 1 < points.len() {
        let from = points[i];
        let j = (i + 2..points.len())
            .rev()
            .find(|&j| {
                router
                    .in_the_way(start, layer, half, from, &[points[j]], end)
                    .is_none()
                    && router.clear_of_edge(half, from, &[points[j]])
            })
            .unwrap_or(i + 1);
        out.push(points[j]);
        i = j;
    }
    out
}
