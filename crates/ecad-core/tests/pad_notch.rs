//! Pads notched clear of holes: a footprint like a Kailh hot-swap socket,
//! whose bare holes come within a pad, gets a round notch cut out of the
//! pad round each hole (the hole's radius plus a clearance), and the
//! Gerbers draw the pad with the notch left out.

use std::collections::HashMap;

use ecad_core::footprint::{Footprint, Pad, PadShape};
use ecad_core::gerber::manufacturing;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::{Board, BoardPlacement, Pt};
use uuid::Uuid;

const CLEARANCE: f64 = 0.3;
/// The pad, and the hole beside it that cuts 0.5 mm into it.
const PAD: Pt = Pt { x: 3.275, y: -5.95 };
const HOLE: Pt = Pt { x: 5.0, y: -3.75 };

fn socket() -> Footprint {
    Footprint {
        name: "SOCKET".into(),
        pads: vec![
            Pad {
                number: 1,
                shape: PadShape::Rect,
                center: PAD,
                size: Size::new(2.6, 2.6),
                ..Pad::default()
            },
            Pad {
                number: 0,
                shape: PadShape::Circle,
                center: HOLE,
                size: Size::new(3.0, 3.0),
                drill: Some(3.0),
                unplated: true,
                ..Pad::default()
            },
        ],
        ..Footprint::default()
    }
}

#[test]
fn a_pad_a_hole_cuts_into_is_found_and_notched_round_it() {
    let mut footprint = socket();
    let over = footprint.pads_over_holes(CLEARANCE);
    assert_eq!(over.len(), 1);
    assert_eq!(over[0].0, 0);
    let done = footprint.notch_pads_clear_of_holes(CLEARANCE);
    assert_eq!((done.notched, done.not), (1, 0));
    let cuts = &footprint.pads[0].cuts;
    assert_eq!(cuts.len(), 1);
    assert!((PAD + cuts[0].at).distance(HOLE) < 1e-9);
    assert!((cuts[0].radius - (1.5 + CLEARANCE)).abs() < 1e-9);
    // Done once: nothing more to do.
    assert!(footprint.pads_over_holes(CLEARANCE).is_empty());
    assert_eq!(footprint.notch_pads_clear_of_holes(CLEARANCE).notched, 0);
}

#[test]
fn the_notched_copper_keeps_its_clearance_from_the_hole() {
    let mut footprint = socket();
    footprint.notch_pads_clear_of_holes(CLEARANCE);
    let copper = footprint.pads[0].copper(32);
    assert_eq!(copper.len(), 1, "one piece of copper");
    let corners: Vec<Pt> = copper.iter().flatten().flatten().copied().collect();
    let nearest = corners
        .iter()
        .map(|p| p.distance(HOLE))
        .fold(f64::INFINITY, f64::min);
    assert!(nearest >= 1.5 + CLEARANCE - 1e-3, "{nearest:.3} mm");
    // Most of the pad is still there: the middle, and the far corner.
    let outer = &copper[0][0];
    assert!(outer
        .iter()
        .any(|p| p.distance(PAD + Pt::new(-1.3, -1.3)) < 1e-6));
}

#[test]
fn a_hole_under_a_pads_middle_is_left_alone() {
    let mut footprint = socket();
    footprint.pads[1].center = PAD + Pt::new(0.5, 0.0);
    let done = footprint.notch_pads_clear_of_holes(CLEARANCE);
    assert_eq!((done.notched, done.not), (0, 1));
    assert!(footprint.pads[0].cuts.is_empty());
}

#[test]
fn a_pad_clear_of_the_holes_is_not_touched() {
    let mut footprint = socket();
    footprint.pads[1].center = PAD + Pt::new(6.0, 0.0);
    assert!(footprint.pads_over_holes(CLEARANCE).is_empty());
    assert_eq!(footprint.notch_pads_clear_of_holes(CLEARANCE).notched, 0);
}

/// A board with the socket placed at (20, 20).
fn board() -> Drawing {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::ORIGIN]);
    pin.number = 1;
    let part = Part::new(
        vec![pin],
        Some(PartInfo {
            prefix: "SW".into(),
            index: Some(1),
            footprint: "SOCKET".into(),
            ..PartInfo::default()
        }),
    );
    let placement = BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "SOCKET".into(),
        offset: Pt::new(20.0, 20.0),
        ..BoardPlacement::default()
    };
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![part];
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(40.0, 0.0),
                Pt::new(40.0, 40.0),
                Pt::new(0.0, 40.0),
            ],
            placements: vec![placement],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing
}

fn front_copper(footprint: Footprint) -> String {
    let footprints = HashMap::from([("SOCKET".to_string(), footprint)]);
    let output = manufacturing(&board(), &footprints, "t").unwrap();
    output
        .files
        .into_iter()
        .find(|(name, _)| name == "t-F_Cu.gbr")
        .unwrap()
        .1
}

#[test]
fn the_gerbers_draw_a_notched_pad_as_a_region_without_the_notch() {
    let plain = front_copper(socket());
    assert!(plain.contains("R,2.6"), "a plain square pad is flashed");
    let mut notched = socket();
    notched.notch_pads_clear_of_holes(CLEARANCE);
    let text = front_copper(notched);
    assert!(!text.contains("R,2.6"), "not flashed whole");
    assert!(text.contains("G36*"), "drawn as a region");
    // No corner of the region within the clearance of the hole (board
    // millimetres: the footprint is at (20, 20)).
    let hole = HOLE + Pt::new(20.0, 20.0);
    let corners: Vec<Pt> = text
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix('X')?;
            let (x, rest) = rest.split_once('Y')?;
            let y = rest.split_once('D')?.0;
            Some(Pt::new(
                x.parse::<f64>().ok()? / 1e6,
                y.parse::<f64>().ok()? / 1e6,
            ))
        })
        .collect();
    assert!(!corners.is_empty());
    let nearest = corners
        .iter()
        .map(|p| p.distance(hole))
        .fold(f64::INFINITY, f64::min);
    assert!(nearest >= 1.5 + CLEARANCE - 1e-3, "{nearest:.3} mm");
}
