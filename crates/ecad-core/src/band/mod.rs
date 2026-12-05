//! The rubber band (the P4 spike): a route's topology ([`crate::topo`])
//! turned into copper. Each leg is pulled tight into the shortest path
//! through its corridor ([`pull`]), then given a style: left any-angle, or
//! redrawn in level, upright and 45° pieces where they stay clear.

mod diagonal;
mod funnel;
#[cfg(test)]
mod tests;

pub use funnel::pull;

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::route::{Router, Start};
use crate::topo::Plan;

/// How the copper is drawn.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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
            let tight = pull(leg);
            let points = match style {
                Style::AnyAngle => tight,
                Style::Diagonal => {
                    let (points, all) = diagonal::redraw(router, start, (leg.layer, half), &tight);
                    if !all {
                        problems.push("Some corners couldn't be made 45°".to_string());
                    }
                    points
                }
            };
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
    Banded {
        length: pieces.iter().map(|piece| length(&piece.points)).sum(),
        vias: plan.vias(),
        pieces,
        problems,
    }
}
