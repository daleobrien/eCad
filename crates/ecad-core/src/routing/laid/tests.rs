use std::collections::HashSet;

use uuid::Uuid;

use super::*;
use crate::band::Style;
use crate::board::{Board, CopperLayer, Track, Via};
use crate::board_copper::layer_bit;
use crate::geometry::Pt;
use crate::route::Router;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad, track};
use crate::topo::{Leg, Map, Plan};

const TOP: CopperLayer = CopperLayer::Top;
const HALF: f64 = 0.1;

fn outline() -> Vec<Pt> {
    vec![
        Pt::new(-5.0, -5.0),
        Pt::new(25.0, -5.0),
        Pt::new(25.0, 5.0),
        Pt::new(-5.0, 5.0),
    ]
}

/// GND pads R1 at (0, 0) and R3 at (20, 0), +3V3's U1 at `u1`.
fn router(u1: (f64, f64)) -> Router {
    let c = copper(
        vec![
            pad("R1", 0.0, 0.0, 0),
            pad("R3", 20.0, 0.0, 0),
            pad("U1", u1.0, u1.1, 1),
        ],
        Vec::new(),
        Vec::new(),
    );
    Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    )
}

fn map(r: &Router) -> Map {
    let start = r.start_at(Pt::ORIGIN, TOP);
    Map::new(r, start, HALF, 0.6, &outline().into(), &[TOP])
}

fn pad_ref(r: &Router, x: f64) -> PadRef {
    let pad = r
        .copper()
        .pads
        .iter()
        .find(|p| (p.center.x - x).abs() < 1e-9)
        .unwrap();
    PadRef {
        placement: pad.placement,
        pad: pad.index,
    }
}

/// R1 to R3 laid in `style`, with U1 at `u1`.
fn laid(u1: (f64, f64), style: Style) -> (Router, Laying) {
    let r = router(u1);
    let m = map(&r);
    let top = layer_bit(TOP);
    let to = Pt::new(20.0, 0.0);
    let plan = m.search(&r, Pt::ORIGIN, top, to, top).unwrap();
    let ends = Ends {
        from: Pt::ORIGIN,
        from_pad: Some(pad_ref(&r, 0.0)),
        to,
        to_pad: Some(pad_ref(&r, 20.0)),
    };
    let laying = lay(&r, &m, &plan, (style, 0.2), ends, (0.6, 0.3));
    (r, laying)
}

fn board_with(laying: &Laying) -> Board {
    Board {
        tracks: laying.tracks.clone(),
        vias: laying.vias.clone(),
        routes: vec![laying.route.clone()],
        ..Board::default()
    }
}

#[test]
fn a_laid_route_records_the_pad_it_wraps() {
    // U1 a little below the straight line: the route goes over it.
    let (r, laying) = laid((10.0, -0.3), Style::AnyAngle);
    assert_eq!(laying.tracks.len(), 1);
    assert!(laying.vias.is_empty());
    let route = &laying.route;
    assert_eq!(route.legs.len(), 1);
    let u1 = pad_ref(&r, 10.0);
    assert!(!route.legs[0].wraps.is_empty());
    for wrap in &route.legs[0].wraps {
        assert_eq!(
            wrap.around,
            Anchor::Pad {
                placement: u1.placement,
                pad: u1.pad
            }
        );
        assert!(wrap.offset.y > 0.0, "{wrap:?}");
    }
    assert!(board_with(&laying).routes[0].intact(&board_with(&laying)));
}

#[test]
fn changing_a_routes_copper_by_hand_pins_it() {
    let (_, laying) = laid((10.0, -0.3), Style::Diagonal);
    let mut board = board_with(&laying);
    assert!(board.routes[0].intact(&board));
    assert_eq!(board.routed_tracks().len(), 1);
    board.tracks[0].points[1].y += 0.5;
    assert!(!board.routes[0].intact(&board));
    assert!(board.routed_tracks().is_empty());
    board.forget_pinned_routes();
    assert!(board.routes.is_empty());
}

#[test]
fn a_reflow_keeps_going_the_same_way_round() {
    let (_, laying) = laid((10.0, -0.3), Style::AnyAngle);
    // U1 moves up past the line: found afresh the route would go under
    // it, but it keeps going over.
    let moved = router((10.0, 0.3));
    let m = map(&moved);
    let relaid = reflow(&laying.route, &moved, &m).unwrap();
    assert!(relaid.kept);
    assert!(
        relaid.banded.problems.is_empty(),
        "{:?}",
        relaid.banded.problems
    );
    let points = &relaid.banded.pieces[0].points;
    assert_eq!(points.first(), Some(&Pt::ORIGIN));
    assert_eq!(points.last(), Some(&Pt::new(20.0, 0.0)));
    let highest = points.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!(highest > 1.0, "{points:?}");
}

