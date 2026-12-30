use super::outlines::{capsule, circle, shape_contains, signed_area};
use super::*;
use crate::board::Track;
use crate::rules::FabLimits;
use crate::test_copper::{copper, hole, pad};

/// The gap between every pair of nets.
const GAP: f64 = 0.3;

/// A 20 mm square board with `zones`.
fn board(zones: Vec<Zone>) -> Board {
    Board {
        outline: vec![
            Pt::new(0.0, 0.0),
            Pt::new(20.0, 0.0),
            Pt::new(20.0, 20.0),
            Pt::new(0.0, 20.0),
        ],
        zones,
        ..Board::default()
    }
}

fn limits() -> NetLimits {
    NetLimits::uniform(GAP, FabLimits::default())
}

/// Fill `board`'s pours round `c`, each pour on the net given.
fn fill(board: &Board, mut c: BoardCopper, nets: Vec<Option<usize>>) -> Vec<Fill> {
    c.zone_nets = nets;
    let priorities: Vec<i32> = board
        .zones
        .iter()
        .map(|z| z.priority.unwrap_or(0))
        .collect();
    fill_zones(board, &c, &limits(), &priorities)
}

fn filled_at(fill: &Fill, x: f64, y: f64) -> bool {
    fill.contains(Pt::new(x, y))
}

#[test]
fn outlines_are_anticlockwise_and_cover_enough() {
    let c = circle(Pt::ORIGIN, 1.0);
    assert!(signed_area(&c) > 0.0);
    // Drawn outside the circle: the flats are at least the radius away.
    assert!(signed_area(&c) / 2.0 >= std::f64::consts::PI - 1e-9);
    let k = capsule(Pt::ORIGIN, Pt::new(10.0, 0.0), 1.0);
    assert!(signed_area(&k) > 0.0);
    assert!(shape_contains(std::slice::from_ref(&k), Pt::new(5.0, 0.99)));
    assert!(shape_contains(
        std::slice::from_ref(&k),
        Pt::new(-0.99, 0.0)
    ));
    assert!(!shape_contains(&[k], Pt::new(5.0, 1.2)));
}

#[test]
fn an_empty_board_fills_up_to_the_edge_margin() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let fills = fill(&b, copper(Vec::new(), Vec::new(), Vec::new()), vec![None]);
    let edge = limits().fab.edge;
    let inner = (20.0 - 2.0 * edge).powi(2);
    assert!(
        fills[0].area <= inner + 1e-6 && fills[0].area > inner - 0.5,
        "{}",
        fills[0].area
    );
    assert!(filled_at(&fills[0], 10.0, 10.0));
    assert!(!filled_at(&fills[0], edge / 2.0, 10.0));
}

#[test]
fn other_nets_get_their_gap() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let c = copper(
        vec![pad("R1", 3.0, 3.0, 0), pad("R2", 10.0, 10.0, 1)],
        Vec::new(),
        Vec::new(),
    );
    let fills = fill(&b, c, vec![Some(0)]);
    let f = &fills[0];
    // The +3V3 pad (radius 0.5) sits in a hole GAP wider.
    assert!(!filled_at(f, 10.0, 10.0));
    assert!(!filled_at(f, 10.0, 10.5 + GAP / 2.0));
    assert!(filled_at(f, 10.0, 10.5 + GAP + 0.1));
}

#[test]
fn a_pour_keeps_from_a_plated_hole_past_a_thin_ring() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let mut drilled = pad("J1", 10.0, 10.0, 1);
    drilled.drill = Some(0.9);
    let c = BoardCopper {
        zone_nets: vec![Some(0)],
        ..copper(
            vec![pad("R1", 3.0, 3.0, 0), drilled],
            Vec::new(),
            Vec::new(),
        )
    };
    let from_edge = |plated_hole: Option<f64>, off: f64| {
        let fab = FabLimits {
            hole_track: GAP,
            plated_hole,
            ..FabLimits::default()
        };
        let fills = fill_zones(&b, &c, &NetLimits::uniform(GAP, fab), &[0]);
        filled_at(&fills[0], 10.0, 10.5 + off)
    };
    // The ring is 0.05 mm, so the pour stops that much short of the gap.
    let hole = Some(GAP + 0.25);
    assert!(from_edge(None, GAP + 0.1) && !from_edge(hole, GAP + 0.1));
    assert!(!from_edge(hole, GAP + 0.18) && from_edge(hole, GAP + 0.22));
}

#[test]
fn own_pads_join_by_four_spokes() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let c = copper(vec![pad("R1", 5.0, 5.0, 0)], Vec::new(), Vec::new());
    let f = &fill(&b, c, vec![Some(0)])[0];
    let ring = 0.5 + GAP / 2.0;
    // Across the clearance ring along each spoke...
    assert!(filled_at(f, 5.0 + ring, 5.0));
    assert!(filled_at(f, 5.0, 5.0 - ring));
    // ...but not between them.
    let d = ring / std::f64::consts::SQRT_2;
    assert!(!filled_at(f, 5.0 + d, 5.0 + d));
    assert_eq!(f.islands, 0);
}

