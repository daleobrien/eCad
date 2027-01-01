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
//!
//! A sharp wedge left between two pieces of a net's copper
//! ([`crate::wedge`]: a track running past a pad's edge, or into another
//! track) is filled out to an arc that touches both, whether `teardrops` is
//! on or not: nobody wants an acid trap. The arc's radius is twice
//! the track's width, less where that comes too near something else.

use crate::board::CopperLayer;
use crate::board_copper::BoardCopper;
use crate::board_shape::BoardShape;
use crate::clearance::{Router, Start};
use crate::corners::clear_of_edge;
use crate::geometry::{polygon_contains, Pt};
use crate::wedge::{wedges, Piece};

/// How much of the pad's width the wedge takes where it starts.
const ACROSS: f64 = 0.85;
/// How far past the pad's edge the wedge reaches, in pad radii.
const REACH: f64 = 1.0;

/// The arc filling a sharp wedge, in track widths: the first that fits.
const ARCS: [f64; 5] = [2.0, 1.5, 1.0, 0.5, 0.25];

/// One teardrop, or a sharp wedge filled: its layer, net and outline
/// (corners in order).
#[derive(Clone, Debug, PartialEq)]
pub struct Teardrop {
    pub layer: CopperLayer,
    pub net: Option<usize>,
    pub outline: Vec<Pt>,
}

/// The teardrops for the board `router` knows: with `ends`, one at each end
/// of each track that lands on a pad or via of its own net, where there's
/// room; then the sharp wedges left, filled where that stays inside
/// `outline`.
pub fn teardrops(router: &Router, outline: &BoardShape, ends: bool) -> Vec<Teardrop> {
    let mut out = if ends { at_ends(router) } else { Vec::new() };
    let copper = router.copper();
    let nets = copper.net_of_group();
    // Each ends on its track, as wide as it is.
    let drops = out.iter().map(|(group, drop)| {
        let width = drop.outline[1].distance(drop.outline[2]);
        let piece = Piece::teardrop(&drop.outline, width);
        (drop.layer, *group, piece)
    });
    // Those the copper leaves, a teardrop over the tip or not, then those
    // the teardrops do.
    let mut found = wedges(copper, Vec::new());
    if ends {
        found.extend(wedges(copper, drops.collect()));
    }
    for wedge in found {
        let done = |(group, drop): &(usize, Teardrop)| {
            *group == wedge.group
                && drop.layer == wedge.layer
                && polygon_contains(&drop.outline, wedge.mouth)
        };
        if out.iter().any(done) {
            continue;
        }
        let net = nets.get(&wedge.group).copied();
        let start = Start {
            group: Some(wedge.group),
            net,
        };
        let edge = router.limits().fab.edge;
        let filled = ARCS.iter().find_map(|widths| {
            let (shape, arc) = wedge.filled(wedge.track_width() * widths)?;
            let clear = router
                .in_the_way(
                    start,
                    wedge.layer,
                    0.0,
                    arc[0],
                    &arc[1..],
                    arc[arc.len() - 1],
                )
                .is_none();
            let fits = clear
                && clear_of_edge(outline, &arc, edge)
                && !surrounds(copper, wedge.layer, wedge.group, &shape);
            fits.then_some(shape)
        });
        if let Some(outline) = filled {
            let drop = Teardrop {
                layer: wedge.layer,
                net,
                outline,
            };
            out.push((wedge.group, drop));
        }
    }
    out.into_iter().map(|(_, drop)| drop).collect()
}

/// Whether something not of `group` is inside `shape` on `layer`: in the gap
/// it fills, clear of its edge.
fn surrounds(copper: &BoardCopper, layer: CopperLayer, group: usize, shape: &[Pt]) -> bool {
    let inside = |p: Pt| polygon_contains(shape, p);
    let other = |i: usize| copper.group[i] != group;
    let (tracks, vias) = (
        copper.track_base(),
        copper.track_base() + copper.tracks.len(),
    );
    copper
        .pads
        .iter()
        .enumerate()
        .any(|(i, pad)| other(i) && (pad.unplated || pad.has_layer(layer)) && inside(pad.center))
        || copper.tracks.iter().enumerate().any(|(i, track)| {
            other(tracks + i) && track.layer == layer && track.points.iter().any(|p| inside(*p))
        })
        || copper
            .vias
            .iter()
            .enumerate()
            .any(|(i, via)| other(vias + i) && via.on(layer) && inside(via.at))
}

/// The teardrops at tracks' ends, each with its connected group.
fn at_ends(router: &Router) -> Vec<(usize, Teardrop)> {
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
                let drop = Teardrop {
                    layer: track.layer,
                    net,
                    outline,
                };
                out.push((group, drop));
            }
        }
    }
    out
}

