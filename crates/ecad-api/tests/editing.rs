//! The edits of the board, on real boards: each against core's own call,
//! one undo step that undo takes back exactly; what changes nothing; and
//! what's refused, leaving the session as it was.

mod common;

use std::collections::HashSet;

use common::{copper, Board};
use ecad_api::command::Command;
use ecad_api::edit_args::{AddTrackArgs, MovePartArgs, PartMove, RotatePartArgs};
use ecad_api::reply::*;
use ecad_api::ErrorCode;
use ecad_core::connections::Connections;
use ecad_core::draft::{BoardDraft, DraftItem, PadKind};
use ecad_core::geometry::Pt;
use ecad_core::laid::settle;
use ecad_core::{footprints, swaps, BoardCopper, BoardPlacement, CopperLayer, Drawing, Track};
use serde_json::json;
use uuid::Uuid;

/// Two parts, R1 and R2, whose connections GND and /A cross; none laid.
fn crossed(name: &str) -> Board {
    Board::new(name, "crossed.kicad_pcb")
}

/// [`crossed`] with both connections laid, and saved so.
fn routed(name: &str) -> Board {
    let mut board = crossed(name);
    let job = board.routed(json!({}));
    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert_eq!(laid.missed, 0);
    let _: SessionInfo = board.on("save_as", json!({"path": "board.ecad"}));
    board
}

fn board_of(drawing: &Drawing) -> &ecad_core::Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_ref().unwrap()
}

fn board_mut(drawing: &mut Drawing) -> &mut ecad_core::Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// The placement of the part called `reference`.
fn placed<'a>(drawing: &'a Drawing, reference: &str) -> &'a BoardPlacement {
    let named = |p: &&BoardPlacement| {
        let part = drawing.placement_part(p);
        part.is_some_and(|part| part.reference_text() == reference)
    };
    board_of(drawing).placements.iter().find(named).unwrap()
}

/// Change `drawing` as an edit of placements `ids` should: `edit`, then the
/// routes they carry.
fn settled(drawing: &mut Drawing, ids: &HashSet<Uuid>, edit: impl FnOnce(&mut ecad_core::Board)) {
    let found = footprints::for_board(drawing, None);
    edit(board_mut(drawing));
    settle(drawing, &found, ids);
}

/// `got` has the copper and the placements `wanted` has.
fn assert_same_board(got: &Drawing, wanted: &Drawing) {
    assert_eq!(copper(got), copper(wanted));
    assert_eq!(board_of(got).placements, board_of(wanted).placements);
}

fn rows(board: &mut Board) -> CopperList {
    board.on("copper", json!({}))
}

#[test]
fn a_part_moved_carries_its_routes_as_core_would() {
    let mut board = routed("move");
    let mut wanted = board.saved();
    let placement = placed(&wanted, "R2");
    let (ids, at) = (HashSet::from([placement.id]), placement.offset);
    settled(&mut wanted, &ids, |b| {
        b.move_items(&ids, Pt::new(1.0, 1.0));
    });

    let edited: Edited = board.edit(
        "move_part",
        json!({"parts": [{"part": "R2", "by": [1.0, 1.0]}]}),
    );
    let effect = edited.board.unwrap();
    assert_eq!((effect.relaid.len(), effect.left.len()), (2, 0));
    assert_eq!((effect.unrouted_before, effect.unrouted), (0, 0));
    assert!(effect.opened.is_empty() && edited.notes.is_empty());
    let nets: HashSet<_> = effect
        .relaid
        .iter()
        .map(|r| r.net.clone().unwrap())
        .collect();
    assert_eq!(nets.len(), 2);
    // The new tracks are there to be found by the ids given.
    let list = rows(&mut board);
    for relaid in &effect.relaid {
        for id in &relaid.tracks {
            let track = list.tracks.iter().find(|t| t.id == *id).unwrap();
            assert_eq!(
                (&track.net, &track.route),
                (&relaid.net, &Some(relaid.route.clone()))
            );
        }
    }
    assert_same_board(&board.drawing("moved.ecad"), &wanted);

    // To a place, by the part's id, seen from the revision it left.
    let parts: PartList = board.on("parts", json!({}));
    let r2 = parts.parts.iter().find(|p| p.reference == "R2").unwrap();
    let revision = board.history().session.revision;
    let to = json!([{"part": r2.id, "to": [at.x, at.y]}]);
    let _: Edited = board.edit("move_part", json!({"parts": to, "base_revision": revision}));
    assert_eq!(placed(&board.drawing("back.ecad"), "R2").offset, at);
}

