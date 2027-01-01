//! Smaller vias: a connection with no way with the board's usual via, tried
//! again with the smallest its own rules allow (its least via, hole and
//! ring, [`NetLimits::smallest_via`]), and never smaller. Tried where narrow ends
//! ([`super::neck`]) are: last, after rip-up, so it takes no room others
//! need, and not on a net that keeps its full size
//! ([`NetLimits::small_vias`]). Off unless the run's board says so
//! ([`Board::small_vias`](crate::board::Board::small_vias)) or
//! `tuning.small_via.on` does. A small via can cost more to make, so it's
//! only for what has no other way.

use super::neck::may_narrow;
use crate::request::Setup;
use crate::rules::NetLimits;

/// `setup` with the board's smallest via, if that's smaller than its own
/// and net `net` may have it.
pub(crate) fn small(limits: &NetLimits, setup: &Setup, net: usize) -> Option<Setup> {
    let via = limits.smallest_via(net, setup.via)?;
    Some(Setup {
        via,
        ..setup.clone()
    })
}

/// Whether a connection of net `net` with no way may be given one by a last
/// resort: [`may_give`], or a via nearer its own net's pad
/// ([`crate::route::Router::crowding`]), which a one-layer board can't have.
pub(crate) fn has_last_resort(limits: &NetLimits, net: usize) -> bool {
    let topo = &crate::tuning::current().topo;
    (limits.vias && topo.pad_gap_least < topo.pad_gap - 1e-6) || may_give(limits, net)
}

/// Whether a connection of net `net` with no way may be given one by
/// bending its usual sizes: narrow ends, or a smaller via.
pub(crate) fn may_give(limits: &NetLimits, net: usize) -> bool {
    may_narrow(limits, net) || limits.smallest_via(net, limits.new_via).is_some()
}
