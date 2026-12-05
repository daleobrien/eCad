use super::outlines::{capsule, circle, shape_contains, signed_area, Contour};
use super::*;
use crate::board::Track;
use crate::rules::FabLimits;
use crate::test_copper::{copper, pad};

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
    fill.shapes.iter().any(|shape| {
        let contours: Vec<Contour> = shape
            .iter()
            .map(|c| c.iter().map(|p| [p.x, p.y]).collect())
            .collect();
        shape_contains(&contours, Pt::new(x, y))
    })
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
}

#[test]
fn signal_fills_before_power_before_ground() {
    assert!(kind_priority(BaseClass::Signal) > kind_priority(BaseClass::Power));
    assert!(kind_priority(BaseClass::Power) > kind_priority(BaseClass::Ground));
}
