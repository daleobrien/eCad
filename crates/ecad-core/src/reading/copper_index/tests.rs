use uuid::Uuid;

use super::spacing::too_close;
use super::*;
use crate::board::Via;
use crate::board_copper::PadSite;
use crate::keepout::Keepout;
use crate::random::Random;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, hole, pad, track};

fn limits(gap: f64) -> NetLimits {
    NetLimits::uniform(gap, FabLimits::default())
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
        span: None,
        net: None,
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

#[test]
fn a_track_through_a_bare_hole_is_too_close_on_any_layer() {
    for layer in [CopperLayer::Top, CopperLayer::Bottom] {
        let mut t = track(&[(0.0, 0.0), (10.0, 0.0)]);
        t.layer = layer;
        let c = copper(
            vec![pad("R1", 0.0, 0.0, 0), hole("SW1", 5.0, 0.5, 1.0)],
            vec![(t, Some(0))],
            Vec::new(),
        );
        let found = too_close(&c, &limits(0.2));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].message.contains("a hole in SW1"),
            "{}",
            found[0].message
        );
    }
}

#[test]
fn how_far_a_point_is_is_the_same_to_the_last_bit() {
    let at = |x: f64, y: f64| Pt::new(x, y);
    let mut square = pad("U1", 2.0, 2.0, 0);
    square.corners = Some([at(1.1, 1.3), at(2.7, 1.2), at(2.9, 2.6), at(1.3, 2.7)]);
    let mut odd = pad("U2", 6.0, 2.0, 0);
    odd.corners = square.corners;
    odd.polygon = vec![at(5.1, 1.1), at(7.3, 1.7), at(6.1, 2.1), at(6.9, 3.3)];
    let pads = vec![
        square,
        odd,
        pad("R1", 2.0, 6.0, 0),
        hole("H1", 6.0, 6.0, 1.0),
    ];
    let mut c = copper(
        pads,
        vec![(track(&[(0.3, 0.4), (4.1, 7.7), (4.1, 7.7)]), None)],
        Vec::new(),
    );
    let outline = vec![at(3.3, 3.1), at(5.2, 3.4), at(4.4, 5.3)];
    let keepout = Keepout::new(outline);
    c.keepouts = vec![keepout.clone()];
    let index = CopperIndex::new(&c, 0.2);
    assert_eq!(index.shapes.len(), 7);
    let mut random = Random(11);
    for _ in 0..2000 {
        let p = at(random.unit() * 8.0, random.unit() * 8.0);
        for shape in &index.shapes {
            let (short, long) = (shape.distance_to(p), shape.distance_to_segment(p, p));
            assert_eq!(
                short.to_bits(),
                long.to_bits(),
                "{:?} from {p:?}",
                shape.item
            );
        }
        let (short, long) = (keepout.distance_to(p), keepout.distance_to_segment(p, p));
        assert_eq!(short.to_bits(), long.to_bits());
    }
}

#[test]
fn a_small_index_finds_what_a_filed_one_does_and_only_what_is_near() {
    let mut chance = Random(5);
    let mut at = |most: f64| chance.unit() * most;
    for count in [5, FEW + 1] {
        let tracks = (0..count).map(|_| {
            let (x, y) = (at(40.0), at(40.0));
            (track(&[(x, y), (x + at(6.0), y + at(6.0))]), Some(0))
        });
        let c = copper(Vec::new(), tracks.collect(), Vec::new());
        let (small, filed) = (CopperIndex::small(&c), CopperIndex::new(&c, 0.0));
        assert_eq!(small.flat, count <= FEW);
        for _ in 0..50 {
            let corner = Pt::new(at(40.0), at(40.0));
            let area = Rect::from_corners(corner, corner + Pt::new(at(8.0), at(8.0)));
            let touches = |s: &usize| filed.shapes[*s].bounds.intersects(&area);
            let near = |index: &CopperIndex| {
                let mut near = index.near(layer_bit(CopperLayer::Top), area);
                near.retain(touches);
                near
            };
            assert_eq!(near(&small), near(&filed));
        }
    }
}

