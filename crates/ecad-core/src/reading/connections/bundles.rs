//! Bundles: connections running between the same two footprints, drawn as
//! one thick flow line with a count rather than a fan of straight lines.
//! Each connection fans in from its pad to the bundle's trunk at one end and
//! out to its pad at the other.

use std::collections::HashMap;

use uuid::Uuid;

use super::{Connection, End};
use crate::geometry::Pt;

/// Fewest connections between two footprints that make a bundle.
const SMALLEST: usize = 2;

/// Connections between the same two footprints.
#[derive(Clone, Debug)]
pub struct Bundle {
    /// The two footprints' placements.
    pub ends: [Uuid; 2],
    /// Their references, in the same order.
    pub references: [String; 2],
    /// The connections in it, as indices into [`super::Connections::list`].
    pub members: Vec<usize>,
    /// The trunk's two ends, board millimetres: near the middle of each
    /// footprint's pads, pulled out towards the other footprint.
    pub trunk: (Pt, Pt),
}

impl Bundle {
    pub fn count(&self) -> usize {
        self.members.len()
    }

    /// The nets of its connections, each once, in order.
    pub fn nets(&self, list: &[Connection]) -> Vec<usize> {
        let mut nets: Vec<usize> = self.members.iter().map(|&m| list[m].net).collect();
        nets.sort_unstable();
        nets.dedup();
        nets
    }

    /// The way connection `c` is drawn in the bundle: from its pad at the
    /// first end, along the trunk, to its pad at the other.
    pub fn path(&self, c: &Connection) -> [Pt; 4] {
        let (near, far) = if c.from.placement == self.ends[0] {
            (c.from.at, c.to.at)
        } else {
            (c.to.at, c.from.at)
        };
        [near, self.trunk.0, self.trunk.1, far]
    }

    /// Halfway along the trunk, where its count goes.
    pub fn middle(&self) -> Pt {
        (self.trunk.0 + self.trunk.1) * 0.5
    }
}

/// The bundles among `list`, most connections first.
pub(super) fn find(list: &[(&End, &End)]) -> Vec<Bundle> {
    let mut by_pair: HashMap<(Uuid, Uuid), Vec<usize>> = HashMap::new();
    let mut order: Vec<(Uuid, Uuid)> = Vec::new();
    for (i, (from, to)) in list.iter().enumerate() {
        let (a, b) = (from.placement, to.placement);
        if a == b {
            continue;
        }
        let key = if a < b { (a, b) } else { (b, a) };
        let members = by_pair.entry(key).or_default();
        if members.is_empty() {
            order.push(key);
        }
        members.push(i);
    }
    let mut bundles: Vec<Bundle> = order
        .into_iter()
        .filter_map(|key| {
            let members = by_pair.remove(&key)?;
            (members.len() >= SMALLEST).then(|| bundle(list, members))
        })
        .collect();
    bundles.sort_by(|a, b| {
        b.count()
            .cmp(&a.count())
            .then_with(|| a.references.cmp(&b.references))
    });
    bundles
}

fn bundle(list: &[(&End, &End)], members: Vec<usize>) -> Bundle {
    let first = list[members[0]];
    let ends = [first.0.placement, first.1.placement];
    let references = [first.0.reference.clone(), first.1.reference.clone()];
    let pads_at = |placement: Uuid| -> Vec<Pt> {
        members
            .iter()
            .map(|&m| {
                let (from, to) = list[m];
                if from.placement == placement {
                    from.at
                } else {
                    to.at
                }
            })
            .collect()
    };
    let near = pads_at(ends[0]);
    let far = pads_at(ends[1]);
    let (a, b) = (middle(&near), middle(&far));
    let trunk = (
        towards(a, b, spread(&near, a)),
        towards(b, a, spread(&far, b)),
    );
    Bundle {
        ends,
        references,
        members,
        trunk,
    }
}

fn middle(points: &[Pt]) -> Pt {
    let n = points.len().max(1) as f64;
    let sum = points.iter().fold(Pt::ORIGIN, |sum, p| sum + *p);
    sum * (1.0 / n)
}

/// How far the furthest of `points` is from `centre`.
fn spread(points: &[Pt], centre: Pt) -> f64 {
    points
        .iter()
        .map(|p| p.distance(centre))
        .fold(0.0, f64::max)
}

/// `from` moved towards `to` far enough to clear its pads (`clear`), but no
/// more than a third of the way.
fn towards(from: Pt, to: Pt, clear: f64) -> Pt {
    let d = from.distance(to);
    if d < 1e-9 {
        return from;
    }
    let step = (clear + 1.0).min(d / 3.0);
    from + (to - from) * (step / d)
}
