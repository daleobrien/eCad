//! How a route's tracks are drawn: at any angle, with arcs, in 45° pieces or
//! level and upright only. It's saved in the net classes and with each laid
//! route; [`crate::band`] draws the copper by it.

use serde::{Deserialize, Serialize};

use crate::geometry::Pt;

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
/// millimetres: what [`crate::route::square_bends`] takes as in line.
const LEVEL: f64 = 1e-3 + 1e-9;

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
}
