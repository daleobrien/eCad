//! Doubled vias: two vias of one net on top of each other in a pad. A
//! reversible part (one footprint on each face, their pads overlapping)
//! has a via joining its two faces; a route to the top pad from the bottom
//! must reuse that via, not add a second beside it, however often it's
//! laid again. Design Check flags two vias of one net too close.

mod common;

use std::collections::HashMap;

use common::{board_of, errors, part, placement, pour_board, pour_footprints, SMD};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Size};
use ecad_core::suggest::{plan_route, put, reroute, Request, Reroute};
use ecad_core::{BoardCopper, CopperLayer, Netlist, Pt, Via};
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
    }
}

/// A two-layer board: the top pad, the bottom pad under it and the
/// switch's bottom pad, all on one net, with a via in the bottom pad's
/// middle (over the top pad's middle too) joining the part's two faces.
/// With `ringed`, a ring of top pads on no net closes the top pad in on
/// the top, so a way from the switch comes up to it by a via inside the
/// ring: in the pad.
fn reversible(ringed: bool) -> (Drawing, HashMap<String, Footprint>) {
    let mut drawing = pour_board(
        &[(SMD, TOP), (SMD, UNDER), (SMD, SWITCH)],
        false,
        Vec::new(),
    );
    let mut footprints = pour_footprints();
    let ring = ringed.then(|| {
        let wall = part("W", 9, RING, Pt::new(0.0, 100.0));
        let at = placement(&wall, RING, TOP);
        drawing.pages[0].parts.push(wall);
        let pads = (0..12)
            .map(|i| {
                let angle = i as f64 * std::f64::consts::TAU / 12.0;
                Pad {
                    number: 100 + i,
                    center: Pt::new(angle.cos(), angle.sin()) * 2.6,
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
    board.placements[1].side = Some(CopperLayer::Bottom);
    board.placements[2].side = Some(CopperLayer::Bottom);
    board.placements.extend(ring);
    board.vias.push(via(UNDER));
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
        drawing = reroute(&drawing, &footprints, &[again], &mut || true).expect("laid again");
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