/// The teardrops for `board` with `copper` and `limits`: at tracks' ends if
/// it has them turned on, and its sharp wedges filled either way. Give it the copper as it's made, its corners rounded
/// ([`crate::corners`]).
pub fn for_board(
    board: &crate::board::Board,
    copper: &crate::board_copper::BoardCopper,
    limits: &crate::rules::NetLimits,
) -> Vec<Teardrop> {
    let router = Router::from_parts(copper.clone(), limits.clone(), Vec::new());
    teardrops(&router, &board.area(), board.teardrops)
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
        return Some((pad.center, pad.radius));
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
        let drops = teardrops(&board(&[]), &BoardShape::default(), true);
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
        let drops = teardrops(&board(&[(0.5, 0.85)]), &BoardShape::default(), true);
        assert_eq!(drops.len(), 1);
        assert!(drops[0].outline[1].x > 5.0);
    }

    #[test]
    fn a_sharp_branch_is_filled_where_theres_room() {
        let branched = |others: &[(f64, f64)]| {
            let mut c = board(others).copper().clone();
            c.tracks.push(track(&[(5.0, 0.0), (8.0, 3.0)]));
            c.group.push(0);
            let limits = NetLimits::uniform(0.2, FabLimits::default());
            let router = Router::from_parts(c, limits, Vec::new());
            // Two at the pads, and the rest where the tracks part.
            teardrops(&router, &BoardShape::default(), true).split_off(2)
        };
        let reach = |drop: &Teardrop| drop.outline.iter().fold(0.0, |x: f64, p| x.max(p.x));
        let open = branched(&[]);
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].net, Some(0));
        // Another net's pad in the way: a smaller arc.
        let tight = branched(&[(5.95, 0.7)]);
        assert_eq!(tight.len(), 1);
        assert!(reach(&tight[0]) < reach(&open[0]) - 0.1);
    }

    #[test]
    fn a_fill_never_covers_another_nets_copper_in_the_gap() {
        // Wide tracks 30° apart, and another net's small pad between them,
        // clear of the arc a full-size fill would have.
        let way = |x: f64, y: f64| {
            let mut track = track(&[(0.0, 0.0), (x, y)]);
            track.width = 1.0;
            track
        };
        let filled = |others: bool| {
            // The tracks' own first, which they're joined to.
            let mut pads = vec![pad("A", 0.0, 0.0, 0)];
            if others {
                let (x, y) = (15f64.to_radians().cos(), 15f64.to_radians().sin());
                let mut small = pad("X", 4.0 * x, 4.0 * y, 1);
                small.radius = 0.1;
                pads.push(small);
            }
            let tracks = vec![(way(20.0, 0.0), Some(0)), (way(17.32, 10.0), Some(0))];
            let c = copper(pads, tracks, Vec::new());
            let limits = NetLimits::uniform(0.2, FabLimits::default());
            teardrops(
                &Router::from_parts(c, limits, Vec::new()),
                &BoardShape::default(),
                false,
            )
        };
        let at = Pt::new(
            4.0 * 15f64.to_radians().cos(),
            4.0 * 15f64.to_radians().sin(),
        );
        let covers = |drops: &[Teardrop]| drops.iter().any(|d| polygon_contains(&d.outline, at));
        assert!(covers(&filled(false)), "full size without it");
        let around = filled(true);
        assert!(!around.is_empty() && !covers(&around));
    }

    #[test]
    fn a_wedge_whose_tip_a_teardrop_covers_is_filled_too() {
        // Out of a long pad at 45°, near its corner: the teardrop ends just
        // past the pad's edge, over the tip but not the gap.
        let (w, h) = (1.475 / 2.0, 0.3);
        let mut long = pad("A", 0.0, 0.0, 0);
        long.corners = Some([(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| Pt::new(x, y)));
        long.radius = h;
        let way = track(&[(0.0, 0.0), (-0.55, 0.55), (-1.75, 0.55)]);
        let c = copper(vec![long], vec![(way, Some(0))], Vec::new());
        let raw = wedges(&c, Vec::new());
        assert!(!raw.is_empty());
        let limits = NetLimits::uniform(0.2, FabLimits::default());
        let drops = teardrops(
            &Router::from_parts(c, limits, Vec::new()),
            &BoardShape::default(),
            true,
        );
        for wedge in raw {
            let covers = |d: &Teardrop| polygon_contains(&d.outline, wedge.mouth);
            assert!(drops.iter().any(covers), "open at {:?}", wedge.tip);
        }
    }
}
