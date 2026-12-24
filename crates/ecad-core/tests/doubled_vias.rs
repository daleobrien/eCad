//! Doubled vias: two vias of one net on top of each other in a pad. A
//! reversible part (one footprint on each face, their pads overlapping)
//! has a via joining its two faces; a route to the top pad from the bottom
//! must reuse that via, not add a second beside it, however often it's
//! laid again. Design Check flags two vias of one net too close. A route
//! that changes layer into a pad uses a via of its net already in the pad,
//! wherever in it; and Trim Dead Copper merges two vias of one net in one
//! pad into one in the pad's middle, their stubs gone. Two routes to one
//! pad share a via outside it too, and neither, laid again, leaves the
//! other loose.

mod common;

use std::collections::HashMap;

use common::{board_of, errors, part, placement, pour_board, pour_footprints, SMD};
use ecad_core::engine::{RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Size};
use ecad_core::suggest::{
    plan_route, plan_route_with, put, reroute, reroute_each, Request, Reroute,
};
use ecad_core::topo::Steer;
use ecad_core::trim::trim_dead_copper;
use ecad_core::{BoardCopper, CopperLayer, Netlist, Pt, Track, Via};
use uuid::Uuid;

/// The top pad of the reversible part.
const TOP: Pt = Pt { x: 20.0, y: 20.0 };
/// Its bottom pad, a hair off the top one (as a reversible footprint's
/// mirrored pads sit).
const UNDER: Pt = Pt { x: 20.0, y: 20.16 };
/// A switch's pad, on the bottom.
const SWITCH: Pt = Pt { x: 40.0, y: 20.0 };
/// The footprint of a ring of top pads on no net round the top pad.
const RING: &str = "RING";

fn via(at: Pt) -> Via {
    Via {
        id: Uuid::new_v4(),
        at,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    }
}

/// A two-layer board: the top pad, the bottom pad under it and the
/// switch's bottom pad, all on one net, with a via in the bottom pad's
/// middle (over the top pad's middle too) joining the part's two faces.
/// With `ringed`, a ring of top pads on no net closes the top pad in on
/// the top, so a way from the switch comes up to it by a via inside the
/// ring: in the pad.
fn reversible(ringed: bool) -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = pads_by(true, ringed.then_some(2.6));
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page]
        .board
        .as_mut()
        .unwrap()
        .vias
        .push(via(UNDER));
    (drawing, footprints)
}

/// The top pad and the switch's bottom pad on one net, with the bottom
/// pad under the top one (`under`) or not, ringed (as [`reversible`], the
/// ring's pads `ring` from the top pad's middle) or not. No tracks or vias.
fn pads_by(under: bool, ring: Option<f64>) -> (Drawing, HashMap<String, Footprint>) {
    let pads: &[(&str, Pt)] = if under {
        &[(SMD, TOP), (SMD, UNDER), (SMD, SWITCH)]
    } else {
        &[(SMD, TOP), (SMD, SWITCH)]
    };
    let mut drawing = pour_board(pads, false, Vec::new());
    let mut footprints = pour_footprints();
    let ring = ring.map(|radius| {
        let wall = part("W", 9, RING, Pt::new(0.0, 100.0));
        let at = placement(&wall, RING, TOP);
        drawing.pages[0].parts.push(wall);
        let pads = (0..12)
            .map(|i| {
                let angle = i as f64 * std::f64::consts::TAU / 12.0;
                Pad {
                    number: 100 + i,
                    center: Pt::new(angle.cos(), angle.sin()) * radius,
                    size: Size::new(1.4, 1.4),
                    ..Pad::default()
                }
            })
            .collect();
        footprints.insert(
            RING.to_string(),
            Footprint {
                name: RING.into(),
                pads,
                ..Footprint::default()
            },
        );
        at
    });
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    for placement in &mut board.placements[1..pads.len()] {
        placement.side = Some(CopperLayer::Bottom);
    }
    board.placements.extend(ring);
    (drawing, footprints)
}

/// The switch's pad to the top pad.
fn request() -> Request {
    Request {
        from: SWITCH,
        from_layers: None,
        to: TOP,
        to_layers: None,
        width: None,
    }
}

/// The vias whose centres are within 1 mm of the top pad's.
fn vias_in_the_pad(drawing: &Drawing) -> usize {
    board_of(drawing)
        .vias
        .iter()
        .filter(|v| v.at.distance(TOP) < 1.0)
        .count()
}

/// Whether the top pad and the switch's pad are joined.
fn joined(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> bool {
    let copper = BoardCopper::new(drawing, footprints);
    let group = |at: Pt| {
        copper
            .pads
            .iter()
            .position(|p| p.center.distance(at) < 1e-6)
            .map(|i| copper.group[i])
    };
    group(TOP).is_some() && group(TOP) == group(SWITCH)
}

#[test]
fn a_route_to_a_pad_with_a_via_of_its_net_reuses_it() {
    let (mut drawing, footprints) = reversible(false);
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request()).expect("routed");
    // The bottom pad's via already reaches the top pad: no second via.
    assert!(laying.vias.is_empty(), "added vias: {:?}", laying.vias);
    assert!(laying.tracks.iter().all(|t| t.layer == CopperLayer::Bottom));
    put(&mut drawing, &laying);
    assert_eq!(vias_in_the_pad(&drawing), 1);
    assert!(joined(&drawing, &footprints));
    assert!(errors(&drawing, &footprints).is_empty());
}