#[test]
fn islands_are_taken_out_unless_kept() {
    // A +3V3 track across the board cuts off the right-hand side, which has
    // no GND on it.
    let fence = Track::new(
        CopperLayer::Top,
        0.5,
        vec![Pt::new(15.0, -1.0), Pt::new(15.0, 21.0)],
    );
    let c = || {
        copper(
            vec![pad("R1", 5.0, 5.0, 0), pad("R2", 15.0, 10.0, 1)],
            vec![(fence.clone(), Some(1))],
            Vec::new(),
        )
    };
    let gone = &fill(
        &board(vec![Zone::new("GND", CopperLayer::Top)]),
        c(),
        vec![Some(0)],
    )[0];
    assert_eq!(gone.islands, 1);
    assert!(!filled_at(gone, 18.0, 10.0));
    assert!(filled_at(gone, 10.0, 10.0));

    let mut kept = Zone::new("GND", CopperLayer::Top);
    kept.keep_islands = true;
    let kept = &fill(&board(vec![kept]), c(), vec![Some(0)])[0];
    assert_eq!(kept.islands, 0);
    assert!(filled_at(kept, 18.0, 10.0));
}

#[test]
fn a_higher_pour_is_filled_round() {
    let mut power = Zone::new("+3V3", CopperLayer::Top);
    power.outline = vec![
        Pt::new(12.0, 12.0),
        Pt::new(18.0, 12.0),
        Pt::new(18.0, 18.0),
        Pt::new(12.0, 18.0),
    ];
    power.priority = Some(1);
    let ground = Zone::new("GND", CopperLayer::Top);
    let b = board(vec![ground, power]);
    let fills = fill(
        &b,
        copper(Vec::new(), Vec::new(), Vec::new()),
        vec![None, None],
    );
    // Ground keeps out of the power pour and its gap; power fills it.
    assert!(!filled_at(&fills[0], 15.0, 15.0));
    assert!(!filled_at(&fills[0], 12.0 - GAP / 2.0, 15.0));
    assert!(filled_at(&fills[0], 5.0, 5.0));
    assert!(filled_at(&fills[1], 15.0, 15.0));
    assert_eq!((fills[0].priority, fills[1].priority), (0, 1));
}

#[test]
fn signal_fills_before_power_before_ground() {
    assert!(kind_priority(BaseClass::Signal) > kind_priority(BaseClass::Power));
    assert!(kind_priority(BaseClass::Power) > kind_priority(BaseClass::Ground));
}

#[test]
fn a_pour_in_two_pieces_keeps_clear_in_both() {
    // A board shaped like a U, a pour across both its arms.
    let mut b = board(vec![Zone {
        outline: [(0.0, 10.0), (20.0, 10.0), (20.0, 20.0), (0.0, 20.0)]
            .map(|(x, y)| Pt::new(x, y))
            .to_vec(),
        keep_islands: true,
        ..Zone::new("GND", CopperLayer::Top)
    }]);
    b.outline = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 20.0),
        (13.0, 20.0),
        (13.0, 5.0),
        (7.0, 5.0),
        (7.0, 20.0),
        (0.0, 20.0),
    ]
    .map(|(x, y)| Pt::new(x, y))
    .to_vec();
    let pads = vec![
        pad("R1", 3.5, 15.0, 1),
        pad("R2", 16.5, 15.0, 1),
        pad("R3", 16.5, 12.0, 0),
    ];
    let f = &fill(&b, copper(pads, Vec::new(), Vec::new()), vec![Some(0)])[0];
    assert_eq!(f.shapes.len(), 2);
    for x in [3.5, 16.5] {
        assert!(!filled_at(f, x, 15.0), "over the pad at {x}");
        assert!(filled_at(f, x, 17.0));
    }
    // Its own pad, joined by a spoke.
    assert!(filled_at(f, 16.5, 12.0));
}

#[test]
fn a_pour_drawn_from_its_pads_middle_stays() {
    // The pad's middle is a corner of the pour, or on a side of it.
    for (x, y) in [(5.0, 5.0), (5.0, 7.0), (12.0, 9.0), (8.0, 12.0)] {
        let b = board(vec![Zone {
            outline: [(5.0, 5.0), (12.0, 5.0), (12.0, 12.0), (5.0, 12.0)]
                .map(|(x, y)| Pt::new(x, y))
                .to_vec(),
            ..Zone::new("GND", CopperLayer::Top)
        }]);
        let c = copper(vec![pad("R1", x, y, 0)], Vec::new(), Vec::new());
        let f = &fill(&b, c, vec![Some(0)])[0];
        assert!(filled_at(f, 9.0, 8.0), "from the pad at {x}, {y}");
    }
}

#[test]
fn a_pour_keeps_a_pads_own_clearance() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let with = |own: Option<f64>| {
        let (mut bare, mut other, mut mine) = (
            hole("H1", 5.0, 14.0, 2.0),
            pad("J1", 14.0, 14.0, 1),
            pad("R1", 10.0, 5.0, 0),
        );
        for pad in [&mut bare, &mut other, &mut mine] {
            pad.clearance = own;
        }
        let c = copper(vec![bare, other, mine], Vec::new(), Vec::new());
        fill(&b, c, vec![Some(0)]).remove(0)
    };
    let (plain, wide, close) = (with(None), with(Some(1.0)), with(Some(0.15)));
    // Straight up from the hole's edge, and from the other net's pad's.
    let by_hole = |f: &Fill, off: f64| filled_at(f, 5.0, 15.0 + off);
    let by_pad = |f: &Fill, off: f64| filled_at(f, 14.0, 14.5 + off);
    assert!(by_hole(&plain, 0.4) && by_pad(&plain, 0.4));
    assert!(!by_hole(&wide, 0.95) && by_hole(&wide, 1.05));
    assert!(!by_pad(&wide, 0.95) && by_pad(&wide, 1.05));
    assert!(!by_pad(&plain, 0.2) && by_pad(&close, 0.2));
    // Its own net's pad keeps the pour's gap, for its spokes to cross.
    let by_own = |f: &Fill| filled_at(f, 10.0 + 0.6, 5.0 + 0.6);
    assert!(by_own(&plain) && by_own(&wide));
}