#[test]
fn several_parts_move_in_one_step_and_one_off_the_board_is_noted() {
    let mut board = crossed("several");
    let edited: Edited = board.edit(
        "move_part",
        json!({"parts": [
            {"part": "R1", "by": [0.5, 0.0]},
            {"part": "R2", "to": [-30.0, 5.0]},
        ]}),
    );
    assert_eq!(edited.notes, ["R2 is off the board"]);
    assert_eq!(edited.board.unwrap().unrouted, 2);
    let drawing = board.drawing("moved.ecad");
    assert_eq!(placed(&drawing, "R1").offset, Pt::new(5.5, 5.0));
    assert_eq!(placed(&drawing, "R2").offset, Pt::new(-30.0, 5.0));
}

#[test]
fn parts_turn_by_an_angle_or_to_one() {
    let mut board = routed("turn");
    let mut wanted = board.saved();
    let ids = HashSet::from([placed(&wanted, "R2").id]);
    settled(&mut wanted, &ids, |b| {
        b.turn_items(&ids, 45f64.to_radians());
    });
    let edited: Edited = board.edit("rotate_part", json!({"parts": ["R2"], "degrees": 45}));
    let effect = edited.board.unwrap();
    assert_eq!(effect.relaid.len() + effect.left.len(), 2);
    assert_same_board(&board.drawing("turned.ecad"), &wanted);

    let rotation = |board: &mut Board| {
        let parts: PartList = board.on("parts", json!({}));
        let part = parts.parts.into_iter().find(|p| p.reference == "R2");
        part.unwrap().placement.unwrap().rotation
    };
    // It stood at 90 degrees.
    assert!((rotation(&mut board) - 135.0).abs() < 1e-9);
    let _: Edited = board.edit("rotate_part", json!({"parts": ["R2"]}));
    assert!((rotation(&mut board) - 225.0).abs() < 1e-9);
    let _: Edited = board.edit("rotate_part", json!({"parts": ["R2"], "to_degrees": -90}));
    assert!((rotation(&mut board) - 270.0).abs() < 1e-9);
    board.no_op("rotate_part", json!({"parts": ["R2"], "to_degrees": 270}));
}

#[test]
fn a_flipped_parts_routes_are_left_and_told_of() {
    let mut board = routed("flip");
    let mut wanted = board.saved();
    let ids = HashSet::from([placed(&wanted, "R2").id]);
    settled(&mut wanted, &ids, |b| {
        b.flip_items(&ids);
    });
    let edited: Edited = board.edit("flip_part", json!({"parts": ["R2"]}));
    let effect = edited.board.unwrap();
    assert_eq!(effect.left.len(), 2);
    assert!(effect.left.iter().all(|r| r.reason == LeftReason::NoWay));
    assert_eq!((effect.unrouted_before, effect.unrouted), (0, 2));
    assert_eq!(effect.opened, ["/A", "GND"]);
    assert_same_board(&board.drawing("flipped.ecad"), &wanted);

    board.no_op("flip_part", json!({"parts": ["R2"], "side": "bottom"}));
    // One of the two is there already: the other moves.
    let _: Edited = board.edit(
        "flip_part",
        json!({"parts": ["R1", "R2"], "side": "bottom"}),
    );
    let drawing = board.drawing("both.ecad");
    assert!(board_of(&drawing).placements.iter().all(|p| p.is_bottom()));
}

