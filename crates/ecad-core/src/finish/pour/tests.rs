use uuid::Uuid;

use super::*;
use crate::board::{CopperLayer, Track, Via};
use crate::copper_index::spacing::too_close;
use crate::outlines::{capsule, circle, shape_contains, signed_area};
use crate::rules::FabLimits;
use crate::test_copper::{copper, hole, pad, track};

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
fn a_pour_keeps_from_a_bare_hole_what_a_track_does() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let mut slot = hole("H2", 14.0, 14.0, 2.0);
    slot.slot = Some((Pt::new(13.0, 14.0), Pt::new(15.0, 14.0)));
    let mine = pad("R1", 10.0, 4.0, 0);
    let c = BoardCopper {
        zone_nets: vec![Some(0)],
        ..copper(
            vec![hole("H1", 5.0, 14.0, 2.0), slot, mine],
            Vec::new(),
            Vec::new(),
        )
    };
    // The nets' gap is less than either of the fab's.
    let limits = |bare_hole: Option<f64>| {
        let fab = FabLimits {
            hole_track: 0.5,
            bare_hole,
            ..FabLimits::default()
        };
        NetLimits::uniform(0.2, fab)
    };
    // Unset, it's the plated hole's; typed, it's that, wider or narrower.
    for (bare_hole, needs) in [(None, 0.5), (Some(0.8), 0.8), (Some(0.3), 0.3)] {
        let limits = limits(bare_hole);
        let fills = fill_zones(&b, &c, &limits, &[0]);
        for x in [5.0, 13.5] {
            assert!(!filled_at(&fills[0], x, 15.0 + needs - 0.02), "{needs}");
            assert!(filled_at(&fills[0], x, 15.0 + needs + 0.03), "{needs}");
        }
        // Design Check holds a track beside the hole to the same.
        let problems = |off: f64| {
            let y = 15.0 + off + 0.1;
            let mut c = c.clone();
            c.tracks = vec![track(&[(2.0, y), (18.0, y)])];
            c.group.push(c.group.len());
            too_close(&c, &limits).len()
        };
        assert_eq!((problems(needs - 0.02), problems(needs + 0.03)), (2, 0));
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

/// Two +3V3 tracks up the board at x = 10, one from each edge, that leave
/// the pour a neck `wide` between their ends' room.
fn necked(wide: f64) -> Vec<(Track, Option<usize>)> {
    let end = 0.1 + GAP + wide / 2.0;
    let up = |from: f64, to: f64| {
        let points = vec![Pt::new(10.0, from), Pt::new(10.0, to)];
        (Track::new(CopperLayer::Top, 0.2, points), Some(1))
    };
    vec![up(-1.0, 10.0 - end), up(10.0 + end, 21.0)]
}

fn pour_past(tracks: Vec<(Track, Option<usize>)>, right: Option<usize>) -> Fill {
    pour_with(tracks, right, None)
}

/// [`pour_past`], with the pour's own least neck.
fn pour_with(tracks: Vec<(Track, Option<usize>)>, right: Option<usize>, neck: Option<f64>) -> Fill {
    let mut pads = vec![pad("R1", 4.0, 4.0, 0), pad("R2", 10.0, 2.0, 1)];
    pads.extend(right.map(|net| pad("R3", 16.0, 16.0, net)));
    let b = board(vec![Zone {
        neck,
        ..Zone::new("GND", CopperLayer::Top)
    }]);
    fill(&b, copper(pads, tracks, Vec::new()), vec![Some(0)]).remove(0)
}

#[test]
fn a_neck_too_thin_to_make_goes_and_one_that_joins_stays() {
    let track = limits().fab.track;
    // Under the fab's narrowest: the far side is cut off, so dead without a
    // pad of its own.
    let thin = pour_past(necked(track * 0.8), None);
    assert!(!filled_at(&thin, 10.0, 10.0) && !filled_at(&thin, 16.0, 10.0));
    assert_eq!((thin.shapes.len(), thin.islands), (1, 1));
    let thin = pour_past(necked(track * 0.8), Some(0));
    assert_eq!((thin.shapes.len(), thin.islands), (2, 0));
    // One the fab can make joins the two sides, thin as it is.
    let joins = pour_past(necked(track * 1.4), Some(0));
    assert!(filled_at(&joins, 10.0, 10.0) && filled_at(&joins, 16.0, 10.0));
    assert_eq!(joins.shapes.len(), 1);
}

#[test]
fn a_thin_neck_that_joins_nothing_new_goes() {
    // The same neck, and a wide way round.
    let mut tracks = necked(limits().fab.track * 1.4);
    tracks[1].0.points[1] = Pt::new(10.0, 15.0);
    let round = pour_past(tracks, Some(0));
    assert!(!filled_at(&round, 10.0, 10.0) && filled_at(&round, 10.0, 18.0));
    assert_eq!(round.shapes.len(), 1);
}

#[test]
fn a_pours_corners_are_rounded_and_keep_the_gap() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let f = &fill(&b, copper(Vec::new(), Vec::new(), Vec::new()), vec![None])[0];
    let edge = limits().fab.edge;
    let from_corner = |off: f64| filled_at(f, edge + off, edge + off);
    assert!(!from_corner(0.07) && from_corner(0.1));
    // No corner turns by more than a step of the arc.
    let ring = &f.shapes[0][0];
    let n = ring.len();
    for i in 0..n {
        let (a, b, c) = (ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
        let (u, v) = ((b - a).unit().unwrap(), (c - b).unit().unwrap());
        assert!(u.dot(v) > 0.9, "sharp at {b:?}");
    }
}

#[test]
fn a_blocked_spoke_is_left_off() {
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    // A +3V3 pad just right of the GND one, over the end of its spoke.
    let pads = vec![pad("R1", 5.0, 5.0, 0), pad("R2", 6.4, 5.0, 1)];
    let f = &fill(&b, copper(pads, Vec::new(), Vec::new()), vec![Some(0)])[0];
    let ring = 0.5 + GAP / 2.0;
    assert!(!filled_at(f, 5.0 + ring - 0.1, 5.0) && filled_at(f, 5.0 - ring, 5.0));
}

#[test]
fn islands_only_vias_join_to_each_other_are_taken_out() {
    // A fence cuts the right-hand side off on both faces, and a stitching
    // via there joins the two.
    let fence = |layer| {
        let points = vec![Pt::new(15.0, -1.0), Pt::new(15.0, 21.0)];
        (Track::new(layer, 0.5, points), Some(1))
    };
    let filled = |x: f64, bottom_fence: bool| {
        let mut b = board(vec![
            Zone::new("GND", CopperLayer::Top),
            Zone::new("GND", CopperLayer::Bottom),
        ]);
        let stitch = |x| Via {
            id: Uuid::new_v4(),
            at: Pt::new(x, 10.0),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: Some("GND".into()),
        };
        b.vias = vec![stitch(x), stitch(8.0)];
        let mut tracks = vec![fence(CopperLayer::Top)];
        if bottom_fence {
            tracks.push(fence(CopperLayer::Bottom));
        }
        let mut other = pad("R2", 15.0, 10.0, 1);
        other.layers |= 2;
        let pads = vec![pad("R1", 4.0, 4.0, 0), other];
        let mut c = copper(pads, tracks, b.vias.clone());
        c.via_nets = vec![Some(0); 2];
        fill(&b, c, vec![Some(0), Some(0)])
    };
    let dead = filled(18.0, true);
    assert!(dead
        .iter()
        .all(|f| !filled_at(f, 18.0, 5.0) && f.islands == 1));
    // The left side's bottom reaches the pad through the other via.
    assert!(filled_at(&dead[1], 5.0, 15.0));
    // With the bottom whole, the top's right side reaches it that way.
    let alive = filled(18.0, false);
    assert!(filled_at(&alive[0], 18.0, 5.0));
}

#[test]
fn a_scrap_at_one_pad_is_taken_out() {
    // A +3V3 track round the GND pad leaves it a pocket.
    let round = [
        (8.8, 8.8),
        (11.2, 8.8),
        (11.2, 11.2),
        (8.8, 11.2),
        (8.8, 8.8),
    ];
    let round = round.map(|(x, y)| Pt::new(x, y)).to_vec();
    let pads = vec![pad("R1", 10.0, 10.0, 0), pad("R2", 8.8, 8.8, 1)];
    let fence = (Track::new(CopperLayer::Top, 0.1, round), Some(1));
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let f = &fill(&b, copper(pads, vec![fence], Vec::new()), vec![Some(0)])[0];
    assert!(f.shapes.is_empty() && f.islands >= 1, "{}", f.area);
}

#[test]
fn a_pours_own_least_neck_is_kept_to() {
    let joined = |wide: f64, neck: Option<f64>| {
        let f = pour_with(necked(wide), Some(0), neck);
        assert_eq!(filled_at(&f, 10.0, 10.0), f.shapes.len() == 1);
        f.shapes.len() == 1
    };
    let track = limits().fab.track;
    // One that joins the two sides goes when it's under the pour's own.
    assert!(joined(0.2, None) && joined(0.2, Some(0.15)));
    assert!(!joined(0.2, Some(0.22)) && !joined(0.2, Some(0.25)));
    assert!(joined(0.6, Some(0.5)) && !joined(0.4, Some(0.5)));
    // It's never let under the fab's.
    assert!(!joined(track * 0.8, Some(track * 0.5)));
}

#[test]
fn spokes_are_as_wide_as_the_least_neck() {
    let past = 4.5 + GAP / 2.0;
    let wide = |neck| {
        let f = pour_with(Vec::new(), None, neck);
        assert!(filled_at(&f, past, 4.1));
        filled_at(&f, past, 4.23)
    };
    assert!(wide(Some(0.5)) && !wide(None));
}

#[test]
fn a_spoke_into_a_gap_too_thin_to_fill_is_left_off() {
    // +3V3 pads to each side, so near that all there's room for between is a
    // neck: it joins above and below, not at its sides.
    let side = |name: &str, x: f64| pad(name, x, 10.0, 1);
    let apart = 1.0 + 2.0 * GAP + 0.18;
    let pads = vec![
        pad("R1", 10.0, 10.0, 0),
        side("R2", 10.0 - apart),
        side("R3", 10.0 + apart),
    ];
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let f = &fill(&b, copper(pads, Vec::new(), Vec::new()), vec![Some(0)])[0];
    let past = 0.5 + GAP / 2.0;
    for (x, y, joined) in [
        (past, 0.0, false),
        (-past, 0.0, false),
        (0.0, past, true),
        (0.0, -past, true),
    ] {
        assert_eq!(filled_at(f, 10.0 + x, 10.0 + y), joined, "at {x}, {y}");
    }
}

#[test]
fn the_end_of_an_arm_is_left_whole() {
    // An arm 0.5 wide, between two tracks and ending at a third.
    let off = 0.1 + GAP + 0.25;
    let line = |from: (f64, f64), to: (f64, f64)| {
        let points = vec![Pt::new(from.0, from.1), Pt::new(to.0, to.1)];
        (Track::new(CopperLayer::Top, 0.2, points), Some(1))
    };
    let tracks = vec![
        line((2.0, 10.0 + off), (12.0, 10.0 + off)),
        line((2.0, 10.0 - off), (12.0, 10.0 - off)),
        line((2.0, 10.0 - off), (2.0, 10.0 + off)),
    ];
    let b = board(vec![Zone::new("GND", CopperLayer::Top)]);
    let f = &fill(&b, copper(Vec::new(), tracks, Vec::new()), vec![None])[0];
    let end = |y: f64| {
        let reach = (0..400).map(|i| 2.1 + f64::from(i) * 0.005);
        reach.into_iter().find(|&x| filled_at(f, x, y)).unwrap()
    };
    // Its middle comes out as far as any of it.
    assert!(end(10.0) <= end(9.9) + 0.006 && end(10.0) <= end(10.1) + 0.006);
}
