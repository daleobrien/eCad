use super::*;
use crate::board::CopperLayer;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad};
use crate::topo::{Guide, LayerPaint};
use crate::tuning;
use uuid::Uuid;

const TOP: CopperLayer = CopperLayer::Top;

/// GND pads R1 at (0, 0) and R3 at (20, 0), with +3V3 pads at `others`.
fn router(others: &[(f64, f64)]) -> Router {
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    for (i, (x, y)) in others.iter().enumerate() {
        pads.push(pad(&format!("U{i}"), *x, *y, 1));
    }
    Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    )
}

/// A board 30 mm long, `half_height` either side of y = 0.
fn setup(half_height: f64) -> Setup {
    Setup {
        outline: vec![
            Pt::new(-5.0, -half_height),
            Pt::new(25.0, -half_height),
            Pt::new(25.0, half_height),
            Pt::new(-5.0, half_height),
        ]
        .into(),
        stack: vec![TOP],
        track_width: 0.2,
        via: (0.6, 0.3),
    }
}

fn request() -> Request {
    Request {
        from: Pt::ORIGIN,
        from_layers: None,
        to: Pt::new(20.0, 0.0),
        to_layers: None,
        width: Some(0.2),
    }
}

#[test]
fn a_clear_board_gives_a_route_to_lay() {
    let r = router(&[]);
    let laying = route_with(&r, &setup(5.0), |_| Style::Diagonal, request()).unwrap();
    assert_eq!(laying.tracks.len(), 1);
    assert!(laying.route.from_pad.is_some() && laying.route.to_pad.is_some());
}

#[test]
fn a_gap_too_narrow_says_how_much_and_what_to_move() {
    // Two +3V3 pads 0.4 mm apart across the only way through.
    let r = router(&[(10.0, 0.7), (10.0, -0.7)]);
    let why = route_with(&r, &setup(1.6), |_| Style::Diagonal, request()).unwrap_err();
    assert!(
        why.reason.starts_with("A track needs 0.60 mm between U"),
        "{}",
        why.reason
    );
    assert!(why.reason.contains("there's 0.40 mm"), "{}", why.reason);
    let fix = why.fix.unwrap();
    assert!(
        fix.by.x.abs() < 1e-9 && (fix.by.y.abs() - 0.2).abs() < 1e-9,
        "{fix:?}"
    );
    assert!(fix.label.contains("0.2 mm"), "{}", fix.label);
    assert!(why.at.is_some());
}