#[test]
fn a_route_changed_by_hand_stays_and_is_told_of() {
    let mut drawing = routed("pinned-from").saved();
    let track = board_of(&drawing).routes[0].tracks[0];
    let tracks = &mut board_mut(&mut drawing).tracks;
    tracks.iter_mut().find(|t| t.id == track).unwrap().width += 0.05;
    let mut board = Board::of("pinned", &drawing);
    let edited: Edited = board.edit(
        "move_part",
        json!({"parts": [{"part": "R2", "by": [1.0, 1.0]}]}),
    );
    let effect = edited.board.unwrap();
    assert_eq!((effect.relaid.len(), effect.left.len()), (1, 1));
    assert_eq!(effect.left[0].reason, LeftReason::ChangedByHand);
    assert_eq!(effect.opened, [effect.left[0].net.clone().unwrap()]);
    let list = rows(&mut board);
    assert!(list.tracks.iter().any(|t| t.id == track.to_string()));
}

#[test]
fn copper_is_listed_by_net_and_deleted_by_id() {
    let mut board = routed("delete");
    let all = rows(&mut board);
    let saved = board.saved();
    assert_eq!(all.tracks.len(), board_of(&saved).tracks.len());
    assert_eq!(all.vias.len(), board_of(&saved).vias.len());
    assert!(all
        .tracks
        .iter()
        .all(|t| t.net.is_some() && t.route.is_some()));
    let ground: CopperList = board.on("copper", json!({"nets": ["GND"]}));
    assert!(!ground.tracks.is_empty() && ground.tracks.len() < all.tracks.len());
    assert!(ground
        .tracks
        .iter()
        .all(|t| t.net.as_deref() == Some("GND")));
    let by_path: CopperList = board.ok("copper", json!({"path": "board.ecad"}));
    assert_eq!(by_path.tracks, all.tracks);
    let nope = board.with_session(json!({"nets": ["nope"]}));
    assert_eq!(board.refused("copper", nope), ErrorCode::NotFound);

    let ids: Vec<&String> = ground.tracks.iter().map(|t| &t.id).collect();
    let deleted: DeletedItems = board.edit("delete", json!({"ids": ids}));
    assert_eq!(
        (deleted.tracks, deleted.vias, deleted.drafts),
        (ids.len(), 0, 0)
    );
    let effect = deleted.edit.board.unwrap();
    assert_eq!((effect.unrouted_before, effect.unrouted), (0, 1));
    assert_eq!(effect.opened, ["GND"]);
    let left: CopperList = board.on("copper", json!({"nets": ["GND"]}));
    assert!(left.tracks.is_empty());

    // Gone, not an id, a part's, none; and one bad one stops them all.
    let gone = json!({"ids": [ids[0]]});
    board.no_edit("delete", gone, ErrorCode::NotFound);
    board.no_edit("delete", json!({"ids": ["x"]}), ErrorCode::BadArgument);
    board.no_edit("delete", json!({"ids": []}), ErrorCode::BadArgument);
    let part = placed(&saved, "R1").id;
    let other = &rows(&mut board).tracks[0].id;
    let mixed = json!({"ids": [other, part]});
    board.no_edit("delete", mixed, ErrorCode::BadArgument);
}

#[test]
fn a_draft_is_listed_with_its_number_and_deleted() {
    let mut drawing = crossed("draft-from").saved();
    let pad = PadKind::Smd.pad(Pt::new(10.0, 2.0), 3);
    let draft = BoardDraft {
        id: Uuid::new_v4(),
        item: DraftItem::Pad(pad),
    };
    let id = draft.id.to_string();
    board_mut(&mut drawing).drafts.push(draft);
    let mut board = Board::of("draft", &drawing);
    let list = rows(&mut board);
    let [row] = list.drafts.as_slice() else {
        panic!("{:?}", list.drafts);
    };
    assert_eq!((&row.id, row.number), (&id, Some(3)));
    let [left, bottom, right, top] = row.bounds;
    assert!(left < 10.0 && 10.0 < right && bottom < 2.0 && 2.0 < top);
    // Only on no net, so not among a net's copper.
    let ground: CopperList = board.on("copper", json!({"nets": ["GND"]}));
    assert!(ground.drafts.is_empty());
    let deleted: DeletedItems = board.edit("delete", json!({"ids": [id]}));
    assert_eq!((deleted.tracks, deleted.vias, deleted.drafts), (0, 0, 1));
}

