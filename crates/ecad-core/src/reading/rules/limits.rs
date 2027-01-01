//! Each net's rules by net index, for checking the board's copper.

use crate::fast_hash::{FastMap, FastSet};

use super::{
    class_narrow_ends, class_style, guessed_base, net_rules, new_via, smallest_via, via_drill,
    FabLimits, NarrowEnds,
};
use crate::board::Board;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::track_style::Style;
use crate::tuning;

/// The least a pad's own clearance counts for, millimetres: one of nothing on
/// a board with no least gap still isn't to be touched.
const LEAST_OWN: f64 = 0.01;

/// Each net's track width and clearance, by net index (as in
/// [`Netlist::nets`]), for checking the board's copper.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetLimits {
    width: FastMap<usize, f64>,
    gap: FastMap<usize, f64>,
    /// How narrow nets' tracks may be at tight pads, for those that may.
    narrow: FastMap<usize, NarrowEnds>,
    /// Nets whose vias stay the usual size: those (or whose class) said to
    /// keep their full width at tight pads, those with a current set, and
    /// differential pairs'.
    full_vias: FastSet<usize>,
    /// Whether vias may be smaller than usual at all
    /// ([`Board::small_vias`], or `tuning.small_via.on`).
    small_vias: bool,
    /// Whether the board has the layers for a via at all.
    pub(crate) vias: bool,
    /// Nets whose tracks' bends are arcs ([`Style::Arcs`]).
    arcs: FastSet<usize>,
    /// Differential pairs' own gaps, by their nets, lower first.
    pair_gap: FastMap<(usize, usize), f64>,
    /// For copper on no net.
    fallback_gap: f64,
    /// The fab's minimums.
    pub fab: FabLimits,
    /// A new via's diameter and drill ([`Board::new_via`]).
    pub(crate) new_via: (f64, f64),
    /// The fab's own smaller via, if it has one ([`Board::fab_small_via`]).
    fab_small_via: Option<(f64, f64)>,
}

impl NetLimits {
    pub fn new(drawing: &Drawing, netlist: &Netlist, board: &Board) -> NetLimits {
        let fab = board.limits();
        let mut limits = NetLimits {
            fallback_gap: board.clearance.max(fab.gap),
            vias: board.layer_count > 1,
            small_vias: board.small_vias || tuning::current().small_via.on,
            fab,
            new_via: board.new_via(),
            fab_small_via: board.fab_small_via(),
            ..NetLimits::default()
        };
        for (index, net) in netlist.nets.iter().enumerate() {
            let rules = net_rules(drawing, board, &net.name, guessed_base(drawing, net));
            limits.width.insert(index, rules.track_width.value);
            limits.gap.insert(index, rules.clearance.value);
            if let Some(narrow) = rules.narrow_ends {
                limits.narrow.insert(index, narrow);
            }
            if class_style(drawing, &rules.class) == Style::Arcs {
                limits.arcs.insert(index);
            }
            let props = drawing.net_props(&net.name);
            let may = props
                .narrow_ends
                .unwrap_or_else(|| class_narrow_ends(drawing, &rules.class));
            if !may || props.current.is_some() {
                limits.full_vias.insert(index);
            }
        }
        for (a, b) in crate::lengths::pairs(drawing, netlist) {
            // The other side of a pair may not say it's in one.
            limits.narrow.remove(&a);
            limits.narrow.remove(&b);
            limits.full_vias.extend([a, b]);
            let set = |n: usize| drawing.net_props(&netlist.nets[n].name).pair_gap;
            let gap = match (set(a), set(b)) {
                (Some(x), Some(y)) => Some(x.max(y)),
                (x, y) => x.or(y),
            };
            if let Some(gap) = gap.filter(|g| *g > 0.0) {
                limits.set_pair_gap(a, b, gap);
            }
        }
        limits
    }

    /// Every net the same gap, `gap`, with the fab's minimums `fab`.
    pub fn uniform(gap: f64, fab: FabLimits) -> NetLimits {
        NetLimits {
            fallback_gap: gap,
            vias: true,
            fab,
            new_via: new_via(&fab, 0.0),
            ..NetLimits::default()
        }
    }

