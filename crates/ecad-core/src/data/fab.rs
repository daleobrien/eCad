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
                plated_hole: None,
                edge: 0.25,
            }),
            Fab::Custom => None,
        }
    }

    /// The narrowest hole it cuts with a mill, millimetres, where it says:
    /// each fab's capabilities page for slots that aren't plated, 1 January
    /// 2027.
    pub(crate) fn least_cut(self) -> Option<f64> {
        match self {
            Fab::Jlcpcb => Some(1.0),
            Fab::Pcbway => Some(0.8),
            Fab::Custom => None,
        }
    }

    /// The thinnest strip of solder mask `colour` it prints between two pads
    /// in `ounces` copper, where it says: each fab's capabilities page,
    /// 2 January 2027. A custom fab has none to go by.
    fn mask_bridge(self, colour: &str, ounces: f64) -> Option<f64> {
        let colour = colour.trim().to_lowercase();
        let is = |name: &str| colour.contains(name);
        match self {
            Fab::Jlcpcb if ounces > 1.0 => Some(0.2),
            Fab::Jlcpcb => Some(if is("black") || is("white") {
                0.13
            } else {
                0.1
            }),
            // 4 mil in green, 4.5 in others, 5 in thick copper.
            Fab::Pcbway if ounces >= 2.0 => Some(0.127),
            Fab::Pcbway => Some(if is("green") { 0.1 } else { 0.114 }),
            Fab::Custom => None,
        }
    }

    /// The smaller via to use at this fab (diameter and drill), where it
    /// says what a via needs apart from a part's plated hole; else it goes by
    /// the ring ([`smallest_via`]).
    ///
    /// JLCPCB (its capabilities page, 30 December 2026): a via 0.1 mm wider
    /// than its hole, 0.15 mm preferred, and a hole under 0.3 mm costs more,
    /// at any size of via for one of 0.15 mm. So the hole stays the usual
    /// 0.3 mm. Thick copper wants a wider ring, so it has none.
    fn small_via(self, layers: u32, ounces: f64) -> Option<(f64, f64)> {
        let known = self == Fab::Jlcpcb && layers > 1 && ounces <= 1.0;
        known.then_some((if layers > 2 { 0.45 } else { 0.5 }, 0.3))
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
        plated_hole: None,
        edge: 0.2,
    }
}

/// The vias eCad adds (diameter and drill, millimetres), unless the board's
/// least are bigger ([`Board::new_via`]).
const NEW_VIA: (f64, f64) = (0.6, 0.3);

/// A new via's diameter and drill by the minimums `fab`, with no less than
/// `ring` of copper round its hole.
pub(crate) fn new_via(fab: &FabLimits, ring: f64) -> (f64, f64) {
    let drill = via_drill(fab);
    let least = fab.via_diameter.max(drill + 2.0 * ring);
    (NEW_VIA.0.max(least), drill)
}

/// The hole of a new route's via, on a board with the fab's limits `fab`.
pub(crate) fn via_drill(fab: &FabLimits) -> f64 {
    NEW_VIA.1.max(fab.drill)
}

/// The smallest via the board's rules allow (diameter and drill), where
/// that's smaller than `usual`: its hole as big as that leaves room for.
/// Other copper is `gap` from it, so where that and the least ring leave the
/// hole nearer than the board keeps copper from holes
/// ([`FabLimits::plated_hole`]), its ring is wider. `None` too where the board has no minimums to go by.
/// It's `own` where the fab has one of its own ([`Board::fab_small_via`]).
pub(crate) fn smallest_via(
    fab: &FabLimits,
    own: Option<(f64, f64)>,
    gap: f64,
    usual: (f64, f64),
) -> Option<(f64, f64)> {
    if own.is_some() {
        return own.filter(|own| own.0 < usual.0 - 1e-6);
    }
    if fab.via_diameter <= 0.0 || fab.drill <= 0.0 {
        return None;
    }
    let to_hole = fab.plated_hole.unwrap_or(0.0) - gap.max(fab.via_gap);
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
    /// Least gap between a plated hole's edge, a pad's or a via's, and other
    /// nets' copper, whatever its ring; none where it isn't given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plated_hole: Option<f64>,
    /// Least gap from copper to a routed board edge.
    pub edge: f64,
}