#[test]
fn a_reflow_follows_its_pads() {
    let (_, laying) = laid((10.0, -0.3), Style::Diagonal);
    // The route's own end pad moves too: its end goes with it.
    let c = copper(
        vec![
            pad("R1", 0.0, 0.0, 0),
            pad("R3", 20.0, 2.0, 0),
            pad("U1", 10.0, -0.3, 1),
        ],
        Vec::new(),
        Vec::new(),
    );
    let moved = Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let m = map(&moved);
    let relaid = reflow(&laying.route, &moved, &m).unwrap();
    let points = &relaid.banded.pieces[0].points;
    assert_eq!(points.last(), Some(&Pt::new(20.0, 2.0)));
    assert!(relaid.banded.problems.is_empty());
}

#[test]
fn tidying_leaves_routed_tracks_as_laid() {
    let (_, laying) = laid((10.0, -0.3), Style::Diagonal);
    let mut board = board_with(&laying);
    // A hand-drawn track of the same width carrying on from its end.
    let end = *laying.tracks[0].points.last().unwrap();
    board
        .tracks
        .push(Track::new(TOP, 0.2, vec![end, Pt::new(end.x + 3.0, end.y)]));
    board.tidy_tracks(&[], None);
    assert_eq!(board.tracks.len(), 2);
    assert!(board.routes[0].intact(&board));
}

#[test]
fn a_moved_pad_carries_its_routes_and_they_land_in_place() {
    let (r, laying) = laid((10.0, -0.3), Style::Diagonal);
    let mut b = board_with(&laying);
    b.outline = outline();
    let u1 = pad_ref(&r, 10.0);
    let moved: HashSet<Uuid> = [u1.placement].into();
    assert!(b.routes[0].carried_by(&moved));
    assert!(!b.routes[0].carried_by(&HashSet::new()));
    // U1 moves up; the route is laid again round it, the same way.
    let moved_router = router((10.0, 0.3));
    let route = b.routes[0].clone();
    let reflowed = board::reflow_one(&b, &moved_router, &[TOP], &route).unwrap();
    assert!(reflowed.kept);
    b.apply_reflows(&[reflowed]);
    assert_eq!(b.tracks.len(), 1);
    assert_eq!(b.routes.len(), 1);
    assert!(b.routes[0].intact(&b));
    assert_ne!(b.tracks[0].id, laying.tracks[0].id);
    assert_eq!(b.routes[0].id, laying.route.id);
}

#[test]
fn a_pad_moved_onto_a_route_lays_it_again_round_the_pad() {
    // Laid straight, with U1 well off the way; then U1 lands on it.
    let (_, laying) = laid((10.0, 3.0), Style::Diagonal);
    let mut b = board_with(&laying);
    b.outline = outline();
    let on_it = router((10.0, 0.0));
    let u1 = pad_ref(&on_it, 10.0);
    let route = b.routes[0].clone();
    assert!(!route.carried_by(&[u1.placement].into()));
    assert!(board::landed_on(&b, &on_it, &route, &[u1.placement].into()));
    assert!(!board::landed_on(&b, &on_it, &route, &HashSet::new()));
    let reflowed = board::reflow_one(&b, &on_it, &[TOP], &route).unwrap();
    b.apply_reflows(&[reflowed]);
    let u1_at = Pt::new(10.0, 0.0);
    for track in &b.tracks {
        for w in track.points.windows(2) {
            let edge =
                crate::geometry::Geometry::distance_to_segment(u1_at, w[0], w[1]) - 0.1 - 0.5;
            assert!(edge >= 0.2 - 1e-6, "{edge} {:?}", track.points);
        }
    }
}

#[test]
fn lay_points_records_as_lay_does() {
    let (r, laying) = laid((10.0, -0.3), Style::AnyAngle);
    let route = &laying.route;
    let points = laying.tracks[0].points.clone();
    let ends = Ends {
        from: route.from,
        from_pad: route.from_pad,
        to: route.to,
        to_pad: route.to_pad,
    };
    let placed = lay_points(
        &r,
        map(&r).start(),
        (laying.tracks[0].layer, route.style, route.width),
        ends,
        points.clone(),
    );
    assert_eq!(placed.route.legs, route.legs);
    assert_eq!(placed.tracks.len(), 1);
    assert_eq!(placed.tracks[0].points, points);
    assert!(placed.vias.is_empty());
    let board = board_with(&placed);
    assert!(board.routes[0].intact(&board));
}