#[test]
fn routing_again_twice_adds_no_second_via_in_the_pad() {
    let (mut drawing, footprints) = reversible(true);
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request()).expect("routed");
    put(&mut drawing, &laying);
    assert_eq!(vias_in_the_pad(&drawing), 1);
    for _ in 0..2 {
        let board = board_of(&drawing);
        let copper = BoardCopper::new(&drawing, &footprints);
        let track = board.routes[0].tracks[0];
        let again = Reroute::of(board, &copper, track).expect("a route to lay again");
        // Laid whatever it costs, where Re-route would keep it.
        let (after, kept) =
            reroute_each(&drawing, &footprints, &[again], None, &mut || true).expect("laid again");
        assert!(kept.is_empty(), "{kept:?}");
        drawing = after;
        assert_eq!(
            vias_in_the_pad(&drawing),
            1,
            "{:?}",
            board_of(&drawing).vias
        );
        assert!(joined(&drawing, &footprints));
        assert!(errors(&drawing, &footprints).is_empty());
    }
}

#[test]
fn design_check_flags_two_vias_of_one_net_too_close() {
    let (mut drawing, footprints) = reversible(false);
    assert!(errors(&drawing, &footprints).is_empty());
    // A second via over the top pad's middle, 0.16 mm from the first.
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.vias.push(via(TOP));
    let found = errors(&drawing, &footprints);
    assert!(
        found.iter().any(|e| e.contains("two vias of one net")),
        "{found:?}"
    );
}

/// Where in the top pad (1.5 mm square) an off-centre via sits: too near
/// its middle for a second via there.
const OFF: Pt = Pt { x: 20.45, y: 20.45 };

#[test]
fn a_route_into_a_pad_uses_a_via_of_its_net_off_the_pad_middle() {
    // The top pad alone, ringed on the top, with a via of its net in it
    // off its middle: the route up from the bottom switch ends at that via
    // rather than adding a second via beside it with a stub to the middle.
    let (mut drawing, footprints) = pads_by(false, None);
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page]
        .board
        .as_mut()
        .unwrap()
        .vias
        .push(via(OFF));
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request()).expect("routed");
    assert!(laying.vias.is_empty(), "added vias: {:?}", laying.vias);
    assert!(
        laying.tracks.iter().all(|t| t.layer == CopperLayer::Bottom),
        "{:?}",
        laying.tracks
    );
    let ends: Vec<Pt> = laying
        .tracks
        .iter()
        .filter_map(|t| t.points.last().copied())
        .collect();
    assert!(ends.iter().any(|p| p.distance(OFF) < 1e-6), "{ends:?}");
    put(&mut drawing, &laying);
    assert_eq!(vias_in_the_pad(&drawing), 1);
    assert!(joined(&drawing, &footprints));
    assert!(errors(&drawing, &footprints).is_empty());
}

#[test]
fn trimming_merges_two_vias_in_a_pad_into_one_in_its_middle() {
    // As a route and an older via left it: via A in the top pad with a
    // stub to its middle; via B in it too, the bottom track from the
    // switch ending on it, with a stub of its own to the middle.
    let (mut drawing, footprints) = pads_by(false, None);
    let a = Pt::new(19.55, 20.45);
    let b = Pt::new(20.45, 19.55);
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.vias.extend([via(a), via(b)]);
    board.tracks.extend([
        Track::new(CopperLayer::Top, 0.25, vec![a, Pt::new(19.55, 20.1), TOP]),
        Track::new(CopperLayer::Top, 0.25, vec![b, Pt::new(20.1, 19.55), TOP]),
        Track::new(
            CopperLayer::Bottom,
            0.25,
            vec![SWITCH, Pt::new(21.0, 19.55), b],
        ),
    ]);
    assert!(joined(&drawing, &footprints));
    let unrouted = BoardCopper::new(&drawing, &footprints).unrouted().len();

    let trimmed = trim_dead_copper(&mut drawing, &footprints);
    assert_eq!(trimmed.vias_merged, 1, "{trimmed:?}");
    assert_eq!(trimmed.vias_centred, 1, "{trimmed:?}");
    let board = board_of(&drawing);
    let vias: Vec<Pt> = board.vias.iter().map(|v| v.at).collect();
    assert_eq!(vias.len(), 1, "{vias:?}");
    assert!(vias[0].distance(TOP) < 1e-6, "{vias:?}");
    // The stubs went; the bottom track now ends at the middle.
    assert_eq!(board.tracks.len(), 1, "{:?}", board.tracks);
    let track = &board.tracks[0];
    assert_eq!(track.layer, CopperLayer::Bottom);
    assert!(track.points.last().unwrap().distance(TOP) < 1e-6);
    assert!(joined(&drawing, &footprints));
    assert_eq!(
        BoardCopper::new(&drawing, &footprints).unrouted().len(),
        unrouted
    );
    assert!(errors(&drawing, &footprints).is_empty());
}

