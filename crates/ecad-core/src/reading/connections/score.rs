//! Scoring a small change to the board (a pin swap, a part nudged) on its
//! ratsnest: how routable it leaves the board, working out again only the
//! nets the change touches.

use std::collections::HashSet;

use super::{crossings::crossing, Routability};
use crate::board_copper::{BoardCopper, RatsnestLine};

/// The board's ratsnest as it is, to score changes against.
pub(crate) struct Score {
    lines: Vec<RatsnestLine>,
    pub(crate) before: Routability,
}

impl Score {
    pub(crate) fn new(copper: &BoardCopper) -> Self {
        let lines = copper.unrouted();
        let before = Routability {
            unrouted: lines.len(),
            crossings: crossings(&lines, &lines, true),
            length: length(&lines),
        };
        Self { lines, before }
    }

    /// How routable `changed` (the board's copper with only `nets`'
    /// pads changed) is, and its ratsnest lines for those nets.
    pub(crate) fn after(
        &self,
        changed: &BoardCopper,
        nets: &HashSet<usize>,
    ) -> (Routability, Vec<RatsnestLine>) {
        let (old, kept): (Vec<RatsnestLine>, Vec<RatsnestLine>) =
            self.lines.iter().partition(|l| nets.contains(&l.net));
        let new = changed.unrouted_of(Some(nets));
        let before = self.before;
        let after = Routability {
            unrouted: before.unrouted - old.len() + new.len(),
            crossings: before.crossings
                - crossings(&old, &kept, false)
                - crossings(&old, &old, true)
                + crossings(&new, &kept, false)
                + crossings(&new, &new, true),
            length: before.length - length(&old) + length(&new),
        };
        (after, new)
    }

    /// Whether `after` is better: fewer crossings, or as few and shorter by
    /// `shorter` millimetres or more.
    pub(crate) fn better(&self, after: Routability, shorter: f64) -> bool {
        Self::better_than(self.before, after, shorter)
    }

    /// [`Score::better`] than `before`, not the board as it is.
    pub(crate) fn better_than(before: Routability, after: Routability, shorter: f64) -> bool {
        after.crossings < before.crossings
            || (after.crossings == before.crossings && after.length < before.length - shorter)
    }
}

/// How many of `a` cross lines of `b` on other nets (each pair once when
/// `a` and `b` are the same lines).
fn crossings(a: &[RatsnestLine], b: &[RatsnestLine], same: bool) -> usize {
    let mut n = 0;
    for (i, x) in a.iter().enumerate() {
        let others = if same { &b[i + 1..] } else { b };
        n += others
            .iter()
            .filter(|y| x.net != y.net && crossing(x.from, x.to, y.from, y.to).is_some())
            .count();
    }
    n
}

fn length(lines: &[RatsnestLine]) -> f64 {
    lines.iter().map(|l| l.from.distance(l.to)).sum()
}
