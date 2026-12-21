//! Routes following a move, on a board the router laid: which are laid
//! again, and which are left and why.

mod common;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use common::{board_mut, board_of};
use ecad_core::connections::Connections;
use ecad_core::footprint::Footprint;
use ecad_core::laid::{reflow_routes, settle, LeftWhy};
use ecad_core::model::Drawing;
use ecad_core::{kicad, suggest, BoardCopper, Pt};
use uuid::Uuid;

/// Two parts whose two crossing connections are both laid.
fn routed() -> (Drawing, HashMap<String, Footprint>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kicad/crossed.kicad_pcb");
    let imported = kicad::import_board_file(&path).unwrap();
    let mut drawing = imported.drawing;
    let footprints: HashMap<String, Footprint> = imported.footprints.into_iter().collect();
    let open = Connections::new(&BoardCopper::new(&drawing, &footprints));
    let ends = open.list.iter().map(|c| (c.from.clone(), c.to.clone()));
    let wanted: Vec<_> = ends.collect();
    let found = suggest::suggest(&drawing, &footprints, &wanted);
    assert_eq!(suggest::lay(&mut drawing, &found), 2);
    (drawing, footprints)
}

/// The second placement, as a move's set.
fn second(drawing: &Drawing) -> HashSet<Uuid> {
    HashSet::from([board_of(drawing).placements[1].id])
}

#[test]
fn both_routes_follow_a_move_and_stay_joined() {
    let (mut drawing, footprints) = routed();
    let ids = second(&drawing);
    assert!(board_mut(&mut drawing).move_items(&ids, Pt::new(1.0, 1.0)));
    let reflow = settle(&mut drawing, &footprints, &ids);
    assert_eq!((reflow.laid.len(), reflow.left.len()), (2, 0));
    let copper = BoardCopper::new(&drawing, &footprints);
    assert!(Connections::new(&copper).list.is_empty());
}

#[test]
fn a_route_changed_by_hand_is_left_until_its_copper_goes() {
    let (mut drawing, footprints) = routed();
    let ids = second(&drawing);
    let board = board_mut(&mut drawing);
    let route = board.routes[0].clone();
    let track = board.tracks.iter_mut().find(|t| t.id == route.tracks[0]);
    track.unwrap().width += 0.1;
    let pinned = board.tracks.clone();
    board.move_items(&ids, Pt::new(1.0, 1.0));
    let reflow = settle(&mut drawing, &footprints, &ids);
    assert_eq!(reflow.laid.len(), 1);
    assert_eq!(reflow.left, vec![(route.clone(), LeftWhy::ChangedByHand)]);
    let board = board_mut(&mut drawing);
    let kept = board.tracks.iter().find(|t| t.id == route.tracks[0]);
    assert_eq!(kept, pinned.iter().find(|t| t.id == route.tracks[0]));
    // Its copper deleted, there's nothing left behind to tell of.
    board.delete_items(&route.tracks.iter().copied().collect());
    let reflow = settle(&mut drawing, &footprints, &ids);
    assert!(reflow.left.is_empty());
}

#[test]
fn a_flipped_parts_routes_have_no_way_on_their_layer() {
    let (mut drawing, footprints) = routed();
    let ids = second(&drawing);
    board_mut(&mut drawing).flip_items(&ids);
    let before = drawing.clone();
    let reflow = settle(&mut drawing, &footprints, &ids);
    assert!(reflow.laid.is_empty());
    let why: Vec<LeftWhy> = reflow.left.iter().map(|(_, why)| *why).collect();
    assert_eq!(why, [LeftWhy::NoWay, LeftWhy::NoWay]);
    assert_eq!(drawing, before);
    assert!(reflow_routes(&drawing, &footprints, &ids).is_empty());
}