/// A board with a bottom pad on each side of the top pad, all on one net,
/// far enough apart that a track can't reach the top pad without a via, and
/// vias kept out of pads.
fn three_pads() -> (Drawing, HashMap<String, Footprint>) {
    let pads = [(SMD, TOP), (SMD, SWITCH), (SMD, Pt { x: 40.0, y: 32.0 })];
    let mut drawing = pour_board(&pads, false, Vec::new());
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.vias_in_pads = false;
    for placement in &mut board.placements[1..] {
        placement.side = Some(CopperLayer::Bottom);
    }
    (drawing, pour_footprints())
}

/// How many connections the board has still to route.
fn open(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> usize {
    BoardCopper::new(drawing, footprints).unrouted().len()
}

/// The three pads joined, each to the top one, by `engine`.
fn both_to_the_top(engine: &'static dyn RouteEngine) -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = three_pads();
    let netlist = Netlist::new(&drawing);
    let steer = Steer::default().with_engine(Some(engine));
    for from in [SWITCH, Pt::new(40.0, 32.0)] {
        // From the top pad and to it, so both ends are tried.
        let request = if from == SWITCH {
            Request { from, ..request() }
        } else {
            Request {
                from: TOP,
                to: from,
                ..request()
            }
        };
        let laying =
            plan_route_with(&drawing, &footprints, &netlist, request, steer).expect("routed");
        put(&mut drawing, &laying);
    }
    (drawing, footprints)
}

#[test]
fn two_routes_to_one_pad_share_a_via_outside_it() {
    for engine in [&TOPOLOGICAL as &dyn RouteEngine, &MAZE] {
        let (drawing, footprints) = both_to_the_top(engine);
        let vias = &board_of(&drawing).vias;
        assert_eq!(vias.len(), 1, "{}: {vias:?}", engine.name());
        assert_eq!(open(&drawing, &footprints), 0);
        assert!(errors(&drawing, &footprints).is_empty());
    }
}

#[test]
fn laying_a_route_again_never_leaves_one_at_its_via_loose() {
    let (drawing, footprints) = both_to_the_top(&TOPOLOGICAL);
    let board = board_of(&drawing);
    let copper = BoardCopper::new(&drawing, &footprints);
    assert_eq!(board.routes.len(), 2);
    for route in &board.routes {
        let again = Reroute::of(board, &copper, route.tracks[0]).expect("a route");
        let list = std::slice::from_ref(&again);
        let (after, _) =
            reroute_each(&drawing, &footprints, list, None, &mut || true).expect("laid again");
        assert_eq!(open(&after, &footprints), 0);
        assert!(errors(&after, &footprints).is_empty());
        let after = reroute(&drawing, &footprints, list, &mut || true).expect("laid again");
        assert_eq!(open(&after, &footprints), 0);
        assert_eq!(board_of(&after).vias.len(), 1);
    }
}

#[test]
fn a_shared_via_joins_the_right_one_of_two_stacked_pads() {
    // A pad on each face at one spot, and the switch's on the bottom: the
    // switch is routed to the top one, by a via; then the bottom one is
    // joined to that via, not the top one to it again.
    for engine in [&TOPOLOGICAL as &dyn RouteEngine, &MAZE] {
        let mut drawing = pour_board(&[(SMD, TOP), (SMD, SWITCH), (SMD, TOP)], false, Vec::new());
        let footprints = pour_footprints();
        let page = drawing.board_page_index().unwrap();
        let board = drawing.pages[page].board.as_mut().unwrap();
        board.vias_in_pads = false;
        for placement in &mut board.placements[1..] {
            placement.side = Some(CopperLayer::Bottom);
        }
        let mut laid = drawing.clone();
        laid.pages[page].board.as_mut().unwrap().placements.pop();
        let steer = Steer::default().with_engine(Some(engine));
        let netlist = Netlist::new(&drawing);
        let first =
            plan_route_with(&laid, &footprints, &netlist, request(), steer).expect("routed");
        put(&mut drawing, &first);
        assert_eq!(board_of(&drawing).vias.len(), 1);
        if open(&drawing, &footprints) == 0 {
            // The way to the via ran over the bottom pad.
            continue;
        }
        let stacked = Request {
            from: TOP,
            ..request()
        };
        let second =
            plan_route_with(&drawing, &footprints, &netlist, stacked, steer).expect("routed");
        put(&mut drawing, &second);
        assert_eq!(open(&drawing, &footprints), 0, "{}", engine.name());
        // Maze's first via is midway along, farther than a via is worth.
        let vias = if engine.id() == "maze" { 2 } else { 1 };
        assert_eq!(board_of(&drawing).vias.len(), vias, "{}", engine.name());
        assert!(errors(&drawing, &footprints).is_empty());
    }
}