#[test]
fn record_again_keeps_a_route_intact() {
    let (r, laying) = laid((10.0, -0.3), Style::AnyAngle);
    // Its track pushed down a little where it bends.
    let mut pushed = laying.tracks[0].clone();
    for p in pushed.points.iter_mut().skip(1).rev().skip(1) {
        p.y -= 0.1;
    }
    let again = record_again(
        &r,
        &laying.route,
        std::slice::from_ref(&pushed),
        &laying.vias,
    );
    assert_eq!(again.id, laying.route.id);
    assert_eq!(again.tracks, laying.route.tracks);
    assert_eq!(again.legs.len(), laying.route.legs.len());
    assert_eq!((again.from, again.to), (laying.route.from, laying.route.to));
    let board = Board {
        tracks: vec![pushed],
        routes: vec![again.clone()],
        ..Board::default()
    };
    assert!(again.intact(&board));
    assert!(!laying.route.intact(&board));
}

#[test]
fn lay_drawn_finds_its_pads() {
    let r = router((10.0, 10.0));
    let start = r.start_at(Pt::ORIGIN, TOP);
    let id = Uuid::new_v4();
    let to = Pt::new(20.0, 0.0);
    let laying = lay_drawn(
        &r,
        start,
        (TOP, Style::Diagonal, 0.2),
        id,
        vec![Pt::ORIGIN, to],
    );
    assert_eq!(laying.tracks.len(), 1);
    assert_eq!(laying.tracks[0].id, id);
    assert_eq!(laying.route.tracks, vec![id]);
    assert_eq!(laying.route.from_pad, Some(pad_ref(&r, 0.0)));
    assert_eq!(laying.route.to_pad, Some(pad_ref(&r, 20.0)));
    assert!(laying.route.intact(&board_with(&laying)));
    // Ended in the open: that end is a point.
    let open = Pt::new(5.0, 3.0);
    let laying = lay_drawn(
        &r,
        start,
        (TOP, Style::Diagonal, 0.2),
        id,
        vec![Pt::ORIGIN, open],
    );
    assert_eq!(laying.route.to_pad, None);
    assert_eq!(laying.route.to, open);
}

/// Fingerprints are saved in files, so this number must never change.
#[test]
fn a_fingerprint_is_the_number_it_always_was() {
    let end = Pt::new(10.0, -2.5);
    let track = Track::new(TOP, 0.25, vec![Pt::ORIGIN, end]);
    let via = Via {
        id: Uuid::new_v4(),
        at: end,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    assert_eq!(fingerprint([&track], [&via]), 0x3a0f_e57b_7d80_5aa6);
}

/// Where the vias go, laying a way from R1, 3 mm across on the top, by a via
/// at (0, 1.3) on it to R3 on the bottom; or (`back`) the same way from R3.
/// With `between`, a +3V3 track on the bottom runs between that via and R1's
/// middle. And whether the bottom track is clear of it.
fn via_on_r1(between: bool, back: bool) -> (Vec<Pt>, bool) {
    let bottom = CopperLayer::Bottom;
    let (r1, r3, via) = (Pt::ORIGIN, Pt::new(20.0, 3.0), Pt::new(0.0, 1.3));
    let mut pads = vec![pad("R1", r1.x, r1.y, 0), pad("R3", r3.x, r3.y, 0)];
    pads[0].radius = 1.5;
    pads[1].layers = layer_bit(bottom);
    pads.push(pad("U1", -4.0, 0.7, 1));
    pads[2].layers = layer_bit(bottom);
    let mut wall = track(&[(-4.0, 0.7), (10.0, 0.7)]);
    wall.layer = bottom;
    let tracks = between.then_some((wall, Some(2))).into_iter().collect();
    let r = Router::from_parts(
        copper(pads, tracks, Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let leg = |layer, from, to| Leg {
        layer,
        from,
        to,
        portals: Vec::new(),
    };
    let (from, to, legs, start) = if back {
        let legs = vec![leg(bottom, r3, via), leg(TOP, via, r1)];
        (r3, r1, legs, r.start_at(r3, bottom))
    } else {
        let legs = vec![leg(TOP, r1, via), leg(bottom, via, r3)];
        (r1, r3, legs, r.start_at(r1, TOP))
    };
    let m = Map::new(&r, start, HALF, 0.6, &outline().into(), &[TOP, bottom]);
    let ends = Ends {
        from,
        from_pad: Some(pad_ref(&r, from.x)),
        to,
        to_pad: Some(pad_ref(&r, to.x)),
    };
    let style = (Style::AnyAngle, 0.2);
    let laying = lay(&r, &m, &Plan { legs }, style, ends, (0.6, 0.3));
    let clear = laying.tracks.iter().all(|t| {
        r.in_the_way(start, t.layer, HALF, t.points[0], &t.points, to)
            .is_none()
    });
    (laying.vias.iter().map(|v| v.at).collect(), clear)
}

#[test]
fn a_via_on_an_end_pad_moves_to_its_middle_only_if_the_way_on_stays_clear() {
    for back in [false, true] {
        assert_eq!(via_on_r1(false, back), (vec![Pt::ORIGIN], true));
        // Moved, the bottom track would cross the +3V3 one.
        assert_eq!(via_on_r1(true, back), (vec![Pt::new(0.0, 1.3)], true));
    }
}