#[test]
fn a_via_on_a_pad_is_part_of_the_pad_not_a_gap() {
    // Two +3V3 pads 0.4 mm apart, with a via on the upper one off to its
    // lower edge, and the search stuck right by the via: pad and via are
    // one piece of +3V3, so the gap named is the one between the pads, not
    // the none between the pad and its via.
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    pads.push(pad("U0", 10.0, 0.7, 1));
    pads.push(pad("U1", 10.0, -0.7, 1));
    let via = crate::board::Via {
        id: uuid::Uuid::new_v4(),
        at: Pt::new(10.0, 0.45),
        diameter: 0.5,
        drill: 0.3,
        span: None,
        net: None,
    };
    let mut board = copper(pads, Vec::new(), vec![via]);
    // The via joins U0's pad.
    board.group[4] = 2;
    let r = Router::from_parts(
        board,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let no = crate::topo::NoWay {
        reason: "No way".into(),
        near: Some((Pt::new(10.0, 0.18), TOP)),
    };
    let why = diagnose(&r, r.start_at(Pt::ORIGIN, TOP), 0.1, no);
    assert!(!why.reason.contains("a via"), "{}", why.reason);
    assert!(why.reason.contains("there's 0.40 mm"), "{}", why.reason);
}

#[test]
fn blocked_by_one_pad_offers_no_move() {
    // One +3V3 pad right across the board: no pair of footprints to move
    // apart, so just where and what.
    let r = router(&[(10.0, 0.0)]);
    // Its room (0.8 mm either side of y = 0) meets the board edge's (from
    // 0.7 mm), so there's no way past.
    let why = route_with(&r, &setup(1.0), |_| Style::Diagonal, request()).unwrap_err();
    assert!(why.fix.is_none(), "{why:?}");
    assert!(why.reason.contains("U0 pad 1"), "{}", why.reason);
}

/// A +3V3 wall across y = 0 at x = 10, from y = -1 to 1.
fn walled() -> Router {
    router(&[(10.0, -1.0), (10.0, 0.0), (10.0, 1.0)])
}

/// The furthest from y = 0 the route's tracks go, above (positive) or below.
fn swing(laying: &Laying) -> (f64, f64) {
    let ys = laying
        .tracks
        .iter()
        .flat_map(|t| t.points.iter().map(|p| p.y));
    ys.fold((0.0, 0.0), |(hi, lo), y| (f64::max(hi, y), f64::min(lo, y)))
}

#[test]
fn a_guide_picks_which_side_of_a_wall_the_route_passes() {
    let r = walled();
    for side in [1.0, -1.0] {
        let stroke = vec![Pt::ORIGIN, Pt::new(10.0, 4.0 * side), Pt::new(20.0, 0.0)];
        let guide = Guide::new(stroke, 1.0);
        let laying = route_along(
            &r,
            &setup(6.0),
            |_| Style::Diagonal,
            request(),
            Steer::guided(&guide),
        )
        .unwrap();
        let (hi, lo) = swing(&laying);
        if side > 0.0 {
            assert!(hi > 1.0 && lo > -0.5, "{hi} {lo}");
        } else {
            assert!(lo < -1.0 && hi < 0.5, "{hi} {lo}");
        }
    }
}

#[test]
fn dragging_a_route_over_a_wall_takes_it_round_the_other_side() {
    let r = walled();
    let below = Guide::new(
        vec![Pt::ORIGIN, Pt::new(10.0, -4.0), Pt::new(20.0, 0.0)],
        1.0,
    );
    let laid = route_along(
        &r,
        &setup(6.0),
        |_| Style::Diagonal,
        request(),
        Steer::guided(&below),
    )
    .unwrap();
    let (_, lo) = swing(&laid);
    assert!(lo < -1.0, "{lo}");
    // Grab it under the wall and drag it over the top.
    let grab = Pt::new(10.0, lo);
    let nudged = nudge_with(
        &r,
        &setup(6.0),
        &laid.route,
        &laid.tracks,
        grab,
        Pt::new(10.0, 3.0),
    )
    .unwrap();
    let (hi, lo) = swing(&nudged);
    assert!(hi > 1.0 && lo > -0.5, "{hi} {lo}");
    assert_eq!(nudged.route.id, laid.route.id);
}

#[test]
fn dragging_a_route_into_open_board_leaves_it_the_same_way_round() {
    let r = walled();
    let below = Guide::new(
        vec![Pt::ORIGIN, Pt::new(10.0, -4.0), Pt::new(20.0, 0.0)],
        1.0,
    );
    let laid = route_along(
        &r,
        &setup(6.0),
        |_| Style::Diagonal,
        request(),
        Steer::guided(&below),
    )
    .unwrap();
    let (_, lo) = swing(&laid);
    // A little further below: still under the wall.
    let nudged = nudge_with(
        &r,
        &setup(6.0),
        &laid.route,
        &laid.tracks,
        Pt::new(10.0, lo),
        Pt::new(10.0, -3.0),
    )
    .unwrap();
    let (hi, lo) = swing(&nudged);
    assert!(lo < -1.0 && hi < 0.5, "{hi} {lo}");
}

fn end(reference: &str, x: f64, y: f64) -> End {
    End {
        placement: Uuid::nil(),
        pad: 0,
        reference: reference.into(),
        number: 1,
        at: Pt::new(x, y),
    }
}

#[test]
fn a_stroke_picks_the_connections_it_crosses() {
    let wanted = vec![
        (end("A", 0.0, 0.0), end("B", 10.0, 0.0)),
        (end("C", 0.0, 5.0), end("D", 10.0, 5.0)),
    ];
    let stroke = [Pt::new(5.0, -1.0), Pt::new(5.0, 1.0)];
    let got = picked(&wanted, &stroke);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.reference, "A");
}

