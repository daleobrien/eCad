//! What a run may do to the board ([`Scope`]): which connections it may
//! route, which routes it may take up, and whether pins may swap. Without
//! one it's the whole board: everything open, every route the router laid,
//! and pins too.
//!
//! Connections are asked for as they stand on the board given, but moves
//! change which pads the ratsnest joins. So what's kept is the goal: the
//! pads that would be joined with those connections made
//! ([`Goal`]). A connection on any later board may be routed when both its
//! pads are among the same ones.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board_copper::BoardCopper;
use crate::connections::End;

/// What a run may do.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    /// The connections to route; `None` for all that are open.
    pub wanted: Option<Vec<(End, End)>>,
    /// Only the routes these tracks and vias are part of may be taken up
    /// (and what's laid since); `None` for every route the router laid.
    pub routes: Option<HashSet<Uuid>>,
    /// Whether Route begins by taking those up, or goes round them.
    pub afresh: bool,
    /// Whether pins and gates may swap.
    pub swaps: bool,
}

impl Default for Scope {
    /// The whole board.
    fn default() -> Self {
        Self {
            wanted: None,
            routes: None,
            afresh: true,
            swaps: true,
        }
    }
}

/// The pads to be joined, as sets: each pad's, by a number.
pub(super) struct Goal(HashMap<(Uuid, usize), usize>);

impl Goal {
    /// What `copper` joins, and `wanted` made.
    pub fn new(copper: &BoardCopper, wanted: &[(End, End)]) -> Self {
        let mut of: HashMap<(Uuid, usize), usize> = copper
            .pads
            .iter()
            .zip(&copper.group)
            .map(|(pad, group)| ((pad.placement, pad.index), *group))
            .collect();
        for (from, to) in wanted {
            let set = |end: &End| of.get(&(end.placement, end.pad)).copied();
            if let (Some(a), Some(b)) = (set(from), set(to)) {
                of.values_mut().filter(|s| **s == b).for_each(|s| *s = a);
            }
        }
        Self(of)
    }

    /// Whether joining `from` to `to` is part of it.
    pub fn wants(&self, from: &End, to: &End) -> bool {
        let set = |end: &End| self.0.get(&(end.placement, end.pad));
        set(from).is_some_and(|a| set(to) == Some(a))
    }
}
