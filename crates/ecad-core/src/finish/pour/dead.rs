//! A pour's dead copper: pieces of fill that reach none of their net
//! ([`Anchor`]), and those that reach only vias or tracks that lead to no pad
//! ([`take_out_floating`]), as where stitching vias join an island to an
//! island on another layer and nothing else.

use std::collections::HashSet;

use super::Fill;
use crate::board::{CopperLayer, Zone};
use crate::board_copper::{BoardCopper, PadSite};
use crate::cutout::bounds;
use crate::fast_hash::FastMap;
use crate::geometry::{segment_distance, Pt};
use crate::outlines::{piece_area, shape_contains, Contour};

/// Copper on a pour's net that a piece of its fill must reach to stay: a
/// pad's middle (its spokes start there), a piece of track or a via.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Anchor {
    a: Pt,
    b: Pt,
    /// How far its copper goes from `a`–`b`.
    reach: f64,
    /// Its group ([`BoardCopper::group`]).
    group: usize,
}

impl Anchor {
    /// Whether it has an end at `other`, a pad or a via (or at its start).
    pub(super) fn meets(&self, other: &Self) -> bool {
        self.a.distance(other.a).min(self.b.distance(other.a)) < other.reach
    }

    /// Whether `piece`, an outline then its holes with `boxes` round them,
    /// touches it.
    pub(super) fn joins(&self, piece: &[Contour], boxes: &[[f64; 4]]) -> bool {
        let (a, b, by) = (self.a, self.b, self.reach);
        let near = |&[x0, y0, x1, y1]: &[f64; 4]| {
            a.x.min(b.x) - by <= x1
                && a.x.max(b.x) + by >= x0
                && a.y.min(b.y) - by <= y1
                && a.y.max(b.y) + by >= y0
        };
        if !boxes.first().is_some_and(near) {
            return false;
        }
        let at = |[x, y]: [f64; 2]| Pt::new(x, y);
        let side = |c: &Contour| {
            (0..c.len()).any(|i| segment_distance(a, b, at(c[i]), at(c[(i + 1) % c.len()])) < by)
        };
        let mut close = piece.iter().zip(boxes).filter(|(_, b)| near(b));
        shape_contains(piece, a) || close.any(|(c, _)| side(c))
    }
}

/// What a piece of fill on `net` and `layer` can reach.
pub(super) fn anchors<'a>(
    copper: &BoardCopper,
    pads: impl Iterator<Item = (usize, &'a PadSite)>,
    net: usize,
    nets: &FastMap<usize, usize>,
    layer: CopperLayer,
) -> Vec<Anchor> {
    let on_net = |group: usize| nets.get(&group) == Some(&net);
    let mut out: Vec<Anchor> = pads
        .map(|(p, pad)| Anchor {
            a: pad.center,
            b: pad.center,
            reach: pad.radius,
            group: copper.group[p],
        })
        .collect();
    let base = copper.track_base();
    for (t, track) in copper.tracks.iter().enumerate() {
        let group = copper.group[base + t];
        if track.layer == layer && on_net(group) {
            out.extend(track.segments().into_iter().map(|(a, b)| Anchor {
                a,
                b,
                reach: track.width / 2.0,
                group,
            }));
        }
    }
    let base = base + copper.tracks.len();
    for (v, via) in copper.vias.iter().enumerate() {
        let group = copper.group[base + v];
        if via.on(layer) && on_net(group) {
            out.push(Anchor {
                a: via.at,
                b: via.at,
                reach: via.diameter / 2.0,
                group,
            });
        }
    }
    out
}

/// Take out of `fills` (one for each of `zones`, in order) the pieces that
/// lead to no pad: what they reach is only vias and tracks with no pad, that
/// lead to no piece with one. A net with no pad on the board keeps its pours.
pub(super) fn take_out_floating(
    fills: &mut [Fill],
    zones: &[Zone],
    copper: &BoardCopper,
    nets: &FastMap<usize, usize>,
) {
    let with_pad: HashSet<usize> = copper.group[..copper.pads.len()].iter().copied().collect();
    let mut loose: Vec<usize> = nets
        .iter()
        .filter(|(group, _)| !with_pad.contains(group))
        .map(|(_, net)| *net)
        .collect();
    loose.sort_unstable();
    loose.dedup();
    for net in loose {
        if copper.pads.iter().any(|pad| pad.net == Some(net)) {
            take_out_floating_on(net, fills, zones, copper, nets, &with_pad);
        }
    }
}

fn take_out_floating_on(
    net: usize,
    fills: &mut [Fill],
    zones: &[Zone],
    copper: &BoardCopper,
    nets: &FastMap<usize, usize>,
    with_pad: &HashSet<usize>,
) {
    // The pieces that reach something without a pad, and nothing with one.
    let mut floating: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    // Groups that lead to a pad through the pours.
    let mut led: HashSet<usize> = HashSet::new();
    for (f, fill) in fills.iter().enumerate() {
        if fill.net != Some(net) {
            continue;
        }
        let pads = copper.pads.iter().enumerate();
        let own =
            pads.filter(|(_, p)| !p.unplated && p.net == Some(net) && p.has_layer(fill.layer));
        let (padded, loose): (Vec<Anchor>, Vec<Anchor>) =
            anchors(copper, own, net, nets, fill.layer)
                .into_iter()
                .partition(|a| with_pad.contains(&a.group));
        for (s, piece) in fill.shapes.iter().enumerate() {
            let contour = |c: &Vec<Pt>| c.iter().map(|p| [p.x, p.y]).collect();
            let piece: Vec<Contour> = piece.iter().map(contour).collect();
            let boxes: Vec<[f64; 4]> = piece.iter().map(bounds).collect();
            let reached = loose.iter().filter(|a| a.joins(&piece, &boxes));
            let reached: Vec<usize> = reached.map(|a| a.group).collect();
            if reached.is_empty() {
                continue;
            }
            if padded.iter().any(|a| a.joins(&piece, &boxes)) {
                led.extend(reached);
            } else {
                floating.push((f, s, reached));
            }
        }
    }
    loop {
        let before = floating.len();
        floating.retain(|(.., reached)| {
            let leads = reached.iter().any(|g| led.contains(g));
            if leads {
                led.extend(reached);
            }
            !leads
        });
        if floating.len() == before {
            break;
        }
    }
    // The last first, so those before keep their places.
    for (f, s, _) in floating.into_iter().rev() {
        if !zones[f].keep_islands {
            let piece = fills[f].shapes.remove(s);
            fills[f].area -= piece_area(&piece);
            fills[f].islands += 1;
        }
    }
}