#[test]
fn a_bundle_runs_from_the_strokes_start_in_order_across_it() {
    // Three connections running right to left, the stroke left to right.
    let wanted = vec![
        (end("B2", 20.0, 2.0), end("A2", 0.0, 2.0)),
        (end("B0", 20.0, -2.0), end("A0", 0.0, -2.0)),
        (end("B1", 20.0, 0.0), end("A1", 0.0, 0.0)),
    ];
    let stroke = [Pt::new(-1.0, 0.0), Pt::new(21.0, 0.0)];
    let order: Vec<_> = sketch::in_order(&wanted, &stroke)
        .into_iter()
        .map(|(from, _)| from.reference)
        .collect();
    assert_eq!(order, ["A0", "A1", "A2"]);
}

#[test]
fn painting_the_bottom_takes_a_route_down_there_by_vias() {
    let r = router(&[]);
    let mut two = setup(5.0);
    two.stack = vec![TOP, CopperLayer::Bottom];
    let laid = route_with(&r, &two, |_| Style::Diagonal, request()).unwrap();
    assert!(laid.tracks.iter().all(|t| t.layer == TOP));
    let paint = LayerPaint {
        stroke: vec![Pt::new(8.0, 0.0), Pt::new(12.0, 0.0)],
        radius: 2.0,
        layer: CopperLayer::Bottom,
    };
    let painted = paint_with(&r, &two, &laid.route, &laid.tracks, &paint).unwrap();
    assert_eq!(painted.vias.len(), 2, "{painted:?}");
    // On the bottom where painted, the top at each end.
    let bottom = painted
        .tracks
        .iter()
        .find(|t| t.layer == CopperLayer::Bottom)
        .unwrap();
    assert!(bottom.points.iter().any(|p| p.x <= 8.0));
    assert!(bottom.points.iter().any(|p| p.x >= 12.0));
    assert_eq!(painted.route.id, laid.route.id);
}

#[test]
fn a_brush_touches_tracks_it_crosses_or_reaches() {
    let paint = LayerPaint {
        stroke: vec![Pt::new(0.0, -5.0), Pt::new(0.0, 5.0)],
        radius: 1.0,
        layer: CopperLayer::Bottom,
    };
    assert!(paint.touches(Pt::new(-10.0, 0.0), Pt::new(10.0, 0.0)));
    assert!(paint.touches(Pt::new(0.5, 5.5), Pt::new(5.0, 5.5)));
    assert!(!paint.touches(Pt::new(2.0, -5.0), Pt::new(2.0, 5.0)));
}

#[test]
fn a_route_goes_round_a_bare_hole() {
    let pads = vec![
        crate::test_copper::pad("R1", 0.0, 0.0, 0),
        crate::test_copper::pad("R3", 20.0, 0.0, 0),
        crate::test_copper::hole("SW1", 10.0, 0.0, 3.0),
    ];
    let r = Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into()],
    );
    let laying = route_with(&r, &setup(5.0), |_| Style::Diagonal, request()).unwrap();
    let hole = Pt::new(10.0, 0.0);
    for track in &laying.tracks {
        for w in track.points.windows(2) {
            let edge = crate::geometry::Geometry::distance_to_segment(hole, w[0], w[1]) - 0.1;
            assert!(edge >= 1.5 + 0.2 - 1e-6, "{edge} {:?}", track.points);
        }
    }
}

/// A 4-layer board's stack.
fn four_layers(half_height: f64) -> Setup {
    Setup {
        stack: CopperLayer::stack(4),
        ..setup(half_height)
    }
}