impl FabLimits {
    /// The least gap between an unplated hole and any copper.
    pub fn to_bare_hole(&self) -> f64 {
        self.bare_hole.unwrap_or(self.hole_track)
    }

    /// The gap copper with a plated hole needs from other nets' copper for
    /// its hole to be [`Self::plated_hole`] from it, with `ring` of copper
    /// round the hole at its narrowest.
    pub(crate) fn past_ring(&self, ring: f64) -> f64 {
        let hole = self.plated_hole.unwrap_or(0.0);
        (hole - ring.max(0.0)).max(0.0)
    }
}

impl Default for FabLimits {
    fn default() -> Self {
        jlcpcb(2, 1.0)
    }
}

/// How thick an ounce of copper is, micrometres.
pub(crate) const OUNCE_MICRONS: f64 = 35.0;

/// The copper weights to pick from, ounces: 35, 70 and 105 µm.
pub const COPPER_WEIGHTS: [f64; 3] = [1.0, 2.0, 3.0];

/// How thick `ounces` copper is, micrometres, to a tenth (half an ounce's 17.5).
pub fn copper_microns(ounces: f64) -> f64 {
    (ounces * OUNCE_MICRONS * 10.0).round() / 10.0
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
        let gap = self.clearance.max(fab.gap);
        smallest_via(&fab, self.fab_small_via(), gap, self.new_via())
    }

    /// The thinnest strip of solder mask its fab prints between two pads,
    /// if it says.
    pub(crate) fn fab_mask_bridge(&self) -> Option<f64> {
        self.fab
            .mask_bridge(&self.mask_colour, self.copper_ounces())
    }

    /// The least copper round a via's hole. [`FabLimits::ring`] is for a
    /// part's holes: JLCPCB takes a via 0.1 mm wider than its hole, and PCBWay
    /// says 0.15 mm for vias too (their capabilities pages, 2 January 2027).
    pub(crate) fn least_via_ring(&self) -> f64 {
        match self.fab {
            Fab::Jlcpcb => 0.05,
            Fab::Pcbway => 0.15,
            Fab::Custom => self.limits().ring,
        }
    }

    /// How near a hole with no copper of its own a pad may be. JLCPCB says
    /// 0.2 mm (its capabilities page, 2 January 2027), less than
    /// [`FabLimits::to_bare_hole`], which tracks and pours keep.
    pub(crate) fn least_to_bare_hole(&self) -> f64 {
        match self.fab {
            Fab::Jlcpcb => 0.2,
            Fab::Pcbway | Fab::Custom => self.limits().to_bare_hole(),
        }
    }

    /// The fab's own smaller via for this board, if it says what one needs.
    pub(crate) fn fab_small_via(&self) -> Option<(f64, f64)> {
        self.fab.small_via(self.layer_count, self.copper_ounces())
    }

    /// The diameter and drill of a via eCad adds: 0.6 mm with a 0.3 mm
    /// hole, or bigger where the board's least via, hole or ring is. A fab's
    /// ring isn't counted: it's for a part's plated holes, and JLCPCB says
    /// apart what a via needs (0.1 mm more than its hole).
    pub fn new_via(&self) -> (f64, f64) {
        let limits = self.limits();
        let ring = match self.fab {
            Fab::Custom => limits.ring,
            Fab::Jlcpcb | Fab::Pcbway => 0.0,
        };
        new_via(&limits, ring)
    }

    /// The copper weight in ounces, from "1 oz", "2oz", "35 µm", "70um"…
    /// (ounces with no unit; 1 if unreadable).
    pub fn copper_ounces(&self) -> f64 {
        let text = self.copper_weight.trim();
        let digits = text
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(text.len());
        let (number, unit) = text.split_at(digits);
        // The micro sign, the Greek letter it's often typed as, or a u.
        let microns = ["µm", "μm", "um"].contains(&unit.trim().to_lowercase().as_str());
        number
            .parse::<f64>()
            .ok()
            .filter(|n| *n > 0.0)
            .map_or(1.0, |n| if microns { n / OUNCE_MICRONS } else { n })
    }

    /// Make each copper layer `ounces`. It's written in ounces, as an eCad
    /// from before drawing revision 13 takes any number as ounces.
    pub fn set_copper_ounces(&mut self, ounces: f64) {
        self.copper_weight = format!("{ounces} oz");
    }

    /// How thick each copper layer is, as shown: "35 µm".
    pub fn copper_thickness(&self) -> String {
        format!("{} µm", copper_microns(self.copper_ounces()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_via_at_jlcpcb_keeps_the_hole_that_costs_no_more() {
        let mut board = Board::default();
        assert_eq!(board.smaller_via(), Some((0.5, 0.3)));
        board.layer_count = 4;
        assert_eq!(board.smaller_via(), Some((0.45, 0.3)));
        board.layer_count = 2;
        board.copper_weight = "2 oz".into();
        assert_eq!(board.smaller_via(), None);
        // The board's own minimums go by its ring.
        board.fab = Fab::Custom;
        board.fab_limits = FabLimits {
            via_diameter: 0.4,
            drill: 0.2,
            ring: 0.1,
            ..FabLimits::default()
        };
        assert_eq!(board.smaller_via(), Some((0.4, 0.2)));
    }

    #[test]
    fn a_new_via_has_the_boards_own_least_ring() {
        let mut board = Board::default();
        // JLCPCB's 0.18 mm ring is for a part's plated holes.
        assert_eq!(board.new_via(), (0.6, 0.3));
        board.fab = Fab::Custom;
        let mut size = |via_diameter: f64, drill: f64, ring: f64| {
            board.fab_limits = FabLimits {
                via_diameter,
                drill,
                ring,
                ..FabLimits::default()
            };
            let (diameter, drill) = board.new_via();
            let round = |v: f64| (v * 1e6).round() / 1e6;
            (round(diameter), round(drill))
        };
        assert_eq!(size(0.4, 0.2, 0.1), (0.6, 0.3));
        assert_eq!(size(0.6, 0.3, 0.2), (0.7, 0.3));
        assert_eq!(size(0.5, 0.5, 0.5), (1.5, 0.5));
        assert_eq!(size(0.9, 0.3, 0.2), (0.9, 0.3));
    }

    #[test]
    fn copper_is_shown_in_micrometres() {
        let mut board = Board::default();
        assert_eq!(board.copper_thickness(), "35 µm");
        for (weight, shown) in [("0.5 oz", "17.5 µm"), ("2oz", "70 µm"), ("", "35 µm")] {
            board.copper_weight = weight.into();
            assert_eq!(board.copper_thickness(), shown);
        }
    }

    #[test]
    fn copper_is_read_in_either_unit() {
        let mut board = Board::default();
        // The micro sign and the Greek mu are different characters.
        for weight in [
            "2 oz",
            "2OZ",
            "2",
            "70 \u{b5}m",
            "70\u{3bc}m",
            " 70 um ",
            "70 UM",
        ] {
            board.copper_weight = weight.into();
            assert_eq!(board.copper_ounces(), 2.0, "{weight}");
            assert_eq!(board.limits().track, 0.16, "{weight}");
        }
        for unreadable in ["", "thick", "0 µm", "µm"] {
            board.copper_weight = unreadable.into();
            assert_eq!(board.copper_ounces(), 1.0, "{unreadable}");
        }
        for ounces in COPPER_WEIGHTS {
            board.set_copper_ounces(ounces);
            assert_eq!(board.copper_ounces(), ounces);
        }
        assert_eq!(board.copper_weight, "3 oz");
    }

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
