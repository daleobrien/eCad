//! Holes cut in the board: routes and pours keep clear of one as of the
//! board's edge, Design Check finds what's in or across one, and it's in the
//! file the fab cuts by.

use std::collections::HashMap;

use ecad_core::auto_place;
use ecad_core::checks::{self, Issue, Rule};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::geometry::Rect;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::suggest::{plan_route, put, Request};
use ecad_core::{
    Board, BoardPlacement, CopperLayer, Corner, Cutout, Keepout, Netlist, Pt, Track, Via, Zone,
};
use uuid::Uuid;

const WIDTH: f64 = 0.25;
const PAD_A: Pt = Pt { x: 10.0, y: 25.0 };
const PAD_B: Pt = Pt { x: 30.0, y: 25.0 };

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(index: i32, pins: Vec<Primitive>) -> Part {
    let info = PartInfo {
        prefix: "R".into(),
        index: Some(index),
        footprint: "PAD".into(),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

fn placement(part: &Part, at: Pt) -> BoardPlacement {
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "PAD".into(),
        offset: at,
        ..BoardPlacement::default()
    }
}

/// A square hole 6 mm across, centred between the pads.
fn square() -> Cutout {
    let (x, y) = (20.0, 25.0);
    Cutout::new(vec![
        Pt::new(x - 3.0, y - 3.0),
        Pt::new(x + 3.0, y - 3.0),
        Pt::new(x + 3.0, y + 3.0),
        Pt::new(x - 3.0, y + 3.0),
    ])
}

/// R1 pin 1 wired to R2 pin 1, their pads 20 mm apart, `hole` between
/// them.
fn board(hole: Cutout) -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part(1, vec![pin(1, Pt::new(0.0, 0.0))]);
    let r2 = part(2, vec![pin(1, Pt::new(50.0, 0.0))]);
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let placements = vec![placement(&r1, PAD_A), placement(&r2, PAD_B)];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, wire];
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            cutouts: vec![hole],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let pad = Footprint {
        name: "PAD".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.5, 1.5),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("PAD".to_string(), pad)]))
}

fn board_of(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// Design Check's problems of `rule`.
fn found(drawing: &Drawing, footprints: &HashMap<String, Footprint>, rule: Rule) -> Vec<Issue> {
    let open = checks::run(drawing, footprints, None).open;
    open.into_iter().filter(|i| i.rule == rule).collect()
}

/// The Gerber of the board's edge.
fn edge_file(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> String {
    let output = ecad_core::gerber::manufacturing(drawing, footprints, "test").unwrap();
    let mut files = output.files.into_iter();
    files
        .find(|(name, _)| name == "test-Edge_Cuts.gbr")
        .unwrap()
        .1
}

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

#[test]
fn routing_goes_round_a_hole_with_the_edge_gap() {
    let (mut drawing, footprints) = board(square());
    let edge = board_of(&mut drawing).limits().edge;
    let request = Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    };
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request).unwrap();
    let hole = square().keepout();
    for track in &laying.tracks {
        for w in track.points.windows(2) {
            let gap = hole.distance_to_segment(w[0], w[1]) - track.width / 2.0;
            assert!(gap >= edge - 1e-3, "{gap:.3} mm: {:?}", track.points);
        }
    }
    let mut after = drawing.clone();
    put(&mut after, &laying);
    for rule in [Rule::TrackOffBoard, Rule::NearEdge] {
        assert!(found(&after, &footprints, rule).is_empty(), "{rule:?}");
    }
}

#[test]
fn a_pad_beside_a_slot_can_still_be_reached() {
    // A slot 0.1 mm from the first pad: nearer than the fab likes.
    let slot = [(10.85, 23.0), (11.85, 23.0), (11.85, 27.0), (10.85, 27.0)];
    let slot = slot.iter().map(|&(x, y)| Pt::new(x, y)).collect();
    let (drawing, footprints) = board(Cutout::new(slot));
    let request = Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    };
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request).unwrap();
    let mut after = drawing.clone();
    put(&mut after, &laying);
    assert!(found(&after, &footprints, Rule::TrackOffBoard).is_empty());
}

#[test]
fn design_check_finds_copper_in_and_across_a_hole() {
    let (mut drawing, footprints) = board(square());
    let board = board_of(&mut drawing);
    // Both its ends are on the board.
    let across = Track::new(CopperLayer::Top, WIDTH, vec![PAD_A, PAD_B]);
    board.tracks.push(across);
    board.vias.push(via(Pt::new(20.0, 27.0)));
    board.vias.push(via(Pt::new(20.0, 35.0)));
    let off = found(&drawing, &footprints, Rule::TrackOffBoard);
    assert_eq!(off.len(), 2, "{off:?}");
    assert!(off.iter().all(Issue::is_error));
}

