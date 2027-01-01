//! That what's cut is right, and that the file's solids are closed.

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use super::*;
use crate::board::{Board, BoardPlacement};
use crate::board_edge::{Corner, Cutout};
use crate::footprint::Pad;
use crate::model::{Page, Size};

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<Pt> {
    vec![
        Pt::new(x, y),
        Pt::new(x + w, y),
        Pt::new(x + w, y + h),
        Pt::new(x, y + h),
    ]
}

fn ring(points: Vec<Pt>) -> Ring {
    let mut closed = points.clone();
    closed.push(points[0]);
    Ring::new(ArcPath::lines(&closed).unwrap()).unwrap()
}

fn round(x: f64, y: f64, radius: f64) -> Ring {
    let at = Pt::new(x, y);
    Ring::new(hole(at, at, radius)).unwrap()
}

fn area(cut: &Cut) -> f64 {
    let of = |path: &ArcPath| {
        let mut flat = path.flat();
        flat.pop();
        ring_area(&flat)
    };
    let piece = |p: &Plate| of(&p.outline) + p.holes.iter().map(of).sum::<f64>();
    cut.pieces.iter().map(piece).sum()
}

fn drawing(board: Board) -> Drawing {
    Drawing {
        pages: vec![Page {
            board: Some(board),
            ..Page::default()
        }],
        ..Drawing::default()
    }
}

/// Every solid's edges are each gone along once each way: no gaps, no loose
/// sheets, and no face inside out beside its neighbours.
fn assert_closed(text: &str) {
    let mut ways: HashMap<&str, Vec<&str>> = HashMap::new();
    for line in text.lines() {
        if let Some((_, rest)) = line.split_once("=ORIENTED_EDGE('',*,*,") {
            let (edge, way) = rest.trim_end_matches(");").split_once(',').unwrap();
            ways.entry(edge).or_default().push(way);
        }
    }
    let edges = text.matches("=EDGE_CURVE(").count();
    assert!(edges > 0);
    assert_eq!(ways.len(), edges, "an edge no face uses");
    for (edge, mut way) in ways {
        way.sort_unstable();
        assert_eq!(way, [".F.", ".T."], "{edge}");
    }
}

/// Every `#n` used is written.
fn assert_whole(text: &str) {
    let written: HashSet<&str> = text
        .lines()
        .filter_map(|l| Some(l.strip_prefix('#')?.split_once('=')?.0))
        .collect();
    for part in text.split('#').skip(1) {
        let end = part.find(|c: char| !c.is_ascii_digit()).unwrap();
        assert!(written.contains(&part[..end]), "#{}", &part[..end]);
    }
}

#[test]
fn a_board_keeps_its_arcs_holes_and_thickness() {
    let mut board = Board {
        thickness: 1.2,
        cutouts: vec![Cutout::new(rectangle(5.0, 5.0, 4.0, 4.0))],
        placements: vec![BoardPlacement {
            footprint: "HOLES".into(),
            offset: Pt::new(20.0, 10.0),
            ..BoardPlacement::default()
        }],
        ..Board::default()
    };
    // Its right side is half a circle.
    board.set_corners(vec![
        Corner::sharp(Pt::new(0.0, 0.0)),
        Corner {
            at: Pt::new(30.0, 0.0),
            bend: 1.0,
        },
        Corner::sharp(Pt::new(30.0, 20.0)),
        Corner::sharp(Pt::new(0.0, 20.0)),
    ]);
    let slotted = Pad {
        center: Pt::new(0.0, 5.0),
        size: Size::new(2.0, 3.0),
        drill: Some(1.0),
        slot: Some(Size::new(1.0, 2.0)),
        ..Pad::default()
    };
    let bare = Pad {
        size: Size::new(3.0, 3.0),
        drill: Some(3.0),
        unplated: true,
        ..Pad::default()
    };
    let surface = Pad {
        center: Pt::new(5.0, 0.0),
        size: Size::new(1.0, 1.0),
        ..Pad::default()
    };
    let footprint = Footprint {
        pads: vec![slotted, bare, surface],
        ..Footprint::default()
    };
    let footprints = HashMap::from([("HOLES".to_string(), footprint)]);
    let drawing = drawing(board);

    let step = board_of(&drawing, &footprints);
    assert!(step.notes.is_empty(), "{:?}", step.notes);
    assert_closed(&step.text);
    assert_whole(&step.text);
    assert_eq!(step.text.matches("MANIFOLD_SOLID_BREP").count(), 1);
    // The side, two halves of the round hole and the slot's two ends.
    assert_eq!(step.text.matches("=CYLINDRICAL_SURFACE(").count(), 5);
    for radius in ["10.", "1.5", "0.5"] {
        assert!(step.text.contains(&format!(",{radius});")), "{radius}");
    }
    assert!(step.text.contains(",1.2))"));

    // Without the footprint its holes can't be known, which it says.
    let step = board_of(&drawing, &HashMap::new());
    assert_eq!(step.notes.len(), 1);
}

