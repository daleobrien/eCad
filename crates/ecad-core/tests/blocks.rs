//! Blocks on a real drawing: R1 and C1 with a wire between, placed on the
//! board with a track between their pads. Made into a block, placed again
//! (R2 and C2, laid beside the board), edited once from either copy, and
//! unlinked.

use std::collections::HashSet;

use ecad_core::blocks;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind};
use ecad_core::{Board, BoardPlacement, CopperLayer, Extent, Pt, Track, Transform};
use uuid::Uuid;

fn part(prefix: &str, value: &str, at: Pt) -> Part {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = 1;
    let body = Primitive::new(PrimitiveKind::Line, vec![at, at + Pt::new(10.0, 0.0)]);
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        value: value.into(),
        footprint: "0603".into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin, body], Some(info))
}

/// The drawing, and R1's and C1's ids.
fn drawing() -> (Drawing, Uuid, Uuid) {
    let r = part("R", "10k", Pt::new(50.0, 50.0));
    let c = part("C", "100n", Pt::new(80.0, 50.0));
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(60.0, 50.0), Pt::new(80.0, 50.0)],
        )],
        None,
    );
    let (r_id, c_id) = (r.id, c.id);
    let placement = |part: Uuid, x: f64| BoardPlacement {
        id: Uuid::new_v4(),
        part,
        footprint: "0603".into(),
        offset: Pt::new(x, 10.0),
        ..BoardPlacement::default()
    };
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r, c, wire];
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(40.0, 0.0),
                Pt::new(40.0, 30.0),
                Pt::new(0.0, 30.0),
            ],
            placements: vec![placement(r_id, 10.0), placement(c_id, 20.0)],
            tracks: vec![
                Track::new(
                    CopperLayer::Top,
                    0.25,
                    vec![Pt::new(10.5, 10.0), Pt::new(19.5, 10.0)],
                ),
                // Far from both: not part of the layout.
                Track::new(
                    CopperLayer::Top,
                    0.25,
                    vec![Pt::new(30.0, 25.0), Pt::new(35.0, 25.0)],
                ),
            ],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    (drawing, r_id, c_id)
}

fn references(drawing: &Drawing) -> Vec<String> {
    let mut out: Vec<String> = drawing.pages[0]
        .parts
        .iter()
        .filter_map(|p| p.info.as_ref().map(|i| i.reference()))
        .collect();
    out.sort();
    out
}

fn find<'a>(drawing: &'a Drawing, reference: &str) -> &'a Part {
    drawing.pages[0]
        .parts
        .iter()
        .find(|p| p.info.as_ref().is_some_and(|i| i.reference() == reference))
        .unwrap_or_else(|| panic!("no {reference}"))
}

fn board(drawing: &Drawing) -> &Board {
    drawing.pages[1].board.as_ref().unwrap()
}

/// R1 and C1 made a block and placed again at (50, 100).
fn with_copy() -> (Drawing, Uuid, Uuid, Uuid) {
    let (mut drawing, r, c) = drawing();
    let block = blocks::make(&mut drawing, 0, &HashSet::from([r, c]), "Filter").unwrap();
    let (copy, ids) = blocks::place(&mut drawing, 0, block, Pt::new(50.0, 100.0)).unwrap();
    assert_eq!(ids.len(), 2);
    (drawing, block, copy, r)
}

#[test]
fn a_block_keeps_its_parts_and_layout() {
    let (mut drawing, r, c) = drawing();
    let block = blocks::make(&mut drawing, 0, &HashSet::from([r, c]), "Filter").unwrap();
    let made = &drawing.blocks[0];
    assert_eq!((made.id, made.name.as_str()), (block, "Filter"));
    assert_eq!(made.parts.len(), 2);
    let layout = made.layout.as_ref().unwrap();
    assert_eq!(layout.placements.len(), 2);
    // The track between them, not the one far off.
    assert_eq!(layout.tracks.len(), 1);
    // R1 and C1 are its first copy; the wire isn't in it.
    assert_eq!(blocks::copies(&drawing, block)[0].1.len(), 2);
    assert!(drawing.pages[0].parts[2].block.is_none());
}

#[test]
fn a_copy_takes_new_references_and_is_laid_beside_the_board() {
    let (drawing, block, copy, _) = with_copy();
    assert_eq!(references(&drawing), ["C1", "C2", "R1", "R2"]);
    // Drawn where it was placed.
    let r2 = find(&drawing, "R2");
    let bounds = drawing.pages[0]
        .parts
        .iter()
        .filter(|p| p.block.is_some_and(|m| m.copy == copy))
        .map(|p| p.bounds())
        .reduce(|a, b| a.union(b))
        .unwrap();
    assert!((bounds.min_x() - 50.0).abs() < 1e-9 && (bounds.min_y() - 100.0).abs() < 1e-9);
    let offset = r2.block.unwrap().offset;
    assert_eq!(r2.items[0].points[0], Pt::new(50.0, 50.0) + offset);
    assert_eq!(r2.block.unwrap().copy, copy);
    assert_eq!(blocks::copies(&drawing, block).len(), 2);
    // Its layout, to the right of the board and everything on it.
    let b = board(&drawing);
    assert_eq!(b.placements.len(), 4);
    let r2_at = b
        .placements
        .iter()
        .find(|p| p.part == r2.id)
        .unwrap()
        .offset;
    let c2 = find(&drawing, "C2");
    let c2_at = b
        .placements
        .iter()
        .find(|p| p.part == c2.id)
        .unwrap()
        .offset;
    assert!(r2_at.x > 40.0 && (c2_at.x - r2_at.x - 10.0).abs() < 1e-9);
    assert_eq!(b.tracks.len(), 3);
    let laid = &b.tracks[2];
    assert!((laid.points[0].x - (r2_at.x + 0.5)).abs() < 1e-9);
}

