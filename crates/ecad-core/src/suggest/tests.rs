use super::*;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad};
use crate::topo::{Guide, LayerPaint};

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
        ],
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
