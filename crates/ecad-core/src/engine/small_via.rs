//! Smaller vias: a connection with no way with the board's usual via, tried
//! again with the smallest its own rules allow (its least via, hole and
//! ring, [`smallest_via`]), and never smaller. Tried where narrow ends
//! ([`super::neck`]) are: last, after rip-up, so it takes no room others
//! need, and not on a net that keeps its full size
//! ([`NetLimits::small_vias`]). Off unless `tuning.small_via.on`. A small via can cost more to
//! make, so it's only for what has no other way.

use super::neck::may_narrow;
use crate::request::Setup;
use crate::rules::{smallest_via, NetLimits, NEW_VIA};
use crate::tuning;

/// `setup` with the board's smallest via, if that's smaller than its own
/// and net `net` may have it.
pub(crate) fn small(limits: &NetLimits, setup: &Setup, net: usize) -> Option<Setup> {
    let on = tuning::current().small_via.on && limits.small_vias(net);
    let via = on
        .then(|| smallest_via(&limits.fab, limits.gap(Some(net)), setup.via))
        .flatten()?;
    Some(Setup {
        via,
        ..setup.clone()
    })
}

/// Whether a connection of net `net` with no way may be given one by
/// bending its usual sizes: narrow ends, or a smaller via.
pub(crate) fn may_give(limits: &NetLimits, net: usize) -> bool {
    let smaller = || {
        let fab = &limits.fab;
        let usual = (NEW_VIA.0.max(fab.via_diameter), NEW_VIA.1.max(fab.drill));
        tuning::current().small_via.on
            && limits.small_vias(net)
            && smallest_via(fab, limits.gap(Some(net)), usual).is_some()
    };
    may_narrow(limits, net) || smaller()
}