#[test]
fn text_on_the_board_is_listed_and_deleted() {
    let mut drawing = crossed("text-from").saved();
    let text = ecad_core::board_text::BoardText::new("eCad", Pt::new(10.0, 2.0));
    board_mut(&mut drawing).texts.push(text);
    let mut board = Board::of("text", &drawing);
    let list = rows(&mut board);
    assert_eq!(list.texts.len(), 1);
    assert_eq!(list.texts[0].text, "eCad");
    let deleted: DeletedItems = board.edit("delete", json!({"ids": [list.texts[0].id]}));
    assert_eq!((deleted.drafts, deleted.texts), (0, 1));
}

#[test]
fn a_nets_copper_is_removed_and_the_board_trimmed_only_when_asked() {
    let mut board = routed("remove");
    // A stub on /A that joins nothing.
    let stub: AddedTrack = board.edit(
        "add_track",
        json!({"layer": "bottom", "points": [[2.0, 9.0], [4.0, 9.0]]}),
    );
    assert_eq!(stub.net, None);
    let removed: RemovedCopper = board.edit("remove_copper", json!({"nets": ["GND"]}));
    assert!(removed.tracks > 0 && removed.trimmed.is_none());
    assert_eq!(removed.edit.board.unwrap().opened, ["GND"]);
    let left = rows(&mut board);
    assert!(left.tracks.iter().all(|t| t.net.as_deref() != Some("GND")));
    assert!(left.tracks.iter().any(|t| t.id == stub.track));
    board.no_op("remove_copper", json!({"nets": ["GND"]}));

    let trimmed: RemovedCopper = board.edit("remove_copper", json!({"trim": true}));
    assert_eq!((trimmed.tracks, trimmed.vias), (0, 0));
    assert!(trimmed.trimmed.unwrap().contains("1 dead track"));
    let left = rows(&mut board);
    assert!(left.tracks.iter().all(|t| t.id != stub.track));
    board.no_op("remove_copper", json!({"trim": true}));

    board.no_edit("remove_copper", json!({}), ErrorCode::BadArgument);
    board.no_edit("remove_copper", json!({"nets": ["x"]}), ErrorCode::NotFound);
}

#[test]
fn several_nets_copper_goes_at_once_as_core_removes_it() {
    let mut board = Board::new("ladder", "ladder.kicad_pcb");
    let nets: NetList = board.on("nets", json!({}));
    let job = board.routed(json!({"engines": ["maze"], "nets": [nets.nets[0].name, nets.nets[1].name, nets.nets[2].name]}));
    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert!(laid.laid > 0);
    let names: Vec<String> = nets.nets.iter().take(2).map(|n| n.name.clone()).collect();
    let mut wanted = board.drawing("board.ecad");
    let found = footprints::for_board(&wanted, None);
    let before = BoardCopper::new(&wanted, &found);
    let gone = ecad_core::trim::remove_net_copper(&mut wanted, &before, &HashSet::from([0, 1]));
    let removed: RemovedCopper = board.edit("remove_copper", json!({"nets": names}));
    assert_eq!((removed.tracks, removed.vias), gone);
    assert!(gone.0 > 0);
    assert_same_board(&board.drawing("removed.ecad"), &wanted);
}

