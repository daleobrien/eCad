use super::*;
use crate::rules::FabLimits;
use crate::test_copper::{copper, hole, pad, router, track};

const TOP: CopperLayer = CopperLayer::Top;
/// Half a 0.2 mm track.
const HALF: f64 = 0.1;

#[test]
fn a_route_from_a_pad_takes_up_its_net() {
    let r = router((10.0, 10.0));
    let start = r.start_at(Pt::new(0.1, 0.0), TOP);
    assert_eq!(start.net, Some(0));
    assert_eq!(r.net_name(0), "GND");
    // Nowhere in particular: no net.
    assert_eq!(r.start_at(Pt::new(5.0, 5.0), TOP), Start::default());
    // A pad isn't on the bottom.
    assert_eq!(
        r.start_at(Pt::ORIGIN, CopperLayer::Bottom),
        Start::default()
    );
}

#[test]
fn shift_moves_copper_and_keeps_its_group() {
    let t = track(&[(0.0, 0.0), (5.0, 0.0)]);
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 5.0, 3.0, 1)],
        vec![(t.clone(), Some(0))],
        Vec::new(),
    );
    let mut r = Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let item = r.copper().track_base();
    let before = r.start_of(item);
    assert_eq!(before.net, Some(0));
    // Clear of R2 where it is; moved up under it, it clashes.
    let other = Start {
        group: Some(1),
        net: Some(1),
    };
    let near = |r: &Router| r.via_in_the_way(other, Pt::new(5.0, 2.0), 0.3);
    assert!(near(&r).is_none());
    let moved = Track {
        points: vec![Pt::new(0.0, 0.0), Pt::new(5.0, 1.5)],
        ..t
    };
    r.shift(std::slice::from_ref(&moved), &[]);
    assert_eq!(r.copper().tracks[0].points, moved.points);
    assert_eq!(r.copper().tracks[0].id, moved.id);
    assert_eq!(r.start_of(item), before);
    assert!(near(&r).is_some());
}

#[test]
fn a_via_clashes_on_every_layer() {
    let bottom = Track::new(
        CopperLayer::Bottom,
        0.2,
        vec![Pt::new(0.0, 5.0), Pt::new(10.0, 5.0)],
    );
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 0.0, 5.0, 1)],
        vec![(bottom, Some(1))],
        Vec::new(),
    );
    let r = Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let gnd = r.start_at(Pt::ORIGIN, TOP);
    // A via over the bottom track, from the top: too close.
    let clash = r.via_in_the_way(gnd, Pt::new(5.0, 5.4), 0.3).unwrap();
    assert!(matches!(
        r.index().shapes[clash.shape].item,
        Item::Track { .. }
    ));
    assert!(clash.has < clash.needs);
    // Far enough, or on its own net: clear.
    assert!(r.via_in_the_way(gnd, Pt::new(5.0, 6.0), 0.3).is_none());
    let own = Start {
        group: Some(1),
        net: Some(1),
    };
    assert!(r.via_in_the_way(own, Pt::new(5.0, 5.4), 0.3).is_none());
}

#[test]
fn a_squeezing_router_lets_a_route_up_to_its_copper_but_not_over() {
    // R1's GND track, which may be squeezed, and R2 on +3V3.
    let gnd = track(&[(0.0, 0.0), (20.0, 0.0)]);
    let c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 10.0, 10.0, 1)],
        vec![(gnd.clone(), Some(0))],
        Vec::new(),
    );
    let r = Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let squeezing = r.squeezing(
        &std::collections::HashSet::from([gnd.id]),
        &std::collections::HashSet::new(),
    );
    let other = r.start_at(Pt::new(10.0, 10.0), TOP);
    let level = |r: &Router, y: f64| {
        r.in_the_way(
            other,
            TOP,
            HALF,
            Pt::new(5.0, y),
            &[Pt::new(15.0, y)],
            Pt::new(15.0, y),
        )
    };
    // 0.05 mm from its edge: too close, unless squeezed.
    assert!(level(&r, 0.25).is_some());
    assert!(level(&squeezing, 0.25).is_none());
    // Across it: never.
    let across = |r: &Router| {
        r.in_the_way(
            other,
            TOP,
            HALF,
            Pt::new(5.0, 2.0),
            &[Pt::new(5.0, -2.0)],
            Pt::new(5.0, -2.0),
        )
    };
    assert!(across(&r).is_some());
    assert!(across(&squeezing).is_some());
    // A via up against it, but not onto it.
    let via = |r: &Router, y: f64| r.via_in_the_way(other, Pt::new(12.0, y), 0.3);
    assert!(via(&r, 0.45).is_some());
    assert!(via(&squeezing, 0.45).is_none());
    assert!(via(&squeezing, 0.3).is_some());
}

