use super::*;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad};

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