#[test]
fn copper_a_hair_too_near_is_a_clash() {
    let c = copper(vec![pad("R1", 0.0, 1.0, 1)], Vec::new(), Vec::new());
    let index = CopperIndex::new(&c, 0.3);
    // 0.4 mm from the pad's edge: half a micron short is too near, as
    // KiCad has it, but not what working it out rounds away.
    let piece = (Pt::new(-5.0, 0.0), Pt::new(5.0, 0.0), 0.1);
    let clash = |needs: f64| index.clash(CopperLayer::Top, piece, |_| true, |_| needs);
    assert!(clash(0.4005).is_some());
    assert!(clash(0.40001).is_none());
}

#[test]
fn spacing_flags_a_via_drilled_too_near_a_pads_hole_on_its_own_net() {
    let found = |x: f64, slot: Option<(Pt, Pt)>| {
        let mut drilled = pad("J1", 0.0, 0.0, 0);
        drilled.drill = Some(0.8);
        drilled.slot = slot;
        let via = Via {
            id: Uuid::new_v4(),
            at: Pt::new(x, 0.0),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        };
        let mut c = copper(vec![drilled], Vec::new(), vec![via]);
        c.group[1] = c.group[0];
        let fab = FabLimits {
            hole_gap: 0.5,
            ..FabLimits::default()
        };
        too_close(&c, &NetLimits::uniform(0.2, fab))
    };
    // The holes' edges are 0.55 mm less than their middles apart.
    let near = found(1.0, None);
    assert_eq!(near.len(), 1);
    assert!(
        near[0].message.contains("a via's hole"),
        "{}",
        near[0].message
    );
    assert!(found(1.06, None).is_empty());
    // A slot is milled.
    assert!(found(1.0, Some((Pt::new(0.0, -0.2), Pt::new(0.0, 0.2)))).is_empty());
}

#[test]
fn spacing_keeps_copper_off_a_bare_hole_by_its_own_limit() {
    let found = |bare_hole: Option<f64>, track_at: f64, via_at: f64| {
        let via = Via {
            id: Uuid::new_v4(),
            at: Pt::new(0.0, via_at),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        };
        let c = copper(
            vec![hole("H1", 0.0, 0.0, 2.0)],
            vec![(track(&[(-5.0, track_at), (5.0, track_at)]), None)],
            vec![via],
        );
        let fab = FabLimits {
            hole_gap: 0.1,
            hole_track: 0.1,
            bare_hole,
            ..FabLimits::default()
        };
        too_close(&c, &NetLimits::uniform(0.1, fab)).len()
    };
    // The track is 0.2 mm from the hole, the via 0.2 mm.
    assert_eq!(found(None, 1.3, -1.5), 0);
    assert_eq!(found(Some(0.25), 1.3, -1.5), 2);
    assert_eq!(found(Some(0.25), 1.36, -1.56), 0);
}

/// A via 0.6 mm across at (`x`, `y`) with a hole `drill` across.
fn drilled_via(x: f64, y: f64, drill: f64) -> Via {
    Via {
        id: Uuid::new_v4(),
        at: Pt::new(x, y),
        diameter: 0.6,
        drill,
        span: None,
        net: None,
    }
}

/// What's too near on a board that keeps copper 0.1 mm from copper and
/// `plated_hole` from a plated hole.
fn by_the_hole(c: &BoardCopper, plated_hole: Option<f64>) -> Vec<String> {
    let fab = FabLimits {
        gap: 0.1,
        hole_gap: 0.1,
        pad_gap: 0.1,
        via_gap: 0.1,
        hole_track: 0.1,
        plated_hole,
        ..FabLimits::default()
    };
    let found = too_close(c, &NetLimits::uniform(0.1, fab));
    found.into_iter().map(|p| p.message).collect()
}

