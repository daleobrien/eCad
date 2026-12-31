//! The rubber band (the P4 spike): a route's topology ([`crate::topo`])
//! turned into copper. Each leg is pulled tight into the shortest path
//! through its corridor ([`pull`]), then given a style: left any-angle, given
//! room for arcs at its bends ([`arcs`]), or redrawn in level, upright and 45° pieces, or level and upright ones only
//! ([`square`]), where they stay clear.

mod arcs;
mod diagonal;
mod funnel;
mod square;
#[cfg(test)]
mod tests;
mod turns;

pub use funnel::pull;
pub(crate) use turns::{fewer_turns, turns};

use serde::{Deserialize, Serialize};

use crate::board::CopperLayer;
use crate::geometry::path_length;
use crate::geometry::Pt;
use crate::route::{bends, square_bends, Router, Start};
use crate::topo::Plan;

/// How the copper is drawn: set for each net class (see
/// [`crate::rules::net_style`]).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// The shortest path, at any angle.
    AnyAngle,
    /// The same, its bends drawn as arcs ([`crate::corners`]), as wide as
    /// there's room for. Any track of a net in this style has them.
    Arcs,
    /// Level, upright and 45° pieces.
    #[default]
    Diagonal,
    /// Level and upright pieces only. A route that can't be drawn so isn't
    /// laid: the others would rather have a piece off their angles.
    Square,
}

/// How far off level or upright a piece may be and still count as it,
/// millimetres: what [`square_bends`] takes as in line.
const LEVEL: f64 = 1e-3 + 1e-9;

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
    pub const ALL: [Style; 4] = [Style::Square, Style::Diagonal, Style::AnyAngle, Style::Arcs];

    /// Its name, short enough for a row of choices.
    pub fn label(self) -> &'static str {
        match self {
            Style::AnyAngle => "Any",
            Style::Arcs => "Arcs",
            Style::Diagonal => "45°",
            Style::Square => "90°",
        }
    }

    /// The next of [`Style::ALL`], round to the first: for a button that
    /// steps through them.
    pub fn next(self) -> Style {
        let at = Style::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Style::ALL[(at + 1) % Style::ALL.len()]
    }

    /// Whether its pieces go at any angle.
    pub fn any_angle(self) -> bool {
        matches!(self, Style::AnyAngle | Style::Arcs)
    }

    /// Whether tracks through `points` may be laid in this style. Only
    /// [`Style::Square`] refuses any: those with a slanting piece.
    pub fn allows(self, points: &[Pt]) -> bool {
        self != Style::Square
            || points.windows(2).all(|w| {
                let by = w[1] - w[0];
                by.x.abs().min(by.y.abs()) <= LEVEL
            })
    }

    /// The ways straight from `from` to `to` in this style, one bend at most.
    pub(crate) fn ways(self, from: Pt, to: Pt) -> Vec<Vec<Pt>> {
        match self {
            Style::AnyAngle | Style::Arcs => vec![vec![to]],
            Style::Diagonal => bends(from, to),
            Style::Square => square_bends(from, to),
        }
    }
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
                problems.push(format!("Some corners couldn't be made {}", style.label()));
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
        length: pieces.iter().map(|piece| path_length(&piece.points)).sum(),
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
        Style::Arcs => (arcs::redraw(router, start, (layer, half), &tight), true),
        Style::Diagonal => diagonal::redraw(router, start, (layer, half), &tight),
        Style::Square => square::redraw(router, start, (layer, half), &tight),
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
