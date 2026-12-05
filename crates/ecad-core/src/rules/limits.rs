//! Each net's rules by net index, for checking the board's copper.

use std::collections::HashMap;

use super::{guessed_base, net_rules, FabLimits};
use crate::board::Board;
use crate::model::Drawing;
use crate::netlist::Netlist;

/// Each net's track width and clearance, by net index (as in
/// [`Netlist::nets`]), for checking the board's copper.
#[derive(Clone, Debug, Default)]
pub struct NetLimits {
    width: HashMap<usize, f64>,
    gap: HashMap<usize, f64>,
    /// For copper on no net.
    fallback_gap: f64,
    /// The fab's minimums.
    pub fab: FabLimits,
}

impl NetLimits {
    pub fn new(drawing: &Drawing, netlist: &Netlist, board: &Board) -> NetLimits {
        let fab = board.limits();
        let mut limits = NetLimits {
            fallback_gap: board.clearance.max(fab.gap),
            fab,
            ..NetLimits::default()
        };
        for (index, net) in netlist.nets.iter().enumerate() {
            let rules = net_rules(drawing, board, &net.name, guessed_base(drawing, net));
            limits.width.insert(index, rules.track_width.value);
            limits.gap.insert(index, rules.clearance.value);
        }
        limits
    }

    /// Every net the same gap, `gap`, with the fab's minimums `fab`.
    pub fn uniform(gap: f64, fab: FabLimits) -> NetLimits {
        NetLimits {
            fallback_gap: gap,
            fab,
            ..NetLimits::default()
        }
    }

    /// The widest gap any two pieces of copper need: the largest net's, or
    /// the fab's for holes, vias or pads if that's more.
    pub fn widest_gap(&self) -> f64 {
        self.gap
            .values()
            .copied()
            .fold(self.fallback_gap, f64::max)
            .max(self.fab.hole_track)
            .max(self.fab.via_gap)
            .max(self.fab.pad_gap)
    }

    /// The track width net `net` wants, if it's a net.
    pub fn width(&self, net: Option<usize>) -> Option<f64> {
        net.and_then(|net| self.width.get(&net).copied())
    }

    /// The least gap round copper on net `net`.
    pub fn gap(&self, net: Option<usize>) -> f64 {
        net.and_then(|net| self.gap.get(&net).copied())
            .unwrap_or(self.fallback_gap)
    }

    /// The least gap between copper on nets `a` and `b`: the larger of the
    /// two nets' clearances.
    pub fn gap_between(&self, a: Option<usize>, b: Option<usize>) -> f64 {
        self.gap(a).max(self.gap(b))
    }
}