#[test]
fn spacing_keeps_other_nets_copper_from_a_plated_hole_past_a_thin_ring() {
    // Every pair is 0.15 mm apart, copper to copper, and 0.2 mm from a hole
    // with a 0.05 mm ring.
    let mut drilled = pad("J1", 0.0, 0.0, 0);
    drilled.drill = Some(0.9);
    let passing = (track(&[(-5.0, 0.75), (5.0, 0.75)]), None);
    let by_track = copper(vec![drilled.clone()], vec![passing.clone()], Vec::new());
    let by_pad = copper(
        vec![drilled.clone(), pad("R1", 1.15, 0.0, 1)],
        Vec::new(),
        Vec::new(),
    );
    let by_via = copper(
        vec![drilled.clone()],
        Vec::new(),
        vec![drilled_via(0.95, 0.0, 0.3)],
    );
    let via_by_pad = copper(
        vec![pad("R1", 0.0, 0.0, 0)],
        Vec::new(),
        vec![drilled_via(0.95, 0.0, 0.5)],
    );
    let via_by_track = copper(Vec::new(), vec![passing], vec![drilled_via(0.0, 0.2, 0.5)]);
    let two_vias = copper(
        Vec::new(),
        Vec::new(),
        vec![drilled_via(0.0, 0.0, 0.5), drilled_via(0.75, 0.0, 0.3)],
    );
    for (c, says) in [
        (&by_track, "a top track and the hole of J1 pad 1"),
        (&by_pad, "the hole of J1 pad 1 and R1 pad 1"),
        (&by_via, "a via and the hole of J1 pad 1"),
        (&via_by_pad, "a via's hole and R1 pad 1"),
        (&via_by_track, "a track and the hole of a via"),
        (&two_vias, "a via and the hole of another"),
    ] {
        let found = by_the_hole(c, Some(0.25));
        assert_eq!(found.len(), 1, "{says}: {found:?}");
        let whole = format!("Too close: {says} are 0.20 mm apart (0.25 mm needed)");
        assert_eq!(found[0], whole);
        assert_eq!(by_the_hole(c, Some(0.2)), Vec::<String>::new());
        assert_eq!(by_the_hole(c, None), Vec::<String>::new());
    }
    // Its own net's copper may be as near as it likes.
    let own = copper(
        vec![drilled],
        vec![(track(&[(-5.0, 0.75), (5.0, 0.75)]), Some(0))],
        Vec::new(),
    );
    assert_eq!(by_the_hole(&own, Some(0.25)), Vec::<String>::new());
}

/// What's too near on a board that keeps copper 0.2 mm apart, and 0.1 mm at
/// the least.
fn by_own(c: &BoardCopper) -> Vec<String> {
    let fab = FabLimits {
        gap: 0.1,
        hole_gap: 0.1,
        pad_gap: 0.1,
        via_gap: 0.1,
        hole_track: 0.1,
        bare_hole: Some(0.25),
        plated_hole: None,
        ..FabLimits::default()
    };
    let found = too_close(c, &NetLimits::uniform(0.2, fab));
    found.into_iter().map(|p| p.message).collect()
}