    /// Nets `a` and `b`, a differential pair, kept `gap` apart (no less
    /// than the fab's least gap), whatever their clearances.
    pub fn set_pair_gap(&mut self, a: usize, b: usize, gap: f64) {
        self.pair_gap
            .insert((a.min(b), a.max(b)), gap.max(self.fab.gap));
    }

    /// The gap a differential pair's nets `a` and `b` have of their own.
    pub fn pair_gap(&self, a: usize, b: usize) -> Option<f64> {
        self.pair_gap.get(&(a.min(b), a.max(b))).copied()
    }

    /// The other net of net `net`'s differential pair, if it's in one with
    /// a gap of its own.
    pub fn partner(&self, net: usize) -> Option<usize> {
        self.pair_gap
            .keys()
            .filter_map(|&(a, b)| {
                if a == net {
                    Some(b)
                } else if b == net {
                    Some(a)
                } else {
                    None
                }
            })
            .min()
    }

    /// Whether net `net`'s tracks have arcs for bends, whatever the board's
    /// Corners say.
    pub fn arcs(&self, net: Option<usize>) -> bool {
        net.is_some_and(|net| self.arcs.contains(&net))
    }

    /// Whether any net's do.
    pub fn any_arcs(&self) -> bool {
        !self.arcs.is_empty()
    }

    /// Net `net`'s bends made arcs, for tests.
    #[cfg(test)]
    pub(crate) fn set_arcs(&mut self, net: usize) {
        self.arcs.insert(net);
    }

    /// Net `net`'s clearance set to `gap`, for tests.
    #[cfg(test)]
    pub(crate) fn set_gap(&mut self, net: usize, gap: f64) {
        self.gap.insert(net, gap);
    }

    /// The widest gap any two pieces of copper need: the largest net's, or
    /// the fab's for holes, vias or pads if that's more.
    pub fn widest_gap(&self) -> f64 {
        self.gap
            .values()
            .chain(self.pair_gap.values())
            .copied()
            .fold(self.fallback_gap, f64::max)
            .max(self.fab.hole_track)
            .max(self.fab.to_bare_hole())
            .max(self.fab.plated_hole.unwrap_or(0.0))
            .max(self.fab.via_gap)
            .max(self.fab.pad_gap)
    }

    /// The gap a new via `radius` round needs from other nets' copper for its
    /// hole to be far enough from it ([`FabLimits::plated_hole`]). One
    /// smaller than usual was sized to need none ([`super::smallest_via`]).
    pub(crate) fn past_new_via(&self, radius: f64) -> f64 {
        if radius < self.new_via.0 / 2.0 - 1e-6 {
            return 0.0;
        }
        self.fab.past_ring(radius - via_drill(&self.fab) / 2.0)
    }

    /// The least gap between copper on nets `a` and `b` where `own` is what a
    /// pad's own clearance asks for ([`crate::footprint::Pad::clearance`]):
    /// that in place of the nets', but no less than the board's least gap.
    /// [`Self::gap_between`] where the pad has none.
    pub fn gap_by_pad(&self, a: Option<usize>, b: Option<usize>, own: Option<f64>) -> f64 {
        match own {
            Some(own) => own.max(self.fab.gap).max(LEAST_OWN),
            None => self.gap_between(a, b),
        }
    }

    /// The track width net `net` wants, if it's a net.
    pub fn width(&self, net: Option<usize>) -> Option<f64> {
        net.and_then(|net| self.width.get(&net).copied())
    }

    /// How narrow net `net`'s tracks may be at a tight pad, if they may.
    pub fn narrow_ends(&self, net: Option<usize>) -> Option<NarrowEnds> {
        net.and_then(|net| self.narrow.get(&net).copied())
    }

    /// Whether net `net`'s vias may be smaller than usual where nothing else
    /// makes a connection.
    fn small_vias(&self, net: usize) -> bool {
        self.small_vias && !self.full_vias.contains(&net)
    }

