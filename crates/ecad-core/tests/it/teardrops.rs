//! Teardrops on a real drawing: U1 pin 1 joined to J1 pin 1 by DP, a
//! straight track between their pads, and a GND pour over the board.
//! With the board's teardrops on, each end of the track takes one, the
//! Gerbers carry them, and the pour keeps its gap from them; off, there
//! are none, but a sharp wedge is filled all the same.

use std::collections::HashMap;

use ecad_core::footprint::{Footprint, Pad};
use ecad_core::geometry::Geometry;
use ecad_core::gerber::manufacturing;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::rules::NetLimits;
use ecad_core::teardrop;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track, Zone};
use uuid::Uuid;

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(prefix: &str, at: Pt) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        footprint: "ONE".into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin(1, at)], Some(info))
}

fn named(name: &str, a: Pt, b: Pt) -> Vec<Part> {
    let wire = Primitive::new(PrimitiveKind::Wire, vec![a, b]);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![a]);
    label.text = name.into();
    vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
}

fn board(teardrops: bool, pour: bool) -> (Drawing, HashMap<String, Footprint>) {
    let u1 = part("U", Pt::new(0.0, 0.0));
    let j1 = part("J", Pt::new(100.0, 0.0));
    let placement = |part: &Part, at: Pt| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "ONE".into(),
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    };
    let placements = vec![
        placement(&u1, Pt::new(20.0, 25.0)),
        placement(&j1, Pt::new(50.0, 25.0)),
    ];
    let mut parts = vec![u1, j1];
    parts.extend(named("DP", Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)));
    parts.extend(named("GND", Pt::new(0.0, -50.0), Pt::new(20.0, -50.0)));
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            tracks: vec![Track::new(
                CopperLayer::Top,
                0.25,
                vec![Pt::new(20.0, 25.0), Pt::new(50.0, 25.0)],
            )],
            zones: if pour {
                // Kept though no GND pad joins it.
                vec![Zone {
                    keep_islands: true,
                    ..Zone::new("GND", CopperLayer::Top)
                }]
            } else {
                Vec::new()
            },
            teardrops,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let one = Footprint {
        name: "ONE".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.2, 1.2),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("ONE".to_string(), one)]))
}

fn drops(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<teardrop::Teardrop> {
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_ref().unwrap();
    let limits = NetLimits::new(drawing, &Netlist::new(drawing), board);
    teardrop::for_board(board, &BoardCopper::new(drawing, footprints), &limits)
}

fn top_copper(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> String {
    manufacturing(drawing, footprints, "t")
        .unwrap()
        .files
        .into_iter()
        .find(|(n, _)| n == "t-F_Cu.gbr")
        .unwrap()
        .1
}

#[test]
fn each_end_of_the_track_takes_a_teardrop_in_the_gerbers() {
    let (off, footprints) = board(false, false);
    assert!(drops(&off, &footprints).is_empty());
    let (on, _) = board(true, false);
    let found = drops(&on, &footprints);
    assert_eq!(found.len(), 2);
    let regions = |g: &str| g.matches("G36*").count();
    assert_eq!(
        regions(&top_copper(&on, &footprints)),
        regions(&top_copper(&off, &footprints)) + 2
    );
}

#[test]
fn a_sharp_wedge_is_filled_in_the_gerbers_with_teardrops_off() {
    let (plain, footprints) = board(false, false);
    // Past the top edge of the pad at (20, 25), so sharp on both its sides.
    let mut past = plain.clone();
    let page = past.board_page_index().unwrap();
    past.pages[page].board.as_mut().unwrap().tracks[0].points = vec![
        Pt::new(18.0, 27.55),
        Pt::new(20.0, 25.55),
        Pt::new(22.0, 27.55),
    ];
    let found = drops(&past, &footprints);
    assert!(!found.is_empty());
    let regions = |g: &str| g.matches("G36*").count();
    assert_eq!(
        regions(&top_copper(&past, &footprints)),
        regions(&top_copper(&plain, &footprints)) + found.len()
    );
}

#[test]
fn a_pour_keeps_its_gap_from_teardrops() {
    let (drawing, footprints) = board(true, true);
    let found = drops(&drawing, &footprints);
    assert_eq!(found.len(), 2);
    let fills = ecad_core::pour::fill_board(&drawing, &footprints);
    assert_eq!(fills.len(), 1);
    assert!(!fills[0].shapes.is_empty());
    let gap = Board::default().clearance;
    let mut nearest = f64::MAX;
    for contour in fills[0].shapes.iter().flatten() {
        for p in contour {
            for drop in &found {
                let n = drop.outline.len();
                for i in 0..n {
                    let d = Geometry::distance_to_segment(
                        *p,
                        drop.outline[i],
                        drop.outline[(i + 1) % n],
                    );
                    nearest = nearest.min(d);
                }
            }
        }
    }
    assert!(
        nearest >= gap - 0.01,
        "the pour comes {nearest} from a teardrop"
    );
}