/// +3V3 walls across the whole board at x = 10 on `layers`.
fn walled_on(layers: &[CopperLayer]) -> Router {
    let pads = vec![
        pad("R1", 0.0, 0.0, 0),
        pad("R3", 20.0, 0.0, 0),
        pad("U0", 30.0, 30.0, 1),
    ];
    let tracks = layers
        .iter()
        .map(|layer| {
            let mut wall = crate::test_copper::track(&[(10.0, -6.0), (10.0, 6.0)]);
            wall.layer = *layer;
            (wall, Some(2))
        })
        .collect();
    Router::from_parts(
        copper(pads, tracks, Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    )
}

#[test]
fn a_route_walled_off_on_top_and_bottom_takes_an_inner_layer() {
    let r = walled_on(&[TOP, CopperLayer::Bottom]);
    let laying = route_with(&r, &four_layers(5.0), |_| Style::Diagonal, request()).unwrap();
    assert!(
        laying
            .tracks
            .iter()
            .any(|t| matches!(t.layer, CopperLayer::Inner(_))),
        "{:?}",
        laying.tracks.iter().map(|t| t.layer).collect::<Vec<_>>()
    );
    assert_eq!(laying.vias.len(), 2);
}

#[test]
fn a_route_walled_off_on_all_but_one_inner_layer_takes_that_one() {
    let r = walled_on(&[TOP, CopperLayer::Inner(1), CopperLayer::Bottom]);
    let laying = route_with(&r, &four_layers(5.0), |_| Style::Diagonal, request()).unwrap();
    assert!(
        laying
            .tracks
            .iter()
            .any(|t| t.layer == CopperLayer::Inner(2)),
        "{:?}",
        laying.tracks.iter().map(|t| t.layer).collect::<Vec<_>>()
    );
}

#[test]
fn a_short_hop_on_four_layers_stays_on_its_face() {
    let r = router(&[]);
    let laying = route_with(&r, &four_layers(5.0), |_| Style::Diagonal, request()).unwrap();
    assert!(laying.vias.is_empty());
    assert!(laying.tracks.iter().all(|t| t.layer == TOP));
}

#[test]
fn a_route_that_must_via_on_four_layers_goes_inside_not_underneath() {
    // GND pads 80 mm apart, walled off on top. A stub on each inner layer
    // makes going inside a little longer than underneath, but the outer
    // layers cost more a millimetre.
    let pads = vec![
        pad("R1", 0.0, 0.0, 0),
        pad("R3", 80.0, 0.0, 0),
        pad("U0", 90.0, 30.0, 1),
    ];
    let piece = |layer: CopperLayer, points: &[(f64, f64)]| {
        let mut t = crate::test_copper::track(points);
        t.layer = layer;
        (t, Some(2))
    };
    let tracks = vec![
        piece(TOP, &[(40.0, -6.0), (40.0, 6.0)]),
        piece(CopperLayer::Inner(1), &[(56.0, -4.0), (56.0, 4.0)]),
        piece(CopperLayer::Inner(2), &[(56.0, -4.0), (56.0, 4.0)]),
    ];
    let r = Router::from_parts(
        copper(pads, tracks, Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let mut setup = four_layers(5.0);
    setup.outline.outline[1].x = 85.0;
    setup.outline.outline[2].x = 85.0;
    let request = Request {
        to: Pt::new(80.0, 0.0),
        ..request()
    };
    let laying = route_with(&r, &setup, |_| Style::Diagonal, request).unwrap();
    let layers: Vec<_> = laying.tracks.iter().map(|t| t.layer).collect();
    assert!(
        layers.iter().any(|l| matches!(l, CopperLayer::Inner(_))),
        "{layers:?}"
    );
    assert!(!layers.contains(&CopperLayer::Bottom), "{layers:?}");
}

/// A pair: net 0 from (0, 0) to (20, 0) and net 1 from (0, 1.5) to
/// (20, 1.5), with a wall of net-2 pads across x = 10 from y = -2 to 3,
/// and net 0's `tracks` laid, joined to its first pad.
fn pair_router(tracks: Vec<crate::board::Track>) -> Router {
    let mut pads = vec![
        pad("A1", 0.0, 0.0, 0),
        pad("A2", 20.0, 0.0, 0),
        pad("B1", 0.0, 1.5, 1),
        pad("B2", 20.0, 1.5, 1),
    ];
    for (i, y) in [-2.0, -1.0, 0.0, 1.0, 2.0, 3.0].into_iter().enumerate() {
        pads.push(pad(&format!("W{i}"), 10.0, y, 2));
    }
    Router::from_parts(
        copper(
            pads,
            tracks.into_iter().map(|t| (t, Some(0))).collect(),
            Vec::new(),
        ),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["DP".into(), "DM".into(), "GND".into()],
    )
}

#[test]
fn a_pair_routed_as_one_passes_an_obstacle_on_the_same_side() {
    let ask = |y: f64| Request {
        from: Pt::new(0.0, y),
        from_layers: None,
        to: Pt::new(20.0, y),
        to_layers: None,
        width: Some(0.2),
    };
    let board = setup(8.0);
    let below = |l: &Laying| swing(l).1 < -2.0;
    let above = |l: &Laying| swing(l).0 > 3.0;

    // Routed one after the other, the first hugs the wall below, leaving no
    // room between: its partner has to go round the first's pad to keep
    // beside it.
    let first = route_with(
        &pair_router(Vec::new()),
        &board,
        |_| Style::Diagonal,
        ask(0.0),
    )
    .unwrap();
    let r = pair_router(first.tracks.clone());
    let guide = pair::along(&first);
    let second = route_along(
        &r,
        &board,
        |_| Style::Diagonal,
        ask(1.5),
        Steer::guided(&guide),
    )
    .unwrap();
    assert!(below(&first) && below(&second) && second.vias.is_empty());
    assert!(swing(&second).1 < swing(&first).1);

    // The first laid leaving room for its partner, they keep together
    // without.
    let a = pair::lead(
        &pair_router(Vec::new()),
        &board,
        Style::Diagonal,
        (0, 1),
        ask(0.0),
        Steer::default(),
    )
    .unwrap();
    assert!(a.tracks.iter().all(|t| (t.width - 0.2).abs() < 1e-9));
    let guide = pair::along(&a);
    let b = route_along(
        &pair_router(a.tracks.clone()),
        &board,
        |_| Style::Diagonal,
        ask(1.5),
        Steer::guided(&guide),
    )
    .unwrap();
    // Side by side: the partner's furthest point is about a pitch from the
    // first's.
    let reach = |l: &Laying| if below(&a) { swing(l).1 } else { swing(l).0 };
    assert!(
        (reach(&a) - reach(&b)).abs() < 0.6,
        "{:?} {:?}",
        swing(&a),
        swing(&b)
    );
    assert!(
        (below(&a) && below(&b)) || (above(&a) && above(&b)),
        "{:?} {:?}",
        swing(&a),
        swing(&b)
    );
}

#[test]
fn a_pairs_connections_are_matched_by_their_pads() {
    use crate::connections::Connection;
    let list = vec![
        Connection {
            net: 0,
            from: end("U1", 0.0, 0.0),
            to: end("J1", 20.0, 0.0),
        },
        Connection {
            net: 1,
            from: end("J1", 20.0, 1.0),
            to: end("U1", 0.0, 1.0),
        },
        Connection {
            net: 1,
            from: end("U2", 50.0, 1.0),
            to: end("J2", 60.0, 1.0),
        },
        Connection {
            net: 0,
            from: end("U2", 50.0, 0.0),
            to: end("J2", 60.0, 0.0),
        },
    ];
    let m = pair::matched(&list, 0, 1);
    assert_eq!(m.len(), 2);
    // Turned to run the same way as its partner.
    assert_eq!(m[0].1 .0.at, Pt::new(0.0, 1.0));
    assert_eq!(m[1].1 .0.at, Pt::new(50.0, 1.0));
}

#[test]
fn a_sketched_bundle_pairs_each_connection_with_its_partner_nearest() {
    // Nets 0 and 1 a pair, net 2 not; two connections of each pair net.
    let c = |a: (f64, f64), b: (f64, f64)| (end("U1", a.0, a.1), end("J1", b.0, b.1));
    let ordered = vec![
        c((0.0, 0.0), (20.0, 0.0)),
        c((0.0, 5.0), (20.0, 5.0)),
        c((0.0, 1.0), (20.0, 1.0)),
        c((0.0, 2.0), (20.0, 2.0)),
        c((0.0, 6.0), (20.0, 6.0)),
    ];
    let nets = [Some(0), Some(0), Some(1), Some(2), Some(1)];
    let m = sketch::matched(&ordered, &nets, &[(0, 1)]);
    assert_eq!(m, vec![Some(2), Some(4), Some(0), None, Some(1)]);
}

#[test]
fn a_sketched_pair_goes_the_way_the_stroke_does() {
    let ask = |y: f64| Request {
        from: Pt::new(0.0, y),
        from_layers: None,
        to: Pt::new(20.0, y),
        to_layers: None,
        width: Some(0.2),
    };
    let board = setup(8.0);
    // Unsteered it goes below the wall; a stroke over the top takes both
    // over it.
    let stroke = Guide::new(
        vec![Pt::new(0.0, 0.75), Pt::new(10.0, 5.5), Pt::new(20.0, 0.75)],
        1.0,
    );
    let a = pair::lead(
        &pair_router(Vec::new()),
        &board,
        Style::Diagonal,
        (0, 1),
        ask(0.0),
        Steer::guided(&stroke),
    )
    .unwrap();
    let guide = pair::along(&a);
    let b = route_along(
        &pair_router(a.tracks.clone()),
        &board,
        |_| Style::Diagonal,
        ask(1.5),
        Steer::guided(&guide),
    )
    .unwrap();
    assert!(
        swing(&a).0 > 3.0 && swing(&b).0 > 3.0,
        "{:?} {:?}",
        swing(&a),
        swing(&b)
    );
}

#[test]
fn lanes_are_the_longest_run_in_order_at_both_ends() {
    use super::bus::in_lanes;
    let sides = |near: &[f64], far: &[f64]| -> Vec<(f64, f64)> {
        near.iter().copied().zip(far.iter().copied()).collect()
    };
    let (lanes, rest) = in_lanes(&sides(
        &[0.0, 1.0, 2.0, 3.0, 4.0],
        &[0.0, 1.0, 3.0, 2.0, 4.0],
    ));
    assert_eq!(lanes, vec![0, 1, 2, 4]);
    assert_eq!(rest, vec![3]);
    let (lanes, rest) = in_lanes(&sides(&[0.0, 1.0, 2.0, 3.0], &[3.0, 2.0, 1.0, 0.0]));
    assert_eq!(lanes.len(), 1);
    assert_eq!(rest.len(), 3);
    // Given out of near order, the lanes come back in near order.
    let (lanes, rest) = in_lanes(&sides(&[2.0, 0.0, 1.0], &[2.0, 0.0, 1.0]));
    assert_eq!(lanes, vec![1, 2, 0]);
    assert!(rest.is_empty());
}

#[test]
fn offset_moves_a_line_to_its_left() {
    use super::bus::offset;
    let line = [Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
    let near = |got: Option<Vec<Pt>>, want: &[(f64, f64)]| {
        let got = got.expect("offsets");
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (p, (x, y)) in got.iter().zip(want) {
            assert!(p.distance(Pt::new(*x, *y)) < 1e-9, "{got:?}");
        }
    };
    near(offset(&line, 1.0), &[(0.0, 1.0), (9.0, 1.0), (9.0, 10.0)]);
    near(
        offset(&line, -1.0),
        &[(0.0, -1.0), (11.0, -1.0), (11.0, 10.0)],
    );
}

#[test]
fn offset_drops_a_piece_that_collapses() {
    use super::bus::offset;
    let line = [
        Pt::new(0.0, 0.0),
        Pt::new(10.0, 0.0),
        Pt::new(11.0, 1.0),
        Pt::new(11.0, 3.0),
    ];
    let got = offset(&line, 2.0).expect("offsets");
    let want = [(0.0, 2.0), (9.0, 2.0), (9.0, 3.0)];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (p, (x, y)) in got.iter().zip(want) {
        assert!(p.distance(Pt::new(x, y)) < 1e-9, "{got:?}");
    }
    let sharp = [Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(5.0, 5.0)];
    assert!(offset(&sharp, 1.0).is_none());
}

#[test]
fn trim_cuts_a_line_back_along_it() {
    use super::bus::trim;
    let line = [Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
    let got = trim(&line, 2.0, 3.0, 1.0).expect("trims");
    let want = [(2.0, 0.0), (10.0, 0.0), (10.0, 7.0)];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (p, (x, y)) in got.iter().zip(want) {
        assert!(p.distance(Pt::new(x, y)) < 1e-9, "{got:?}");
    }
    assert!(trim(&line, 15.0, 6.0, 1.0).is_none());
}

#[test]
fn staggers_start_outer_lanes_later() {
    use super::bus::staggers;
    let ends = [Pt::new(0.0, 0.0), Pt::new(0.0, 1.0), Pt::new(0.0, 2.0)];
    let into = Pt::new(1.0, 0.0);
    let at = |ys: [f64; 3]| -> Vec<f64> {
        let pads: Vec<Pt> = ys.iter().map(|y| Pt::new(-5.0, *y)).collect();
        staggers(&ends, &pads, into, 0.5)
    };
    assert_eq!(at([-10.0, -10.0, -10.0]), vec![1.0, 0.5, 0.0]);
    assert_eq!(at([10.0, 10.0, 10.0]), vec![0.0, 0.5, 1.0]);
    assert_eq!(at([-10.0, -10.0, 10.0]), vec![0.5, 0.0, 0.0]);
}

#[test]
fn places_centre_the_bus_on_the_spine() {
    use super::bus::places;
    let close = |got: (Vec<f64>, f64), want: (&[f64], f64)| {
        assert_eq!(got.0.len(), want.0.len());
        for (a, b) in got.0.iter().zip(want.0) {
            assert!((a - b).abs() < 1e-9, "{got:?}");
        }
        assert!((got.1 - want.1).abs() < 1e-9, "{got:?}");
    };
    close(
        places(&[0.25, 0.25, 0.25], &[0.2, 0.2]),
        (&[-0.45, 0.0, 0.45], 0.625),
    );
    close(
        places(&[0.25, 0.5, 0.25], &[0.2, 0.2]),
        (&[-0.575, 0.0, 0.575], 0.75),
    );
}

#[test]
fn side_is_positive_to_the_left_going_along() {
    use super::bus::side;
    let trunk = (Pt::new(0.0, 0.0), Pt::new(10.0, 0.0));
    assert!((side(trunk, Pt::new(5.0, 2.0)) - 2.0).abs() < 1e-12);
    assert!((side(trunk, Pt::new(5.0, -2.0)) + 2.0).abs() < 1e-12);
}

#[test]
fn uct_picks_by_score_and_skips_what_is_done() {
    use super::mcts::pick;
    // 1.27 against 1.56; the third is done.
    assert_eq!(
        pick(&[(5, 4.0, false), (1, 0.5, false), (4, 3.9, true)], 10),
        Some(1)
    );
    assert_eq!(pick(&[(50, 40.0, false), (50, 30.0, false)], 100), Some(0));
    assert_eq!(pick(&[(2, 1.0, false), (2, 1.0, false)], 4), Some(0));
    assert_eq!(pick(&[(2, 1.0, true), (3, 2.0, true)], 5), None);
}

#[test]
fn a_rollout_that_routes_more_always_earns_more() {
    use super::mcts::reward;
    assert!(reward(2, 3, 9.0) > reward(1, 3, 0.0));
    assert!(reward(1, 3, 1.5) > reward(1, 3, 1.6));
    for (done, of, quality) in [(0, 3, 0.0), (3, 3, 0.0), (0, 5, 100.0), (5, 5, -1.0)] {
        let r = reward(done, of, quality);
        assert!((0.0..=1.0).contains(&r), "{r}");
    }
}

#[test]
fn the_soft_toll_charges_only_another_route_s_room() {
    use crate::engine::{Toll, Window};
    // GND R1 to R3; a +3V3 pad U0 that can't move above the way, and a
    // +3V3 track below it that may.
    let track = crate::test_copper::track(&[(5.0, -3.0), (15.0, -3.0)]);
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    pads.push(pad("U0", 10.0, 3.0, 1));
    let real = Router::from_parts(
        copper(pads, vec![(track.clone(), Some(2))], Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let may = crate::shove::Pushable {
        tracks: std::collections::HashSet::from([track.id]),
        vias: Default::default(),
    };
    let soft = real.squeezing(&may.tracks, &may.vias);
    let setup = setup(5.0);
    let job = crate::engine::Job {
        router: &soft,
        setup: &setup,
        style_of: &|_| Style::Diagonal,
    };
    let window = Window::round(
        Pt::ORIGIN,
        Pt::new(20.0, 0.0),
        &setup.outline.outline,
        Some(5.0),
    )
    .unwrap();
    let start = real.start_at(Pt::ORIGIN, TOP);
    let (shut, toll) = super::push::soft_grid(&job, &real, (start, 0.1), &window);
    let at = |x: f64, y: f64| window.index(window.snap(Pt::new(x, y)));
    // In the track's room: open, at a toll, a via there too.
    let room = at(10.0, -2.7);
    assert!(!shut[0][room]);
    assert_eq!(toll.step(0, room), tuning::current().push.toll);
    assert_eq!(toll.via(room), tuning::current().push.toll);
    // Over its copper: shut.
    assert!(shut[0][at(10.0, -3.0)]);
    // By the pad: shut, as Maze has it, and no toll.
    let by_pad = at(10.0, 2.35);
    assert!(shut[0][by_pad]);
    assert_eq!(toll.step(0, by_pad), 1.0);
    // Free space: free.
    let free = at(10.0, 0.0);
    assert!(!shut[0][free]);
    assert_eq!(toll.step(0, free), 1.0);
    assert_eq!(toll.via(free), 1.0);
}

#[test]
fn rip_up_leaves_pushing_layings_be() {
    let laying = |y: f64, pushes: bool| {
        let track = crate::test_copper::track(&[(0.0, y), (10.0, y)]);
        let mut shoved = crate::shove::Shoved::default();
        if pushes {
            shoved
                .tracks
                .push(crate::test_copper::track(&[(0.0, 9.0), (10.0, 9.0)]));
        }
        Laying {
            route: crate::laid::LaidRoute {
                id: uuid::Uuid::new_v4(),
                style: Style::Diagonal,
                width: 0.2,
                from: Pt::new(0.0, y),
                from_pad: None,
                to: Pt::new(10.0, y),
                to_pad: None,
                legs: Vec::new(),
                tracks: vec![track.id],
                vias: Vec::new(),
                fingerprint: 0,
                extra: Default::default(),
            },
            tracks: vec![track],
            vias: Vec::new(),
            more: Vec::new(),
            shoved,
        }
    };
    // Connection 0 stuck at (5, 0); 1 pushed copper right there, 2 didn't
    // and is a little further.
    let laid = vec![None, Some(laying(0.0, true)), Some(laying(1.0, false))];
    let nets = vec![Some(0), Some(1), Some(2)];
    let offered = super::rip_up::in_the_way(Pt::new(5.0, 0.0), 0, &nets, &laid);
    assert_eq!(offered, vec![2]);
}

#[test]
fn a_route_ending_at_a_taken_up_routes_via_goes_with_it() {
    // Three routes of one net: the second ends at the first's via, the
    // third at the second's; and one of another net over the first's via.
    let laying = |points: &[(f64, f64)], via: Option<(f64, f64)>| {
        let r = router(&[]);
        let mut laying =
            route_with(&r, &setup(5.0), |_| Style::Diagonal, request()).expect("routed");
        laying.tracks[0].points = points.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        laying.vias = via
            .map(|(x, y)| crate::board::Via {
                id: Uuid::new_v4(),
                at: Pt::new(x, y),
                diameter: 0.6,
                drill: 0.3,
                span: None,
                net: None,
            })
            .into_iter()
            .collect();
        laying
    };
    let first = laying(&[(0.0, 0.0), (5.0, 0.0)], Some((5.0, 0.0)));
    let second = laying(&[(5.0, 0.0), (5.0, 9.0)], Some((5.0, 9.0)));
    let third = laying(&[(9.0, 9.0), (5.0, 9.0)], None);
    let other = laying(&[(5.0, 0.0), (9.0, 0.0)], None);
    let laid = [Some(&first), Some(&second), Some(&third), Some(&other)];
    let nets = [Some(0), Some(0), Some(0), Some(1)];
    assert_eq!(rip_up::leaning(&[0], &nets, &laid), vec![1, 2]);
    assert_eq!(rip_up::leaning(&[1], &nets, &laid), vec![2]);
    assert!(rip_up::leaning(&[2], &nets, &laid).is_empty());
}
