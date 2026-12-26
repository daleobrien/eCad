//! Teardrops (P8): where a track meets a pad or via, a wedge of copper
//! widening from the track to the pad, so the joint is stronger and a
//! drill a little off doesn't break it. A finish, worked out from the
//! copper when the board's `teardrops` is on: exported to Gerber, drawn on
//! the board, and kept clear of by pours; never saved as copper.
//!
//! Each is a four-cornered wedge: across the pad at most of its width,
//! narrowing along the track to the track's own width a pad's radius past
//! the pad's edge (less on a short piece). One that would come too near
//! another net's copper is left out.

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::route::{Router, Start};

/// How much of the pad's width the wedge takes where it starts.
const ACROSS: f64 = 0.85;
/// How far past the pad's edge the wedge reaches, in pad radii.
const REACH: f64 = 1.0;

/// One teardrop: its layer, net and outline (corners in order).
#[derive(Clone, Debug, PartialEq)]
pub struct Teardrop {
    pub layer: CopperLayer,
    pub net: Option<usize>,
    pub outline: Vec<Pt>,
}

/// The teardrops for the board `router` knows: one at each end of each
/// track that lands on a pad or via of its own net, where there's room.
pub fn teardrops(router: &Router) -> Vec<Teardrop> {
    let copper = router.copper();
    let nets = copper.net_of_group();
    let base = copper.track_base();
    let mut out = Vec::new();
    for (t, track) in copper.tracks.iter().enumerate() {
        let group = copper.group[base + t];
        let net = nets.get(&group).copied();
        let start = Start {
            group: Some(group),
            net,
        };
        let n = track.points.len();
        if n < 2 {
            continue;
        }
        for (end, next) in [
            (track.points[0], track.points[1]),
            (track.points[n - 1], track.points[n - 2]),
        ] {
            let Some((centre, radius)) = landing(router, track.layer, end, net) else {
                continue;
            };
            let Some(outline) = wedge(centre, radius, next, track.width) else {
                continue;
            };
            // Its two sides clear of other nets' copper.
            let clear = [(outline[0], outline[1]), (outline[3], outline[2])]
                .iter()
                .all(|&(a, b)| {
                    router
                        .in_the_way(start, track.layer, 0.0, a, &[b], b)
                        .is_none()
                });
            if clear {
                out.push(Teardrop {
                    layer: track.layer,
                    net,
                    outline,
                });
            }
        }
    }
    out
}

/// The teardrops for `board` with `copper` and `limits`, if it has them
/// turned on. Give it the copper as it's made, its corners rounded
/// ([`crate::corners`]).
pub fn for_board(
    board: &crate::board::Board,
    copper: &crate::board_copper::BoardCopper,
    limits: &crate::rules::NetLimits,
) -> Vec<Teardrop> {
    if !board.teardrops {
        return Vec::new();
    }
    teardrops(&Router::from_parts(
        copper.clone(),
        limits.clone(),
        Vec::new(),
    ))
}

/// The pad or via of net `net` that a track end at `end` on `layer` lands
/// on: its centre and the radius of the circle inside it.
pub(crate) fn landing(
    router: &Router,
    layer: CopperLayer,
    end: Pt,
    net: Option<usize>,
) -> Option<(Pt, f64)> {
    let copper = router.copper();
    let pad = copper.pads.iter().find(|pad| {
        !pad.unplated
            && pad.has_layer(layer)
            && pad.net.is_some()
            && pad.net == net
            && pad.contains(end)
    });
    if let Some(pad) = pad {
        return Some((pad.center, pad.size.0.min(pad.size.1) / 2.0));
    }
    let base = copper.track_base() + copper.tracks.len();
    let nets = copper.net_of_group();
    copper
        .vias
        .iter()
        .enumerate()
        .find(|(v, via)| {
            via.on(layer)
                && via.at.distance(end) <= via.diameter / 2.0
                && nets.get(&copper.group[base + v]).copied() == net
        })
        .map(|(_, via)| (via.at, via.diameter / 2.0))
}

/// The wedge from a pad at `centre` of radius `radius` along a track of
/// width `width` towards `next`: across the pad, then out to the track's
/// width. `None` where the track is nearly as wide as the pad, or too
/// short a piece to take one.
pub fn wedge(centre: Pt, radius: f64, next: Pt, width: f64) -> Option<Vec<Pt>> {
    let half = radius * ACROSS;
    if width / 2.0 >= half * 0.9 {
        return None;
    }
    let along = (next - centre).unit()?;
    let room = centre.distance(next);
    let reach = (radius * (1.0 + REACH)).min(room);
    // Too short a piece to leave the pad by much.
    if reach < radius + width / 2.0 {
        return None;
    }
    let side = Pt::new(-along.y, along.x);
    let tip = centre + along * reach;
    Some(vec![
        centre + side * half,
        tip + side * (width / 2.0),
        tip - side * (width / 2.0),
        centre - side * half,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{FabLimits, NetLimits};
    use crate::test_copper::{copper, pad, track};

    /// Net 0's pad at the origin and another at (10, 0) joined by a
    /// straight track, with `others` pads of net 1.
    fn board(others: &[(f64, f64)]) -> Router {
        let mut pads = vec![pad("A", 0.0, 0.0, 0), pad("B", 10.0, 0.0, 0)];
        for (i, (x, y)) in others.iter().enumerate() {
            pads.push(pad(&format!("X{i}"), *x, *y, 1));
        }
        let mut c = copper(
            pads,
            vec![(track(&[(0.0, 0.0), (10.0, 0.0)]), Some(0))],
            Vec::new(),
        );
        c.group[1] = 0;
        Router::from_parts(
            c,
            NetLimits::uniform(0.2, FabLimits::default()),
            vec!["A".into(), "B".into()],
        )
    }

    #[test]
    fn a_wedge_narrows_from_the_pad_to_the_track() {
        let w = wedge(Pt::ORIGIN, 1.0, Pt::new(10.0, 0.0), 0.2).unwrap();
        assert_eq!(w.len(), 4);
        // Across most of the pad, then the track's width two radii out.
        assert!((w[0].y - 0.85).abs() < 1e-9 && w[0].x.abs() < 1e-9);
        assert!((w[1] - Pt::new(2.0, 0.1)).length() < 1e-9);
        assert!((w[2] - Pt::new(2.0, -0.1)).length() < 1e-9);
        // None where the track is as wide as the pad, or the piece too
        // short.
        assert!(wedge(Pt::ORIGIN, 1.0, Pt::new(10.0, 0.0), 1.8).is_none());
        assert!(wedge(Pt::ORIGIN, 1.0, Pt::new(1.0, 0.0), 0.2).is_none());
    }

    #[test]
    fn each_end_on_a_pad_takes_one() {
        let drops = teardrops(&board(&[]));
        assert_eq!(drops.len(), 2);
        assert!(drops.iter().all(|d| d.net == Some(0)));
        // One at each pad, reaching along the track.
        let xs: Vec<f64> = drops.iter().map(|d| d.outline[1].x).collect();
        assert!(xs.iter().any(|x| *x > 0.0 && *x < 5.0), "{xs:?}");
        assert!(xs.iter().any(|x| *x > 5.0 && *x < 10.0), "{xs:?}");
    }

    #[test]
    fn one_too_near_another_net_is_left_out() {
        // Another net's pad clear of the track near A, but not of a
        // wedge there.
        let drops = teardrops(&board(&[(0.5, 0.85)]));
        assert_eq!(drops.len(), 1);
        assert!(drops[0].outline[1].x > 5.0);
    }
}