    /// The smallest via net `net` may have (diameter and drill), if it may
    /// have one smaller than `usual`.
    pub(crate) fn smallest_via(&self, net: usize, usual: (f64, f64)) -> Option<(f64, f64)> {
        let gap = self.gap(Some(net));
        self.small_vias(net)
            .then(|| smallest_via(&self.fab, self.fab_small_via, gap, usual))
            .flatten()
    }

    /// The least gap round copper on net `net`.
    pub fn gap(&self, net: Option<usize>) -> f64 {
        net.and_then(|net| self.gap.get(&net).copied())
            .unwrap_or(self.fallback_gap)
    }

    /// The least gap between copper on nets `a` and `b`: a differential
    /// pair's own gap, else the larger of the two nets' clearances.
    pub fn gap_between(&self, a: Option<usize>, b: Option<usize>) -> f64 {
        if let (Some(a), Some(b)) = (a, b) {
            if let Some(gap) = self.pair_gap(a, b) {
                return gap;
            }
        }
        self.gap(a).max(self.gap(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_keeps_its_own_gap_between_its_nets_only() {
        let fab = FabLimits::default();
        let mut limits = NetLimits::uniform(0.2, fab);
        limits.set_pair_gap(1, 0, 0.12);
        assert_eq!(limits.gap_between(Some(0), Some(1)), 0.12f64.max(fab.gap));
        assert_eq!(limits.gap_between(Some(1), Some(0)), 0.12f64.max(fab.gap));
        assert_eq!(limits.gap_between(Some(0), Some(2)), 0.2);
        assert_eq!(limits.gap_between(Some(0), None), 0.2);
        // No closer than the fab can make.
        limits.set_pair_gap(0, 1, 0.0001);
        assert_eq!(limits.pair_gap(0, 1), Some(fab.gap));
        // A wide one widens the search.
        limits.set_pair_gap(0, 1, 5.0);
        assert!(limits.widest_gap() >= 5.0);
    }

    #[test]
    fn a_pads_own_gap_is_in_place_of_its_nets() {
        let fab = FabLimits {
            gap: 0.1,
            ..FabLimits::default()
        };
        let limits = NetLimits::uniform(0.2, fab);
        let gap = |own| limits.gap_by_pad(Some(0), Some(1), own);
        assert_eq!(gap(None), 0.2);
        assert_eq!((gap(Some(1.5)), gap(Some(0.15))), (1.5, 0.15));
        // No closer than the board allows, and never touching.
        assert_eq!(gap(Some(0.05)), 0.1);
        let none = FabLimits { gap: 0.0, ..fab };
        let limits = NetLimits::uniform(0.2, none);
        assert_eq!(limits.gap_by_pad(None, None, Some(0.0)), LEAST_OWN);
    }

    #[test]
    fn a_pairs_gap_comes_from_either_net() {
        use crate::geometry::Pt;
        use crate::model::{Part, Primitive, PrimitiveKind};
        use crate::net_props::NetProps;
        let label = |name: &str, x: f64| {
            let mut item = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(x, 0.0)]);
            item.text = name.into();
            Part::new(vec![item], None)
        };
        let mut d = Drawing::new_drawing();
        d.pages[0].parts = vec![label("DP", 0.0), label("DM", 50.0), label("CLK", 100.0)];
        d.set_net_props(
            "DP",
            NetProps {
                pair_with: Some("DM".into()),
                ..NetProps::default()
            },
        );
        d.set_net_props(
            "DM",
            NetProps {
                pair_gap: Some(0.3),
                ..NetProps::default()
            },
        );
        let netlist = Netlist::new(&d);
        let index = |name: &str| netlist.nets.iter().position(|n| n.name == name);
        let (dp, dm, clk) = (index("DP"), index("DM"), index("CLK"));
        let limits = NetLimits::new(&d, &netlist, &Board::default());
        assert_eq!(limits.gap_between(dp, dm), 0.3);
        assert_eq!(
            limits.gap_between(dp, clk),
            limits.gap(dp).max(limits.gap(clk))
        );
    }
}