#[test]
fn a_track_is_drawn_on_its_net_exactly_where_told() {
    let mut board = crossed("track");
    // From R1's /A pad round to R2's, over the top of the board.
    let points = json!([
        [5.0, 4.2],
        [5.0, 1.0],
        [18.0, 1.0],
        [18.0, 5.8],
        [15.0, 5.8]
    ]);
    let args = json!({"layer": "top", "points": points});
    let added: AddedTrack = board.edit("add_track", args);
    assert_eq!(added.net.as_deref(), Some("/A"));
    let effect = added.edit.board.unwrap();
    assert_eq!((effect.unrouted_before, effect.unrouted), (2, 1));
    let list = rows(&mut board);
    let row = list.tracks.iter().find(|t| t.id == added.track).unwrap();
    assert_eq!(
        (row.net.as_deref(), row.layer.as_str()),
        (Some("/A"), "top")
    );
    assert_eq!((json!(row.points), row.width), (points, added.width));

    let line = |points| json!({"layer": "top", "points": points});
    let mut refused = |args, code| board.no_edit("add_track", args, code);
    let bad = ErrorCode::BadArgument;
    // Another net's copper in the way, off the board, too short, too thin.
    refused(line(json!([[5.0, 5.8], [5.0, 0.5]])), bad);
    refused(line(json!([[2.0, 9.0], [2.0, 40.0]])), bad);
    refused(line(json!([[2.0, 9.0], [2.0, 9.0]])), bad);
    refused(line(json!([])), bad);
    let mut thin = line(json!([[2.0, 9.0], [4.0, 9.0]]));
    thin["width"] = json!(0.001);
    refused(thin.clone(), bad);
    thin["width"] = json!(-1.0);
    refused(thin, bad);
    // Layers the board hasn't, and there never are.
    let on = |layer| json!({"layer": layer, "points": [[2.0, 9.0], [4.0, 9.0]]});
    refused(on("inner1"), bad);
    refused(on("sideways"), bad);
}

#[test]
fn a_suggested_swap_is_made_once() {
    let mut board = crossed("swap");
    let saved = board.saved();
    let found = footprints::for_board(&saved, None);
    let ours = swaps::suggest(&saved, &BoardCopper::new(&saved, &found));
    let list: SwapList = board.on("swaps", json!({}));
    let keys: Vec<String> = ours.iter().map(|s| s.key()).collect();
    assert!(!keys.is_empty());
    assert_eq!(
        list.swaps.iter().map(|s| s.key.clone()).collect::<Vec<_>>(),
        keys
    );
    let row = &list.swaps[0];
    assert!(row.after.crossings < row.before.crossings);
    let by_path: SwapList = board.ok("swaps", json!({"path": "board.ecad"}));
    assert_eq!(by_path.swaps[0].key, row.key);

    let mut wanted = saved;
    assert!(swaps::take(&mut wanted, &ours[0]));
    let made: SwapMade = board.edit("swap_pins", json!({"key": row.key}));
    assert_eq!(made.text, row.text);
    let drawing = board.drawing("swapped.ecad");
    assert_eq!(drawing.swapped, wanted.swapped);
    let crossings = |drawing: &Drawing| {
        let copper = BoardCopper::new(drawing, &found);
        Connections::new(&copper).routability().crossings
    };
    assert_eq!(crossings(&drawing), row.after.crossings);
    // Again can't undo it.
    let again = json!({"key": row.key});
    board.no_edit("swap_pins", again, ErrorCode::Conflict);
    board.no_edit("swap_pins", json!({"key": "R1"}), ErrorCode::BadArgument);
}