#[test]
fn a_pads_own_clearance_is_in_place_of_the_nets_gap() {
    let across = |y: f64| vec![(track(&[(-5.0, y), (5.0, y)]), None)];
    let says = |found: Vec<String>, what: &str| {
        assert_eq!(found.len(), 1, "{what}: {found:?}");
        assert_eq!(found[0], format!("Too close: {what} needed)"));
    };
    // A bare hole asking for far more than any net does: 1.5 mm from its edge.
    let mut bare = hole("H1", 0.0, 0.0, 3.0);
    bare.clearance = Some(1.5);
    let by_hole = |y| by_own(&copper(vec![bare.clone()], across(y), Vec::new()));
    says(
        by_hole(3.0),
        "a top track and a hole in H1 are 1.40 mm apart (1.50 mm",
    );
    assert_eq!(by_hole(3.11), Vec::<String>::new());
    let via_at = |x| {
        let vias = vec![drilled_via(x, 0.0, 0.3)];
        by_own(&copper(vec![bare.clone()], Vec::new(), vias))
    };
    says(
        via_at(3.2),
        "a via and a hole in H1 are 1.40 mm apart (1.50 mm",
    );
    assert_eq!(via_at(3.31), Vec::<String>::new());
    // The board's own gap still counts by a hole asking for less.
    let mut small = hole("H1", 0.0, 0.0, 3.0);
    small.clearance = Some(0.01);
    says(
        by_own(&copper(vec![small], across(1.8), Vec::new())),
        "a top track and a hole in H1 are 0.20 mm apart (0.25 mm",
    );

    // A pad with copper: more than its nets' gap, or less.
    let own = |clearance: f64| {
        let mut pad = pad("J1", 0.0, 0.0, 0);
        pad.clearance = Some(clearance);
        pad
    };
    let by_pad = |clearance, y| by_own(&copper(vec![own(clearance)], across(y), Vec::new()));
    says(
        by_pad(0.5, 1.0),
        "a top track and J1 pad 1 are 0.40 mm apart (0.50 mm",
    );
    assert_eq!(by_pad(0.5, 1.11), Vec::<String>::new());
    assert_eq!(by_pad(0.12, 0.73), Vec::<String>::new());
    says(
        by_pad(0.05, 0.68),
        "a top track and J1 pad 1 are 0.08 mm apart (0.10 mm",
    );
    let by_via = copper(vec![own(0.5)], Vec::new(), vec![drilled_via(1.2, 0.0, 0.3)]);
    says(
        by_own(&by_via),
        "a via and J1 pad 1 are 0.40 mm apart (0.50 mm",
    );
    // Of two pads the wider counts, whichever has it.
    for (a, b) in [(Some(0.5), Some(0.12)), (None, Some(0.5))] {
        let (mut one, mut two) = (pad("J1", 0.0, 0.0, 0), pad("J2", 1.4, 0.0, 1));
        (one.clearance, two.clearance) = (a, b);
        says(
            by_own(&copper(vec![one, two], Vec::new(), Vec::new())),
            "J1 pad 1 and J2 pad 1 are 0.40 mm apart (0.50 mm",
        );
    }
}

#[test]
fn a_solder_jumpers_own_clearance_is_no_fault_between_its_halves() {
    // Its halves are 0.15 mm apart and ask for 0.5 mm, a track to each.
    let half = |x: f64, net: usize| {
        let mut pad = pad("JP1", x, 0.0, net);
        pad.number = net as i32 + 1;
        pad.clearance = Some(0.5);
        pad
    };
    let c = copper(
        vec![half(0.0, 0), half(1.15, 1)],
        vec![
            (track(&[(-5.0, 0.0), (0.0, 0.0)]), Some(0)),
            (track(&[(1.15, 0.0), (6.0, 0.0)]), Some(1)),
        ],
        Vec::new(),
    );
    assert_eq!(by_own(&c), Vec::<String>::new());
}

#[test]
fn spacing_keeps_a_vias_copper_from_other_nets_pads() {
    let found = |pad: PadSite, x: f64, own: bool| {
        let mut c = copper(vec![pad], Vec::new(), vec![drilled_via(x, 0.0, 0.3)]);
        if own {
            c.group[1] = c.group[0];
        }
        let fab = FabLimits {
            hole_gap: 0.1,
            via_gap: 0.15,
            hole_track: 0.3,
            ..FabLimits::default()
        };
        let found = too_close(&c, &NetLimits::uniform(0.2, fab));
        found.into_iter().map(|p| p.message).collect::<Vec<_>>()
    };
    // Their copper is 0.8 mm less than their middles apart.
    let plain = || pad("R1", 0.0, 0.0, 0);
    let says = "Too close: a via and R1 pad 1 are 0.10 mm apart (0.20 mm needed)";
    assert_eq!(found(plain(), 0.9, false), [says]);
    assert!(found(plain(), 1.0, false).is_empty());
    assert!(found(plain(), 0.9, true).is_empty());
    // A drilled pad wants the fab's gap to its copper.
    let mut drilled = plain();
    drilled.drill = Some(0.5);
    assert_eq!(found(drilled.clone(), 1.0, false).len(), 1);
    assert!(found(drilled, 1.1, false).is_empty());
    // A pad's own clearance is in place of the nets' gap, but the fab's holds.
    let mut own = plain();
    own.clearance = Some(0.05);
    assert!(found(own.clone(), 0.96, false).is_empty());
    let says = "Too close: a via and R1 pad 1 are 0.10 mm apart (0.15 mm needed)";
    assert_eq!(found(own, 0.9, false), [says]);
}