/// A board 20 × 10 mm with a notch 4 mm wide in the middle of its top
/// edge, down to y = 4.
fn notched() -> Router {
    let outline = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (12.0, 10.0),
        (12.0, 4.0),
        (8.0, 4.0),
        (8.0, 10.0),
        (0.0, 10.0),
    ]
    .map(|(x, y)| Pt::new(x, y));
    let limits = NetLimits::uniform(0.2, FabLimits::default());
    Router::from_parts(copper(Vec::new(), Vec::new(), Vec::new()), limits, vec![])
        .on_board(&outline.to_vec().into())
}

#[test]
fn a_track_keeps_to_the_board_and_off_its_edge() {
    let r = notched();
    let clear = |from: (f64, f64), way: &[(f64, f64)]| {
        let way: Vec<Pt> = way.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        r.clear_of_edge(HALF, Pt::new(from.0, from.1), &way)
    };
    // Across the notch it leaves the board; under it, it doesn't.
    assert!(!clear((4.0, 7.0), &[(16.0, 7.0)]));
    assert!(clear((4.0, 7.0), &[(7.0, 3.0), (13.0, 3.0), (16.0, 7.0)]));
    // The fab's 0.2 mm and half the track under the notch, to the hair.
    let under = 4.0 - r.limits().fab.edge - HALF;
    assert!(clear((4.0, under), &[(16.0, under)]));
    assert!(!clear((4.0, under + 0.01), &[(16.0, under + 0.01)]));
    // From a pad nearer the edge than that a track gets away, but no
    // nearer to the edge than the pad, nor over it.
    assert!(clear((4.0, 0.15), &[(4.0, 5.0)]));
    assert!(!clear((4.0, 0.15), &[(5.0, 0.05), (6.0, 5.0)]));
    assert!(!clear((7.9, 7.0), &[(12.1, 7.0)]));
    // A router with no board has no edge.
    let bare = Router::from_parts(
        copper(Vec::new(), Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec![],
    );
    assert!(bare.clear_of_edge(HALF, Pt::ORIGIN, &[Pt::new(50.0, 0.0)]));
}

#[test]
fn a_vias_hole_keeps_the_fabs_hole_gap() {
    let via = crate::board::Via {
        id: uuid::Uuid::new_v4(),
        at: Pt::new(10.0, 0.0),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    let mut c = copper(
        vec![pad("R1", 0.0, 0.0, 0), pad("R2", 0.0, 5.0, 1)],
        Vec::new(),
        vec![via],
    );
    c.group[2] = c.group[0];
    // Holes 0.7 mm apart want 1 mm from middle to middle; the copper's
    // gaps only 0.8 mm.
    let fab = FabLimits {
        hole_gap: 0.7,
        via_gap: 0.2,
        ..FabLimits::default()
    };
    let r = Router::from_parts(
        c,
        NetLimits::uniform(0.2, fab),
        vec!["GND".into(), "+3V3".into()],
    );
    let (own, other) = (r.start_of(0), r.start_of(1));
    let (near, far) = (Pt::new(10.95, 0.0), Pt::new(11.05, 0.0));
    assert!(r.own_via_in_the_way(own, near, 0.3).is_some());
    assert!(r.own_via_in_the_way(own, far, 0.3).is_none());
    assert!(r.via_in_the_way(other, near, 0.3).is_some());
    assert!(r.via_in_the_way(other, far, 0.3).is_none());
}

#[test]
fn a_router_without_some_copper_still_knows_the_rest_by_its_net() {
    let via = |x: f64| Via {
        id: uuid::Uuid::new_v4(),
        at: Pt::new(x, 0.0),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    let mut all = router((10.0, 10.0));
    all.copper.via_nets.clear();
    let near = track(&[(0.0, 0.0), (3.0, 0.0)]);
    let far = track(&[(20.0, 0.0), (30.0, 0.0)]);
    let (first, second) = (via(3.0), via(30.0));
    let ends = (all.copper.group[0], all.copper.group[2]);
    all.add_in(std::slice::from_ref(&near), &[first], ends.0);
    all.add_in(
        std::slice::from_ref(&far),
        std::slice::from_ref(&second),
        ends.1,
    );
    all.refile();
    assert_eq!(all.copper.via_nets, [Some(0), Some(0)]);

    let left = all.without(&HashSet::from([near.id]), None);
    assert_eq!(left.copper.tracks, [far]);
    assert_eq!((left.copper.pads.len(), left.copper.vias.len()), (3, 2));

    // Only what's near, but for the pad that names the track's net.
    let area = Rect::from_corners(Pt::new(25.0, -1.0), Pt::new(31.0, 1.0));
    let mut left = all.without(&HashSet::new(), Some(area));
    left.refile();
    let copper = left.copper();
    assert_eq!((copper.pads.len(), copper.tracks.len()), (1, 1));
    assert_eq!(
        (&copper.vias, &copper.via_nets),
        (&vec![second], &vec![Some(0)])
    );
    assert_eq!(left.start_of(copper.track_base()).net, Some(0));
}

#[test]
fn a_via_keeps_its_hole_from_any_pads_and_its_copper_from_a_bare_hole() {
    let mut own = pad("J1", 0.0, 0.0, 0);
    own.drill = Some(0.8);
    let mut other = pad("J2", 0.0, 20.0, 1);
    other.drill = Some(0.8);
    let c = copper(
        vec![own, other, crate::test_copper::hole("H1", 0.0, 40.0, 2.0)],
        Vec::new(),
        Vec::new(),
    );
    let fab = FabLimits {
        hole_gap: 0.7,
        via_gap: 0.1,
        hole_track: 0.1,
        bare_hole: Some(0.6),
        ..FabLimits::default()
    };
    let limits = NetLimits::uniform(0.1, fab);
    let r = Router::from_parts(c, limits, vec!["GND".into(), "+3V3".into()]);
    let start = r.start_of(0);
    // The holes want 0.7 + 0.15 + 0.4 mm between middles, on either net.
    for y in [0.0, 20.0] {
        for (x, fits) in [(1.2, false), (1.3, true)] {
            let at = Pt::new(x, y);
            assert_eq!(r.via_clear(start, at, 0.3), fits, "{at:?}");
            assert_eq!(r.via_in_the_way(start, at, 0.3).is_none(), fits, "{at:?}");
        }
    }
    // 1 mm to the bare hole's edge, 0.6 mm, and the copper's half: more
    // than the holes want.
    for (x, fits) in [(1.87, false), (1.95, true)] {
        assert_eq!(r.via_clear(start, Pt::new(x, 40.0), 0.3), fits);
    }
    let passes = |y: f64| {
        let (from, to) = (Pt::new(-5.0, y), Pt::new(5.0, y));
        r.in_the_way(start, CopperLayer::Top, 0.1, from, &[to], to)
            .is_none()
    };
    assert!(!passes(41.65) && passes(41.75));
}

#[test]
fn a_route_keeps_from_plated_holes_with_thin_rings() {
    // A pad and a via with a 0.05 mm ring on +3V3, a plain pad beside them.
    let own = pad("J1", 0.0, 0.0, 0);
    let mut thin = pad("J2", 0.0, 20.0, 1);
    thin.drill = Some(0.9);
    let via = Via {
        id: Uuid::new_v4(),
        at: Pt::new(0.0, 40.0),
        diameter: 1.0,
        drill: 0.9,
        span: None,
        net: None,
    };
    let c = copper(
        vec![own, thin, pad("J3", 0.0, 60.0, 1)],
        Vec::new(),
        vec![via],
    );
    let router = |plated_hole: Option<f64>| {
        let fab = FabLimits {
            hole_gap: 0.1,
            via_gap: 0.1,
            hole_track: 0.1,
            plated_hole,
            ..FabLimits::default()
        };
        let limits = NetLimits::uniform(0.1, fab);
        Router::from_parts(c.clone(), limits, vec!["GND".into(), "+3V3".into()])
    };
    let (with, without) = (router(Some(0.3)), router(None));
    // A 0.2 mm track clears copper at 0.7 mm, those holes at 0.85 mm.
    let passes = |r: &Router, y: f64| {
        let (from, to) = (Pt::new(-5.0, y), Pt::new(5.0, y));
        r.in_the_way(r.start_of(0), CopperLayer::Top, 0.1, from, &[to], to)
            .is_none()
    };
    for y in [20.0, 40.0] {
        assert!(passes(&without, y + 0.71) && !passes(&with, y + 0.71));
        assert!(!passes(&with, y + 0.84) && passes(&with, y + 0.86));
    }
    assert!(passes(&with, 60.71));
    // A 0.6 mm via with a 0.3 mm hole clears copper at 0.9 mm; its hole is
    // 0.3 mm from the plain pad at 0.95 mm.
    let fits = |r: &Router, y: f64| {
        let at = Pt::new(0.0, y);
        let clear = r.via_clear(r.start_of(0), at, 0.3);
        assert_eq!(r.via_in_the_way(r.start_of(0), at, 0.3).is_none(), clear);
        clear
    };
    assert!(fits(&without, 60.91) && !fits(&with, 60.91) && fits(&with, 60.96));
    // By the thin ring its copper has farther to go: 1.05 mm.
    assert!(!fits(&with, 21.04) && fits(&with, 21.06));
}

#[test]
fn a_route_keeps_a_pads_own_clearance() {
    // A bare hole and a pad asking for 1.5 mm, more than any net's gap, and a
    // pad asking for less than its nets'.
    let mut bare = hole("H1", 0.0, 20.0, 3.0);
    bare.clearance = Some(1.5);
    let mut wide = pad("J2", 0.0, 40.0, 1);
    wide.clearance = Some(1.5);
    let mut close = pad("J3", 0.0, 60.0, 1);
    close.clearance = Some(0.12);
    let pads = vec![pad("J1", 0.0, 0.0, 0), bare, wide, close];
    let fab = FabLimits {
        gap: 0.1,
        hole_gap: 0.1,
        via_gap: 0.1,
        hole_track: 0.1,
        ..FabLimits::default()
    };
    // A few pieces of copper aren't filed in squares; many are.
    let crowd = (0..300).map(|i| pad("X1", 100.0 + f64::from(i) * 2.0, 0.0, 2));
    for pads in [pads.clone(), pads.into_iter().chain(crowd).collect()] {
        let c = copper(pads, Vec::new(), Vec::new());
        let r = Router::from_parts(c, NetLimits::uniform(0.2, fab), Vec::new());
        let passes = |y: f64| {
            let (from, to) = (Pt::new(-5.0, y), Pt::new(5.0, y));
            r.in_the_way(r.start_of(0), TOP, 0.1, from, &[to], to)
                .is_none()
        };
        assert!(!passes(23.05) && passes(23.15));
        assert!(!passes(42.05) && passes(42.15));
        assert!(!passes(60.7) && passes(60.73));
        let fits = |y: f64| {
            let at = Pt::new(0.0, y);
            let clear = r.via_clear(r.start_of(0), at, 0.3);
            assert_eq!(r.via_in_the_way(r.start_of(0), at, 0.3).is_none(), clear);
            clear
        };
        assert!(!fits(23.25) && fits(23.35));
        assert!(!fits(42.25) && fits(42.35));
        // The pad's own net may still come to it.
        let onto = Pt::new(0.0, 40.0);
        let from = Pt::new(-5.0, 40.0);
        assert!(r
            .in_the_way(r.start_of(2), TOP, 0.1, from, &[onto], onto)
            .is_none());
    }
}