/// A reader drops what's made of an entity it has no such name for, and says
/// nothing: these are the names KiCad's own STEP files use, spelt as there.
#[test]
fn every_entity_is_one_step_has() {
    let known = [
        "ADVANCED_BREP_SHAPE_REPRESENTATION",
        "ADVANCED_FACE",
        "APPLICATION_CONTEXT",
        "APPLICATION_PROTOCOL_DEFINITION",
        "AXIS2_PLACEMENT_3D",
        "CARTESIAN_POINT",
        "CIRCLE",
        "CLOSED_SHELL",
        "CYLINDRICAL_SURFACE",
        "DIRECTION",
        "EDGE_CURVE",
        "EDGE_LOOP",
        "FACE_BOUND",
        "FACE_OUTER_BOUND",
        "LINE",
        "MANIFOLD_SOLID_BREP",
        "ORIENTED_EDGE",
        "PLANE",
        "PRODUCT",
        "PRODUCT_CONTEXT",
        "PRODUCT_DEFINITION",
        "PRODUCT_DEFINITION_CONTEXT",
        "PRODUCT_DEFINITION_FORMATION",
        "PRODUCT_DEFINITION_SHAPE",
        "PRODUCT_RELATED_PRODUCT_CATEGORY",
        "SHAPE_DEFINITION_REPRESENTATION",
        "UNCERTAINTY_MEASURE_WITH_UNIT",
        "VECTOR",
        "VERTEX_POINT",
    ];
    let cut = cut(
        ring(rectangle(0.0, 0.0, 10.0, 10.0)),
        vec![round(5.0, 5.0, 1.0)],
    );
    let text = writer::file("x", &cut.pieces, 1.6);
    for line in text.lines().filter(|l| l.starts_with('#')) {
        let name = line.split_once('=').unwrap().1.split('(').next().unwrap();
        // The units and the space they're for have several names, in brackets.
        assert!(name.is_empty() || known.contains(&name), "{name}");
    }
}

fn board_of(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Step {
    board(drawing, footprints, "Dale's \u{b5}board").unwrap()
}

#[test]
fn whats_no_board_is_refused() {
    let none = HashMap::new();
    assert!(board(&Drawing::default(), &none, "x").is_err());
    let flat = Board {
        outline: Vec::new(),
        ..Board::default()
    };
    assert!(board(&drawing(flat), &none, "x").is_err());
    let thin = Board {
        outline: rectangle(0.0, 0.0, 10.0, 10.0),
        thickness: 0.0,
        ..Board::default()
    };
    assert!(board(&drawing(thin), &none, "x").is_err());
}

#[test]
fn holes_apart_stay_round_and_those_off_the_board_go() {
    let holes = vec![
        round(3.0, 3.0, 1.0),
        round(3.0, 3.0, 1.0),  // the same again
        round(3.0, 3.0, 0.5),  // inside it
        round(20.0, 3.0, 1.0), // off the board
    ];
    let cut = cut(ring(rectangle(0.0, 0.0, 10.0, 10.0)), holes);
    assert!(!cut.straightened);
    assert_eq!(cut.pieces[0].holes.len(), 1);
    assert!((area(&cut) - (100.0 - PI)).abs() < 0.01);
}

#[test]
fn holes_that_meet_are_one() {
    // Two round holes overlap; a third is clear and stays round.
    let holes = vec![
        round(3.0, 3.0, 1.0),
        round(4.0, 3.0, 1.0),
        round(8.0, 8.0, 1.0),
    ];
    let cut = cut(ring(rectangle(0.0, 0.0, 10.0, 10.0)), holes);
    assert!(cut.straightened);
    let holes = &cut.pieces[0].holes;
    assert_eq!(holes.len(), 2);
    let arcs = |path: &ArcPath| path.pieces.iter().any(|p| matches!(p, Piece::Arc { .. }));
    assert_eq!(holes.iter().filter(|h| arcs(h)).count(), 1);
    // Two circles, a radius apart, share this much.
    let shared = 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0;
    assert!((area(&cut) - (100.0 - 3.0 * PI + shared)).abs() < 0.02);
}

#[test]
fn a_hole_over_the_edge_bites_it_and_a_slot_across_splits_it() {
    let square = || ring(rectangle(0.0, 0.0, 10.0, 10.0));
    let bitten = cut(square(), vec![round(0.0, 5.0, 1.0), round(5.0, 5.0, 1.0)]);
    assert_eq!(bitten.pieces.len(), 1);
    assert_eq!(bitten.pieces[0].holes.len(), 1);
    assert!((area(&bitten) - (100.0 - 1.5 * PI)).abs() < 0.02);
    assert_closed(&writer::file("x", &bitten.pieces, 1.6));

    let across = ring(rectangle(-1.0, 4.0, 12.0, 2.0));
    let split = cut(square(), vec![across, round(5.0, 8.0, 1.0)]);
    assert_eq!(split.pieces.len(), 2);
    assert!((area(&split) - (80.0 - PI)).abs() < 0.01);
    assert_closed(&writer::file("x", &split.pieces, 1.6));
}