/// R1 and R2 turned so their pads are the corners of a box, joined up its
/// sides: with R1's ends swapped they'd be joined along its shorter top and
/// bottom, which a wall down the middle stops.
#[test]
fn a_swap_that_leaves_the_board_worse_isnt_listed() {
    let mut drawing = crossed("box-from").saved();
    for footprint in drawing.footprints.values_mut() {
        for (pad, x) in footprint.pads.iter_mut().zip([-4.0, 4.0]) {
            pad.center = Pt::new(x, 0.0);
        }
    }
    let turn = 3.2_f64.atan2(2.4);
    for (reference, angle) in [("R1", turn), ("R2", std::f64::consts::PI - turn)] {
        let id = placed(&drawing, reference).id;
        let placements = &mut board_mut(&mut drawing).placements;
        let placement = placements.iter_mut().find(|p| p.id == id).unwrap();
        placement.offset = Pt::new(10.0, 5.0);
        placement.rotation = angle;
    }
    let mut board = Board::of("box", &drawing);
    let job = board.routed(json!({}));
    let laid: Laid = board.ok("lay", json!({"job": job.job}));
    assert_eq!(laid.missed, 0);
    let list: SwapList = board.on("swaps", json!({}));
    assert_eq!(
        (list.suggested, list.checked, list.swaps.len()),
        (2, 2, 2),
        "{list:?}"
    );

    // With `lay`, one step gives the board it was judged by, all routed.
    let mut walled = board.drawing("routed.ecad");
    let args = json!({"key": list.swaps[0].key, "lay": true});
    let made: SwapMade = board.edit("swap_pins", args);
    let effect = made.edit.board.unwrap();
    assert_eq!((made.laid, effect.unrouted), (2, 0));
    let swapped = board.drawing("swapped.ecad");
    let length = |d: &Drawing| -> f64 {
        let along = |t: &Track| ecad_core::geometry::path_length(&t.points);
        board_of(d).tracks.iter().map(along).sum()
    };
    assert!(length(&swapped) < length(&walled) - 3.0);

    for layer in [CopperLayer::Top, CopperLayer::Bottom] {
        let ends = vec![Pt::new(10.0, 0.4), Pt::new(10.0, 9.6)];
        let wall = Track::new(layer, 0.25, ends);
        board_mut(&mut walled).tracks.push(wall);
    }
    let mut board = Board::of("walled", &walled);
    let list: SwapList = board.on("swaps", json!({}));
    assert_eq!((list.suggested, list.checked), (2, 2));
    assert!(list.swaps.is_empty(), "{list:?}");
    // Nor laid, asked for by a key it didn't list.
    let found = footprints::for_board(&walled, None);
    let ours = swaps::suggest(&walled, &BoardCopper::new(&walled, &found));
    let args = json!({"key": ours[0].key(), "lay": true});
    let why = board.no_edit("swap_pins", args, ErrorCode::Conflict);
    assert!(why.contains("no better"), "{why}");
}

#[test]
fn an_edit_of_the_board_that_changes_nothing_is_no_step() {
    let mut board = routed("nothing");
    board.no_op(
        "move_part",
        json!({"parts": [{"part": "R1", "by": [0, 0]}]}),
    );
    board.no_op(
        "move_part",
        json!({"parts": [{"part": "R1", "to": [5, 5]}]}),
    );
    board.no_op(
        "rotate_part",
        json!({"parts": ["R1", "R2"], "degrees": 360}),
    );
    board.no_op("rotate_part", json!({"parts": ["R1"], "degrees": 0}));
    board.no_op("flip_part", json!({"parts": ["R1"], "side": "top"}));
    // Never changed, so there's nothing to save.
    assert!(!board.history().session.dirty);
}

#[test]
fn parts_that_cant_be_moved_are_named_in_the_refusal() {
    let mut drawing = crossed("refuse-from").saved();
    let locked = placed(&drawing, "R2").id;
    let placements = &mut board_mut(&mut drawing).placements;
    placements
        .iter_mut()
        .find(|p| p.id == locked)
        .unwrap()
        .locked = true;
    let mut board = Board::of("refuse", &drawing);

    let one = |part: &str| json!({"parts": [{"part": part, "by": [1, 0]}]});
    let why = board.no_edit("move_part", one("R2"), ErrorCode::Conflict);
    assert!(why.contains("R2 is locked"), "{why}");
    let why = board.no_edit(
        "rotate_part",
        json!({"parts": ["R1", "R2"]}),
        ErrorCode::Conflict,
    );
    assert!(why.contains("R2 is locked"), "{why}");
    // A lock doesn't stop a flip, as in the app.
    let _: Edited = board.edit("flip_part", json!({"parts": ["R2"]}));

    board.no_edit("move_part", one("R9"), ErrorCode::NotFound);
    board.no_edit("move_part", one(&locked.to_string()), ErrorCode::NotFound);
    board.no_edit("move_part", json!({"parts": []}), ErrorCode::BadArgument);
    board.no_edit("flip_part", json!({"parts": []}), ErrorCode::BadArgument);
    let twice = json!({"parts": ["R1", "R1"]});
    board.no_edit("rotate_part", twice.clone(), ErrorCode::BadArgument);
    board.no_edit("flip_part", twice, ErrorCode::BadArgument);
    for wrong in [
        json!({"part": "R1"}),
        json!({"part": "R1", "to": [1, 1], "by": [1, 1]}),
        json!({"part": "R1", "to": [1e9, 1]}),
        json!({"part": "R1", "by": [1]}),
    ] {
        board.no_edit(
            "move_part",
            json!({"parts": [wrong]}),
            ErrorCode::BadArgument,
        );
    }
    let both = json!({"parts": ["R1"], "degrees": 1, "to_degrees": 1});
    board.no_edit("rotate_part", both, ErrorCode::BadArgument);
}

