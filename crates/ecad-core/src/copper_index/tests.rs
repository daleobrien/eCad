use uuid::Uuid;

use super::spacing::too_close;
use super::*;
use crate::board::{PadShape, Track, Via};
use crate::board_copper::PadSite;
use crate::model::Size;
use crate::rules::{FabLimits, NetLimits};

/// A round top-layer pad of radius 0.5 at (`x`, `y`) on net `net`.
fn pad(reference: &str, x: f64, y: f64, net: usize) -> PadSite {
    PadSite {
        placement: Uuid::from_u128(reference.bytes().fold(0, |n, b| n * 256 + u128::from(b))),
        part: Uuid::nil(),
        index: 0,
        reference: reference.into(),
        number: 1,
        center: Pt::new(x, y),
        corners: None,
        radius: 0.5,
        layers: layer_bit(CopperLayer::Top),
        net: Some(net),
        shape: PadShape::Circle,
        size: Size::new(1.0, 1.0),
        rotation: 0.0,
        drill: None,
        bottom: false,
        unplated: false,
        hole: Pt::new(x, y),
        slot: None,
        corner_radius: 0.0,
        mask_grow: None,
        paste_grow: None,
    }
}

/// Copper with `pads` (each its own group), `tracks` joined to pad
/// `joined[i]` (or a group of their own) and no vias.
fn copper(pads: Vec<PadSite>, tracks: Vec<(Track, Option<usize>)>, vias: Vec<Via>) -> BoardCopper {
    let mut group: Vec<usize> = (0..pads.len()).collect();
    let base = pads.len();
    for (t, (_, joined)) in tracks.iter().enumerate() {
        group.push(joined.unwrap_or(base + t));
    }
    let base = group.len();
    for v in 0..vias.len() {
        group.push(base + v);
    }
    BoardCopper {
        pads,
        tracks: tracks.into_iter().map(|(t, _)| t).collect(),
        vias,
        zone_nets: Vec::new(),
        group,
    }
}

fn limits(gap: f64) -> NetLimits {
    NetLimits::uniform(gap, FabLimits::default())
}

fn track(points: &[(f64, f64)]) -> Track {
    Track::new(
        CopperLayer::Top,
        0.2,
        points.iter().map(|(x, y)| Pt::new(*x, *y)).collect(),
    )
}

#[test]
fn near_finds_neighbours_on_the_layer_asked() {
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 50.0, 50.0, 1)],
        Vec::new(),
        Vec::new(),
    );
    let index = CopperIndex::new(&c, 0.2);
    let around = Rect::from_corners(Pt::new(-1.0, -1.0), Pt::new(1.0, 1.0));
    assert_eq!(index.near(layer_bit(CopperLayer::Top), around), vec![0]);
    assert!(index
        .near(layer_bit(CopperLayer::Bottom), around)
        .is_empty());
}

#[test]
fn a_via_is_on_every_layer() {
    let via = Via {
        id: Uuid::new_v4(),
        at: Pt::new(5.0, 5.0),
        diameter: 0.6,
        drill: 0.3,
    };
    let c = copper(Vec::new(), Vec::new(), vec![via]);
    let index = CopperIndex::new(&c, 0.2);
    let around = Rect::from_corners(Pt::new(4.0, 4.0), Pt::new(6.0, 6.0));
    assert_eq!(index.near(layer_bit(CopperLayer::Bottom), around), vec![0]);
}

#[test]
fn clash_finds_other_nets_closer_than_their_gap() {
    let c = copper(vec![pad("R1", 0.0, 1.0, 1)], Vec::new(), Vec::new());
    let index = CopperIndex::new(&c, 0.3);
    // A 0.2 mm track along y = 0 passes 0.4 mm from the pad's edge.
    let piece = (Pt::new(-5.0, 0.0), Pt::new(5.0, 0.0), 0.1);
    let clash = index.clash(CopperLayer::Top, piece, |_| true, |_| 0.5);
    let clash = clash.expect("too close");
    assert_eq!(index.shapes[clash.shape].item, Item::Pad(0));
    assert!((clash.has - 0.4).abs() < 1e-9 && clash.needs == 0.5);
    // Far enough for a smaller gap, and never against its own net.
    assert!(index
        .clash(CopperLayer::Top, piece, |_| true, |_| 0.3)
        .is_none());
    assert!(index
        .clash(CopperLayer::Top, piece, |s| s.net != Some(1), |_| 0.5)
        .is_none());
}

#[test]
fn spacing_flags_a_track_too_close_to_another_nets_pad() {
    // Pad R1 (net 0) starts the track; pad R2 (net 1) sits 0.15 mm from
    // the track's edge.
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 5.0, 0.75, 1)],
        vec![(track(&[(0.0, 0.0), (10.0, 0.0)]), Some(0))],
        Vec::new(),
    );
    let found = too_close(&c, &limits(0.2));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0]
        .message
        .starts_with("Too close: a top track and R2 pad 1"));
    // With a smaller gap it's fine.
    assert!(too_close(&c, &limits(0.1)).is_empty());
}

#[test]
fn spacing_leaves_copper_of_one_net_alone() {
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 0.9, 0.0, 0)],
        Vec::new(),
        Vec::new(),
    );
    assert!(too_close(&c, &limits(0.5)).is_empty());
}

#[test]
fn spacing_flags_pads_and_tracks_of_different_nets() {
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("C2", 1.1, 0.0, 1)],
        vec![
            (track(&[(0.0, 5.0), (10.0, 5.0)]), None),
            (track(&[(0.0, 5.3), (10.0, 5.3)]), None),
        ],
        Vec::new(),
    );
    let found = too_close(&c, &limits(0.2));
    assert!(found
        .iter()
        .any(|p| p.message.contains("R1 pad 1 and C2 pad 1")));
    assert!(found.iter().any(|p| p.message.contains("two top tracks")));
}

#[test]
fn the_index_agrees_with_measuring_everything() {
    // Two rows of pads and a track along one of them: what the index finds
    // is what measuring every pair finds.
    let pads: Vec<PadSite> = (0..12)
        .map(|i| {
            let y = if i % 2 == 0 { 0.0 } else { -1.0 };
            pad(&format!("P{i}"), i as f64 * 1.3, y, i % 2)
        })
        .collect();
    let c = copper(
        pads,
        vec![(track(&[(-1.0, 0.75), (16.0, 0.75)]), None)],
        Vec::new(),
    );
    let limits = limits(0.2);
    let index = CopperIndex::new(&c, limits.widest_gap());
    let piece = (Pt::new(-1.0, 0.75), Pt::new(16.0, 0.75), 0.1);
    let all: Vec<usize> = (0..index.shapes.len())
        .filter(|&s| matches!(index.shapes[s].item, Item::Pad(_)))
        .filter(|&s| index.shapes[s].distance_to_segment(piece.0, piece.1) - 0.1 < 0.2 - 0.001)
        .collect();
    let near: Vec<usize> = index
        .near(
            layer_bit(CopperLayer::Top),
            Rect::from_corners(piece.0, piece.1).inset(0.1),
        )
        .into_iter()
        .filter(|&s| all.contains(&s))
        .collect();
    assert_eq!(near, all);
    assert_eq!(all.len(), 6);
}
