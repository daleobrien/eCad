//! The connections still to make on the board, for the PCB's Connections
//! list and the bundled ratsnest: each connection and its length, bundles of
//! connections running between the same two footprints, where connections
//! cross, and how crowded each part of the board is.
//!
//! Built from [`BoardCopper::unrouted`], so a connection is one line of the
//! ratsnest: the shortest way to join two pieces of a net not yet joined.

mod bundles;
mod congestion;
mod crossings;
mod score;
#[cfg(test)]
mod tests;

pub use bundles::Bundle;
pub use congestion::Congestion;
pub(crate) use score::Score;

use uuid::Uuid;

use crate::board_copper::BoardCopper;
use crate::geometry::Pt;

/// One end of a connection: a pad of a placed footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub placement: Uuid,
    /// The pad's index in its footprint.
    pub pad: usize,
    pub reference: String,
    pub number: i32,
    /// Where the pad is, in board millimetres.
    pub at: Pt,
}

impl End {
    /// The pad as "R4.2": its footprint's reference and its number.
    pub fn label(&self) -> String {
        format!("{}.{}", self.reference, self.number)
    }
}

/// A connection still to route: two pads of one net, in pieces not yet
/// joined.
#[derive(Clone, Debug)]
pub struct Connection {
    /// The net, as an index into [`crate::Netlist::nets`].
    pub net: usize,
    pub from: End,
    pub to: End,
}

impl Connection {
    /// Straight-line length, board millimetres.
    pub fn length(&self) -> f64 {
        self.from.at.distance(self.to.at)
    }

    pub fn midpoint(&self) -> Pt {
        Pt::new(
            (self.from.at.x + self.to.at.x) / 2.0,
            (self.from.at.y + self.to.at.y) / 2.0,
        )
    }
}

/// How routable the placement looks: connections still to route, how many
/// pairs of them on different nets cross, and their total straight-line
/// length (board millimetres). Fewer crossings and less length are easier
/// to route.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Routability {
    pub unrouted: usize,
    pub crossings: usize,
    pub length: f64,
}

/// The board's connections still to route.
#[derive(Clone, Debug, Default)]
pub struct Connections {
    /// By net, shortest first within each.
    pub list: Vec<Connection>,
    /// Connections running between the same two footprints, most first.
    pub bundles: Vec<Bundle>,
    /// Where connections on different nets cross, one point per pair.
    pub crossings: Vec<Pt>,
}

impl Connections {
    /// The connections still to route on the board in `copper`.
    pub fn new(copper: &BoardCopper) -> Self {
        let list = copper
            .unrouted()
            .into_iter()
            .map(|line| Connection {
                net: line.net,
                from: end(copper, line.pads.0),
                to: end(copper, line.pads.1),
            })
            .collect();
        Self::from_list(list)
    }

    /// Connections from a list of them, ordered, bundled and crossed.
    pub fn from_list(mut list: Vec<Connection>) -> Self {
        list.sort_by(|a, b| a.net.cmp(&b.net).then(a.length().total_cmp(&b.length())));
        let crossings = crossings::find(&list);
        let ends: Vec<(&End, &End)> = list.iter().map(|c| (&c.from, &c.to)).collect();
        let bundles = bundles::find(&ends);
        Self {
            list,
            bundles,
            crossings,
        }
    }

    /// The ends of each of `list`, as routing takes them.
    pub(crate) fn pairs(list: &[Connection]) -> Vec<(End, End)> {
        list.iter()
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect()
    }

    pub fn routability(&self) -> Routability {
        Routability {
            unrouted: self.list.len(),
            crossings: self.crossings.len(),
            // An empty f64 sum is -0.0, which prints as "-0".
            length: self.list.iter().map(Connection::length).sum::<f64>() + 0.0,
        }
    }

    /// The bundle each connection is in, if any, by index.
    pub fn bundle_of(&self) -> Vec<Option<usize>> {
        let mut of = vec![None; self.list.len()];
        for (b, bundle) in self.bundles.iter().enumerate() {
            for &member in &bundle.members {
                of[member] = Some(b);
            }
        }
        of
    }

    /// The connections in no bundle, in list order.
    pub fn loose(&self) -> Vec<usize> {
        self.bundle_of()
            .iter()
            .enumerate()
            .filter(|(_, bundle)| bundle.is_none())
            .map(|(i, _)| i)
            .collect()
    }
}

/// The bundles among `wanted`, as the Connections list finds them, each
/// member an index into `wanted`, most members first.
pub fn bundles_of(wanted: &[(End, End)]) -> Vec<Bundle> {
    let ends: Vec<(&End, &End)> = wanted.iter().map(|(a, b)| (a, b)).collect();
    bundles::find(&ends)
}

fn end(copper: &BoardCopper, pad: usize) -> End {
    let site = &copper.pads[pad];
    End {
        placement: site.placement,
        pad: site.index,
        reference: site.reference.clone(),
        number: site.number,
        at: site.center,
    }
}