#[test]
fn numbers_that_arent_are_refused_from_rust_too() {
    let mut board = crossed("nan");
    let session = board.session.clone();
    let before = board.text();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let to = |to, by| {
            Command::MovePart(MovePartArgs {
                session: session.clone(),
                parts: vec![PartMove {
                    part: "R1".into(),
                    to,
                    by,
                }],
                base_revision: None,
            })
        };
        let turn = |degrees, to_degrees| {
            Command::RotatePart(RotatePartArgs {
                session: session.clone(),
                parts: vec!["R1".into()],
                degrees,
                to_degrees,
                base_revision: None,
            })
        };
        let draw = |x, width| {
            Command::AddTrack(AddTrackArgs {
                session: session.clone(),
                layer: "top".into(),
                points: vec![[x, 9.0], [4.0, 9.0]],
                width,
                base_revision: None,
            })
        };
        for command in [
            to(Some([bad, 1.0]), None),
            to(None, Some([1.0, bad])),
            turn(Some(bad), None),
            turn(None, Some(bad)),
            draw(bad, None),
            draw(2.0, Some(bad)),
        ] {
            let error = board.api.call(command.clone()).expect_err("a refusal");
            assert_eq!(error.code, ErrorCode::BadArgument, "{command:?}");
        }
    }
    assert_eq!(board.text(), before);
}

#[test]
fn a_stale_revision_stops_an_edit() {
    let mut board = crossed("stale");
    let stale = json!({"parts": [{"part": "R1", "by": [1, 0]}], "base_revision": 99});
    board.no_edit("move_part", stale, ErrorCode::Conflict);
    let stale = json!({"mode": "renumber", "base_revision": 99});
    board.no_edit("annotate", stale, ErrorCode::Conflict);
}

#[test]
fn a_part_with_no_place_on_the_board_is_said_to_have_none() {
    let mut drawing = crossed("unplaced-from").saved();
    let gone = placed(&drawing, "R1").id;
    let kept = |p: &BoardPlacement| p.id != gone;
    board_mut(&mut drawing).placements.retain(kept);
    let mut board = Board::of("unplaced", &drawing);
    for (name, args) in [
        (
            "move_part",
            json!({"parts": [{"part": "R1", "by": [1, 0]}]}),
        ),
        ("rotate_part", json!({"parts": ["R1"]})),
        ("flip_part", json!({"parts": ["R2", "R1"]})),
    ] {
        let why = board.no_edit(name, args, ErrorCode::NotFound);
        assert!(why.contains("R1 isn't on the board"), "{why}");
    }
}

#[test]
fn a_drawing_with_no_board_has_none_to_edit() {
    let mut board = Board::of("no-board", &Drawing::new_drawing());
    let line = json!({"layer": "top", "points": [[0, 0], [1, 0]]});
    board.no_edit("add_track", line, ErrorCode::NotFound);
    board.no_edit("remove_copper", json!({"trim": true}), ErrorCode::NotFound);
    let copper = board.with_session(json!({}));
    assert_eq!(board.refused("copper", copper), ErrorCode::NotFound);
    let swaps: SwapList = board.on("swaps", json!({}));
    assert!(swaps.swaps.is_empty());
}
