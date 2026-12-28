//! What a candidate costs, to pick the best of several without being asked
//! (Compare's **Best of all**). Two gates come first, in order: rules a fab
//! would fail (a broken route, not a worse one; `suggest/breaks.rs`),
//! then connections left open once the pours are filled again (or a way
//! that skips the hard ones, or cuts up a pour, would look short). Past the gates, one number in which lower is better:
//!
//! ```text
//! (length + cost.via_mm·vias + cost.bend_mm·bends + cost.sharp_mm·sharp + cost.push_mm·moved
//!     + cost.shared_pour·cost.via_mm·shared) / direct
//!     + cost.detour·(worst detour − 1) − cost.margin·room to spare
//! ```
//!
//! `direct` is the straight-line length of the connections routed, so the
//! number is a ratio (1.0 is every connection straight, no vias or bends)
//! and boards of any size read alike. Vias and bends are charged as
//! millimetres of track; a sharp bend (turning more than 90°) traps etchant
//! and costs far more than a 45°. The worst detour counts apart from the
//! sum, as one net looping the board matters more than the average says.
//! A pad that shares another's way into a pour, rather than having its own
//! (`suggest/shared_pour.rs`), is charged most of a via.
//! Room to spare beyond the gap needed only breaks near ties.

use std::cmp::Ordering;

use crate::board::Track;
use crate::geometry::Pt;
use crate::tuning;

/// What a way of routing costs: its gates, then its quality.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    /// Rules a fab would fail that it breaks.
    pub clashes: usize,
    /// Connections left open.
    pub unrouted: usize,
    /// The rest, lower is better; 1.0 is straight with no vias or bends.
    pub quality: f64,
}

impl Cost {
    /// Gates first (rules broken, then open), then quality.
    pub fn compare(&self, other: &Cost) -> Ordering {
        self.clashes
            .cmp(&other.clashes)
            .then(self.unrouted.cmp(&other.unrouted))
            .then(self.quality.total_cmp(&other.quality))
    }
}

/// The figures a cost is worked out from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    pub clashes: usize,
    pub unrouted: usize,
    /// Track length, millimetres.
    pub length: f64,
    /// Straight-line length of the connections routed, millimetres.
    pub direct: f64,
    pub vias: usize,
    pub bends: usize,
    pub sharp: usize,
    /// The largest of each routed connection's length over its straight
    /// distance; 1.0 when none is routed.
    pub worst_detour: f64,
    /// Room to spare at its closest to another net, `None` with nothing near.
    pub margin: Option<f64>,
    /// Tracks and vias of other nets pushed aside.
    pub moved: usize,
    /// Pads on the board that share another's way into their pour.
    pub shared: usize,
}

impl Figures {
    pub fn cost(&self) -> Cost {
        let cost = &tuning::current().cost;
        let charged = self.length
            + cost.via_mm * self.vias as f64
            + cost.bend_mm * self.bends as f64
            + cost.sharp_mm * self.sharp as f64
            + cost.push_mm * self.moved as f64
            + cost.shared_pour * cost.via_mm * self.shared as f64;
        let ratio = if self.direct > 1e-9 {
            charged / self.direct
        } else if charged > 1e-9 {
            // Routed only through pours (stubs): nothing to compare with.
            1.0 + charged
        } else {
            1.0
        };
        let room = self
            .margin
            .map_or(cost.margin_cap, |m| m.clamp(0.0, cost.margin_cap));
        Cost {
            clashes: self.clashes,
            unrouted: self.unrouted,
            quality: ratio + cost.detour * (self.worst_detour - 1.0).max(0.0) - cost.margin * room,
        }
    }
}

/// The bends in `tracks` (one route's), and how many of them are sharp
/// (turning more than 90°). A bend is where two pieces of track on one
/// layer meet, within a track or where one track ends and the next starts.
pub fn bends(tracks: &[Track]) -> (usize, usize) {
    // Every piece, as (layer, from, to).
    let pieces: Vec<_> = tracks
        .iter()
        .flat_map(|t| t.points.windows(2).map(move |w| (t.layer, w[0], w[1])))
        .filter(|(_, a, b)| a.distance(*b) > 1e-9)
        .collect();
    let mut all = 0;
    let mut sharp = 0;
    for (i, &(layer, a0, a1)) in pieces.iter().enumerate() {
        for &(other, b0, b1) in &pieces[i + 1..] {
            if other != layer {
                continue;
            }
            // The two directions away from the shared point.
            let Some((u, v)) = away(a0, a1, b0, b1) else {
                continue;
            };
            let (Some(u), Some(v)) = (u.unit(), v.unit()) else {
                continue;
            };
            // Straight on, u and v point opposite ways (dot −1).
            let cos_inside = u.dot(v).clamp(-1.0, 1.0);
            if cos_inside > -1.0 + 1e-4 {
                all += 1;
                // Inside angle under 90°: turned more than 90°.
                if cos_inside > 1e-4 {
                    sharp += 1;
                }
            }
        }
    }
    (all, sharp)
}