#[test]
fn editing_one_copy_updates_the_others() {
    let (mut drawing, block, copy, r1) = with_copy();
    let r2_id = find(&drawing, "R2").id;
    let r2_at = find(&drawing, "R2").items[0].points[0];
    // A new value on R1, in the first copy.
    let first = drawing.pages[0]
        .parts
        .iter_mut()
        .find(|p| p.id == r1)
        .unwrap();
    first.info.as_mut().unwrap().value = "4k7".into();
    let first_copy = first.block.unwrap().copy;
    assert_ne!(first_copy, copy);
    assert_eq!(blocks::edit_from_copy(&mut drawing, block, first_copy), 1);
    let r2 = find(&drawing, "R2");
    assert_eq!(r2.info.as_ref().unwrap().value, "4k7");
    // Same part, same place.
    assert_eq!(r2.id, r2_id);
    assert_eq!(r2.items[0].points[0], r2_at);
    assert_eq!(references(&drawing), ["C1", "C2", "R1", "R2"]);

    // Moved, then edited from the other copy: it stays where it was moved.
    for part in drawing.pages[0].parts.iter_mut() {
        if part.block.is_some_and(|m| m.copy == copy) {
            part.move_by(Pt::new(0.0, 20.0));
        }
    }
    let c2 = drawing.pages[0]
        .parts
        .iter_mut()
        .find(|p| p.info.as_ref().is_some_and(|i| i.reference() == "C2"))
        .unwrap();
    c2.info.as_mut().unwrap().value = "1u".into();
    assert_eq!(blocks::edit_from_copy(&mut drawing, block, copy), 1);
    assert_eq!(find(&drawing, "C1").info.as_ref().unwrap().value, "1u");
    assert_eq!(find(&drawing, "C1").items[0].points[0], Pt::new(80.0, 50.0));
    assert_eq!(
        find(&drawing, "R2").items[0].points[0],
        r2_at + Pt::new(0.0, 20.0)
    );
}

#[test]
fn a_part_taken_out_of_the_block_leaves_every_copy() {
    let (drawing, block, _, r1) = drawing_with_r1_removed();
    assert_eq!(references(&drawing), ["C1", "C2"]);
    // R2's placement went with it; R1 was deleted by hand (its placement
    // is the editor's to remove).
    let b = board(&drawing);
    assert!(b
        .placements
        .iter()
        .all(|p| { p.part == r1 || drawing.pages[0].parts.iter().any(|q| q.id == p.part) }));
    assert_eq!(b.placements.len(), 3);
    assert_eq!(drawing.blocks[0].parts.len(), 1);
    assert_eq!(blocks::copies(&drawing, block).len(), 2);
}

fn drawing_with_r1_removed() -> (Drawing, Uuid, Uuid, Uuid) {
    let (mut drawing, block, copy, r1) = with_copy();
    let first_copy = drawing.pages[0]
        .parts
        .iter()
        .find(|p| p.id == r1)
        .unwrap()
        .block
        .unwrap()
        .copy;
    drawing.pages[0].parts.retain(|p| p.id != r1);
    blocks::edit_from_copy(&mut drawing, block, first_copy);
    (drawing, block, copy, r1)
}

#[test]
fn an_unlinked_copy_is_left_alone() {
    let (mut drawing, block, copy, r1) = with_copy();
    assert_eq!(blocks::unlink(&mut drawing, copy), 2);
    assert_eq!(blocks::copies(&drawing, block).len(), 1);
    let first = drawing.pages[0]
        .parts
        .iter_mut()
        .find(|p| p.id == r1)
        .unwrap();
    first.info.as_mut().unwrap().value = "1M".into();
    let first_copy = first.block.unwrap().copy;
    blocks::edit_from_copy(&mut drawing, block, first_copy);
    assert_eq!(find(&drawing, "R2").info.as_ref().unwrap().value, "10k");
}

#[test]
fn a_drawing_keeps_its_blocks_when_saved() {
    let (drawing, block, copy, _) = with_copy();
    let bytes = ecad_core::document::write_drawing(&drawing).unwrap();
    let opened = ecad_core::document::read_drawing(&bytes).unwrap();
    assert_eq!(opened.blocks, drawing.blocks);
    assert_eq!(blocks::copies(&opened, block).len(), 2);
    assert_eq!(find(&opened, "R2").block.unwrap().copy, copy);
}