#[test]
fn pours_fill_round_a_hole_with_the_edge_gap() {
    let (mut drawing, footprints) = board(square());
    let board = board_of(&mut drawing);
    board.zones.push(Zone::new("GND", CopperLayer::Top));
    let edge = board.limits().edge;
    let fills = ecad_core::pour::fill_board(&drawing, &footprints);
    let filled = |x: f64| fills.iter().any(|f| f.contains(Pt::new(x, 25.0)));
    assert!(!filled(20.0));
    assert!(!filled(17.0 - edge + 0.02));
    assert!(filled(17.0 - edge - 0.1));
}

#[test]
fn the_fab_is_given_every_hole_and_arcs_as_arcs() {
    let (mut drawing, footprints) = board(square());
    let plain = edge_file(&drawing, &footprints);
    assert_eq!(plain.matches("D02*").count(), 2, "{plain}");
    assert!(!plain.contains("G03") && !plain.contains("G02"));
    // A round one, as two half turns.
    let bends = |x: f64| Corner {
        at: Pt::new(x, 40.0),
        bend: 1.0,
    };
    let mut round = Cutout::new(Vec::new());
    round.set_corners(vec![bends(10.0), bends(14.0)]);
    board_of(&mut drawing).cutouts.push(round);
    let file = edge_file(&drawing, &footprints);
    assert_eq!(file.matches("D02*").count(), 3, "{file}");
    assert!(file.contains("G03") || file.contains("G02"), "{file}");
}

#[test]
fn design_check_finds_a_hole_out_of_place_or_too_narrow() {
    let (mut drawing, footprints) = board(square());
    assert!(found(&drawing, &footprints, Rule::CutoutClash).is_empty());
    assert!(found(&drawing, &footprints, Rule::NarrowCutout).is_empty());
    let ring = |r: Rect| {
        vec![
            Pt::new(r.x, r.y),
            Pt::new(r.max_x(), r.y),
            Pt::new(r.max_x(), r.max_y()),
            Pt::new(r.x, r.max_y()),
        ]
    };
    let mut with = |r: Rect| {
        let board = board_of(&mut drawing);
        board.cutouts.truncate(1);
        board.cutouts.push(Cutout::new(ring(r)));
        let count = |rule| found(&drawing, &footprints, rule).len();
        (count(Rule::CutoutClash), count(Rule::NarrowCutout))
    };
    // Over the board's edge, wholly off it, over the other, inside the other.
    assert_eq!(with(Rect::new(-2.0, 10.0, 5.0, 5.0)), (1, 0));
    assert_eq!(with(Rect::new(-20.0, 10.0, 5.0, 5.0)), (1, 0));
    assert_eq!(with(Rect::new(18.0, 20.0, 5.0, 5.0)), (1, 0));
    assert_eq!(with(Rect::new(19.0, 24.0, 2.0, 2.0)), (1, 0));
    // A slot JLCPCB can't mill, and one it can.
    assert_eq!(with(Rect::new(5.0, 10.0, 9.0, 0.6)), (0, 1));
    assert_eq!(with(Rect::new(5.0, 10.0, 9.0, 1.0)), (0, 0));
}

#[test]
fn an_old_imports_hole_can_be_made_one() {
    let (mut drawing, footprints) = board(square());
    let board = board_of(&mut drawing);
    board.cutouts.clear();
    let mut old = Keepout::new(square().outline);
    old.name = "Cut-out".into();
    board.keepouts.push(old);
    let issue = found(&drawing, &footprints, Rule::HoleNotCut).remove(0);
    assert!(!issue.is_error());
    let fix = issue.fix.unwrap();
    assert_eq!(fix.label(), "Make it a cut-out");
    assert!(fix.apply(&mut drawing));
    assert!(found(&drawing, &footprints, Rule::HoleNotCut).is_empty());
    let board = board_of(&mut drawing);
    assert!(board.keepouts.is_empty());
    assert_eq!(board.cutouts[0].outline, square().outline);
    assert!(!fix.apply(&mut drawing), "only once");
}

#[test]
fn new_footprints_are_put_clear_of_a_hole() {
    let (mut drawing, _) = board(square());
    let board = board_of(&mut drawing);
    board.placements.clear();
    board.auto_place = true;
    // All but a strip at the bottom of the board.
    let area = board.outline_bounds();
    let hole = Rect::new(area.x + 2.0, area.y + 12.0, area.w - 4.0, area.h - 14.0);
    board.cutouts[0].outline = vec![
        Pt::new(hole.x, hole.y),
        Pt::new(hole.max_x(), hole.y),
        Pt::new(hole.max_x(), hole.max_y()),
        Pt::new(hole.x, hole.max_y()),
    ];
    let size = Rect::new(-2.0, -2.0, 4.0, 4.0);
    assert!(auto_place::sync(&mut drawing, |_| Some(size)));
    let board = board_of(&mut drawing);
    assert_eq!(board.placements.len(), 2);
    for placed in &board.placements {
        assert!(!placed.world_rect(size).intersects(&hole));
        assert!(area.contains(placed.offset));
    }
}