/// Where pieces a0–a1 and b0–b1 share an end, the direction along each away
/// from it.
fn away(a0: Pt, a1: Pt, b0: Pt, b1: Pt) -> Option<(Pt, Pt)> {
    let same = |p: Pt, q: Pt| p.distance(q) < 1e-6;
    if same(a1, b0) {
        Some((a0 - a1, b1 - b0))
    } else if same(a0, b1) {
        Some((a1 - a0, b0 - b1))
    } else if same(a1, b1) {
        Some((a0 - a1, b0 - b1))
    } else if same(a0, b0) {
        Some((a1 - a0, b1 - b0))
    } else {
        None
    }
}

/// Indices into `costs`, best first; equal costs keep their order.
pub fn ranked(costs: &[Cost]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..costs.len()).collect();
    order.sort_by(|&a, &b| costs[a].compare(&costs[b]));
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;

    fn laying(tracks: Vec<Track>) -> Vec<Track> {
        tracks
    }

    fn pts(list: &[(f64, f64)]) -> Vec<Pt> {
        list.iter().map(|&(x, y)| Pt::new(x, y)).collect()
    }

    #[test]
    fn a_straight_track_has_no_bends() {
        let l = laying(vec![Track::new(
            CopperLayer::Top,
            0.25,
            pts(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)]),
        )]);
        assert_eq!(bends(&l), (0, 0));
    }

    #[test]
    fn a_45_and_a_90_are_bends_but_not_sharp() {
        let l = laying(vec![Track::new(
            CopperLayer::Top,
            0.25,
            pts(&[(0.0, 0.0), (5.0, 0.0), (8.0, 3.0), (8.0, 8.0)]),
        )]);
        assert_eq!(bends(&l), (2, 0));
    }

    #[test]
    fn a_hairpin_is_sharp_even_across_two_tracks() {
        let l = laying(vec![
            Track::new(CopperLayer::Top, 0.25, pts(&[(0.0, 0.0), (5.0, 0.0)])),
            Track::new(CopperLayer::Top, 0.25, pts(&[(5.0, 0.0), (1.0, 1.0)])),
        ]);
        assert_eq!(bends(&l), (1, 1));
    }

    #[test]
    fn tracks_on_other_layers_do_not_bend_each_other() {
        let l = laying(vec![
            Track::new(CopperLayer::Top, 0.25, pts(&[(0.0, 0.0), (5.0, 0.0)])),
            Track::new(CopperLayer::Bottom, 0.25, pts(&[(5.0, 0.0), (5.0, 5.0)])),
        ]);
        assert_eq!(bends(&l), (0, 0));
    }

    fn figures(length: f64, vias: usize) -> Figures {
        Figures {
            length,
            direct: 10.0,
            vias,
            worst_detour: length / 10.0,
            ..Figures::default()
        }
    }

    #[test]
    fn a_clash_loses_to_anything_clean() {
        let clashing = Figures {
            clashes: 1,
            ..figures(10.0, 0)
        };
        let clean_but_poor = Figures {
            unrouted: 3,
            ..figures(40.0, 6)
        };
        assert_eq!(ranked(&[clashing.cost(), clean_but_poor.cost()]), [1, 0]);
    }

    #[test]
    fn routing_more_beats_routing_shorter() {
        let skips = Figures {
            unrouted: 1,
            ..figures(10.0, 0)
        };
        let all = figures(30.0, 4);
        assert_eq!(ranked(&[skips.cost(), all.cost()]), [1, 0]);
    }

    #[test]
    fn a_via_is_worth_some_track() {
        // Two vias (3 mm) beat 4 mm more track, lose to 2 mm more.
        let with_vias = figures(10.0, 2);
        assert_eq!(ranked(&[figures(14.0, 0).cost(), with_vias.cost()]), [1, 0]);
        assert_eq!(ranked(&[figures(12.0, 0).cost(), with_vias.cost()]), [0, 1]);
    }

    #[test]
    fn straight_with_nothing_is_one() {
        let f = Figures {
            margin: Some(0.0),
            ..figures(10.0, 0)
        };
        assert!((f.cost().quality - 1.0).abs() < 1e-9);
    }
}
