//! Fab profiles: who makes the board and the least they'll make, by the
//! board's layers and copper.

use serde::{Deserialize, Serialize};

use crate::board::Board;

/// Who makes the board, for its minimums.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fab {
    #[default]
    Jlcpcb,
    Pcbway,
    /// The board's own minimums ([`Board::fab_limits`]).
    Custom,
}

impl Fab {
    pub const ALL: [Fab; 3] = [Fab::Jlcpcb, Fab::Pcbway, Fab::Custom];

    pub fn name(self) -> &'static str {
        match self {
            Fab::Jlcpcb => "JLCPCB",
            Fab::Pcbway => "PCBWay",
            Fab::Custom => "Custom",
        }
    }

    /// The fab's minimums for a board of `layers` copper layers in `ounces`
    /// copper, from their published capabilities (JLCPCB's rigid-board
    /// limits; PCBWay's standard ones, with the advanced table where the
    /// standard one says nothing). These are the least they'll make, not what
    /// they recommend: check their pages before ordering.
    pub fn limits(self, layers: u32, ounces: f64) -> Option<FabLimits> {
        match self {
            Fab::Jlcpcb => Some(jlcpcb(layers, ounces)),
            Fab::Pcbway => Some(FabLimits {
                track: 0.1,
                gap: 0.1,
                drill: 0.15,
                via_diameter: 0.45,
                ring: 0.15,
                hole_gap: 0.41,
                pad_gap: 0.1,
                via_gap: 0.1,
                hole_track: 0.1,
                bare_hole: None,
                edge: 0.25,
            }),
            Fab::Custom => None,
        }
    }
}

/// JLCPCB's rigid-board minimums.
fn jlcpcb(layers: u32, ounces: f64) -> FabLimits {
    let multilayer = layers > 2;
    // Track and gap grow with the copper (thick copper is two-layer only).
    let track = match ounces {
        oz if oz <= 1.0 => {
            if multilayer {
                0.09
            } else {
                0.1
            }
        }
        oz if oz <= 2.0 => {
            if multilayer {
                0.15
            } else {
                0.16
            }
        }
        oz if oz <= 2.5 => 0.2,
        oz if oz <= 3.5 => 0.25,
        _ => 0.3,
    };
    let ring = if ounces > 1.0 {
        0.254
    } else if multilayer {
        0.15
    } else {
        0.18
    };
    FabLimits {
        track,
        gap: track,
        // Single-sided boards drill bigger.
        drill: if layers <= 1 { 0.3 } else { 0.15 },
        via_diameter: 0.25,
        ring,
        hole_gap: 0.45,
        pad_gap: 0.15,
        via_gap: 0.2,
        hole_track: 0.28,
        bare_hole: None,
        edge: 0.2,
    }
}

/// The vias the new router adds (diameter and drill, millimetres), unless
/// the fab's least are bigger.
pub(crate) const NEW_VIA: (f64, f64) = (0.6, 0.3);

/// The hole of a new route's via, on a board with the fab's limits `fab`.
pub(crate) fn via_drill(fab: &FabLimits) -> f64 {
    NEW_VIA.1.max(fab.drill)
}

/// The smallest via the board's rules allow (diameter and drill), where
/// that's smaller than `usual`: its hole as big as that leaves room for.
/// Other copper is `gap` from it, so where that and the least ring leave the
/// hole nearer than the board keeps copper from holes
/// ([`FabLimits::bare_hole`]), its ring is wider. `None` too where the board has no minimums to go by.
pub(crate) fn smallest_via(fab: &FabLimits, gap: f64, usual: (f64, f64)) -> Option<(f64, f64)> {
    if fab.via_diameter <= 0.0 || fab.drill <= 0.0 {
        return None;
    }
    let to_hole = fab.bare_hole.unwrap_or(0.0) - gap.max(fab.via_gap);
    let ring = fab.ring.max(to_hole);
    let diameter = fab.via_diameter.max(fab.drill + 2.0 * ring);
    let drill = usual.1.min(diameter - 2.0 * ring);
    (diameter < usual.0 - 1e-6).then_some((diameter, drill.max(fab.drill)))
}

/// A fab's minimums, in millimetres.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FabLimits {
    /// Narrowest track.
    pub track: f64,
    /// Least gap between tracks of different nets.
    pub gap: f64,
    /// Smallest plated hole.
    pub drill: f64,
    /// Smallest via (its copper across).
    pub via_diameter: f64,
    /// Least copper round a plated hole.
    pub ring: f64,
    /// Least gap between holes.
    pub hole_gap: f64,
    /// Least gap between pads of different nets.
    pub pad_gap: f64,
    /// Least gap between a via and a track.
    pub via_gap: f64,
    /// Least gap between a plated hole's pad and a track.
    pub hole_track: f64,
    /// Least gap between a hole with no copper of its own and any copper;
    /// `hole_track` where it isn't given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bare_hole: Option<f64>,
    /// Least gap from copper to a routed board edge.
    pub edge: f64,
}

impl FabLimits {
    /// The least gap between an unplated hole and any copper.
    pub fn to_bare_hole(&self) -> f64 {
        self.bare_hole.unwrap_or(self.hole_track)
    }
}

impl Default for FabLimits {
    fn default() -> Self {
        jlcpcb(2, 1.0)
    }
}

impl Board {
    /// The minimums the board is made to: its fab's, for its layers and
    /// copper, or its own.
    pub fn limits(&self) -> FabLimits {
        self.fab
            .limits(self.layer_count, self.copper_ounces())
            .unwrap_or(self.fab_limits)
    }

    /// The smallest via the router may use where the usual one has no room
    /// (diameter and drill), for a net with the board's own clearance;
    /// `None` when the rules leave none smaller than usual.
    pub fn smaller_via(&self) -> Option<(f64, f64)> {
        let fab = self.limits();
        let usual = (NEW_VIA.0.max(fab.via_diameter), NEW_VIA.1.max(fab.drill));
        smallest_via(&fab, self.clearance.max(fab.gap), usual)
    }

    /// The copper weight in ounces, from "1 oz", "2oz"… (1 if unreadable).
    pub fn copper_ounces(&self) -> f64 {
        let digits: String = self
            .copper_weight
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        digits
            .parse::<f64>()
            .ok()
            .filter(|oz| *oz > 0.0)
            .unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jlcpcb_minimums_follow_layers_and_copper() {
        let two = Fab::Jlcpcb.limits(2, 1.0).unwrap();
        assert_eq!((two.track, two.ring), (0.1, 0.18));
        let four = Fab::Jlcpcb.limits(4, 1.0).unwrap();
        assert_eq!((four.track, four.ring), (0.09, 0.15));
        let heavy = Fab::Jlcpcb.limits(2, 2.0).unwrap();
        assert_eq!((heavy.track, heavy.ring), (0.16, 0.254));
        assert_eq!(Fab::Jlcpcb.limits(1, 1.0).unwrap().drill, 0.3);
        assert_eq!(Fab::Custom.limits(2, 1.0), None);
        let mut board = Board {
            copper_weight: "2 oz".into(),
            ..Board::default()
        };
        assert_eq!(board.limits().track, 0.16);
        board.fab = Fab::Custom;
        board.fab_limits.track = 0.2;
        assert_eq!(board.limits().track, 0.2);
    }
}
