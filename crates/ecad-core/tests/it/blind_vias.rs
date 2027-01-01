//! A blind via on a four-layer board: U1 pin 1's pad on top, a top track
//! from it to a via that goes down to the first inner layer, and an inner
//! track on from there to J1 pin 1's through-hole pad. A bottom track of
//! another net passes right under the via. The via joins the top and the
//! inner track, not the bottom one; nothing's too close (it isn't on the
//! bottom); it's flashed on the layers it spans only and drilled from a
//! file of its own; Design Check flags it once the board has two layers.

use std::collections::HashMap;

use ecad_core::footprint::{Footprint, Pad};
use ecad_core::gerber::manufacturing;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::rules::NetLimits;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track, Via};
use uuid::Uuid;

const VIA_AT: Pt = Pt { x: 30.0, y: 25.0 };

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(prefix: &str, footprint: &str, pins: Vec<Primitive>) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

fn named(name: &str, a: Pt, b: Pt) -> Vec<Part> {
    let wire = Primitive::new(PrimitiveKind::Wire, vec![a, b]);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![a]);
    label.text = name.into();
    vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
}

fn board(layer_count: u32) -> (Drawing, HashMap<String, Footprint>) {
    let u1 = part("U", "SMD", vec![pin(1, Pt::new(0.0, 0.0))]);
    let j1 = part("J", "THT", vec![pin(1, Pt::new(100.0, 0.0))]);
    let placement = |part: &Part, footprint: &str, at: Pt| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: footprint.into(),
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    };
    let placements = vec![
        placement(&u1, "SMD", Pt::new(20.0, 25.0)),
        placement(&j1, "THT", Pt::new(40.0, 25.0)),
    ];
    let mut parts = vec![u1, j1];
    parts.extend(named("DP", Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)));
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            layer_count,
            tracks: vec![
                Track::new(CopperLayer::Top, 0.25, vec![Pt::new(20.0, 25.0), VIA_AT]),
                Track::new(
                    CopperLayer::Inner(1),
                    0.25,
                    vec![VIA_AT, Pt::new(40.0, 25.0)],
                ),
                // Of no net, under the via.
                Track::new(
                    CopperLayer::Bottom,
                    0.25,
                    vec![Pt::new(30.0, 15.0), Pt::new(30.0, 35.0)],
                ),
            ],
            vias: vec![Via {
                id: Uuid::new_v4(),
                at: VIA_AT,
                diameter: 0.6,
                drill: 0.3,
                span: Some([CopperLayer::Top, CopperLayer::Inner(1)]),
                net: None,
            }],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let smd = Footprint {
        name: "SMD".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.0, 1.0),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    let tht = Footprint {
        name: "THT".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.6, 1.6),
            drill: Some(0.8),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (
        drawing,
        HashMap::from([("SMD".to_string(), smd), ("THT".to_string(), tht)]),
    )
}

fn problems(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_ref().unwrap();
    let netlist = Netlist::new(drawing);
    let limits = NetLimits::new(drawing, &netlist, board);
    let mut found: Vec<String> = BoardCopper::new(drawing, footprints)
        .problems(board, &limits, |n| netlist.nets[n].name.clone())
        .into_iter()
        .map(|p| p.message)
        .collect();
    found.extend(board.via_problems().into_iter().map(|p| p.message));
    found
}

fn file(drawing: &Drawing, footprints: &HashMap<String, Footprint>, name: &str) -> Option<String> {
    manufacturing(drawing, footprints, "t")
        .unwrap()
        .files
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, text)| text)
}

#[test]
fn a_blind_via_joins_only_the_layers_it_spans() {
    let (drawing, footprints) = board(4);
    let copper = BoardCopper::new(&drawing, &footprints);
    let base = copper.track_base();
    let via = base + copper.tracks.len();
    let group = |i: usize| copper.group[i];
    // Top track, via and inner track in one piece, with both pads.
    assert_eq!(group(base), group(via));
    assert_eq!(group(base + 1), group(via));
    assert_eq!(group(0), group(1));
    assert_eq!(group(0), group(via));
    // The bottom track under it isn't joined.
    assert_ne!(group(base + 2), group(via));
    // Nor too close: the via isn't on the bottom.
    let found = problems(&drawing, &footprints);
    assert!(
        !found.iter().any(|m| m.starts_with("Too close")),
        "{found:?}"
    );
}

#[test]
fn a_blind_via_is_flashed_and_drilled_on_its_span_only() {
    let (drawing, footprints) = board(4);
    let flashes = |name: &str| {
        let g = file(&drawing, &footprints, name).unwrap();
        g.lines()
            .any(|l| l.starts_with("X30000000Y25000000") && l.ends_with("D03*"))
    };
    assert!(flashes("t-F_Cu.gbr"));
    assert!(flashes("t-In1_Cu.gbr"));
    assert!(!flashes("t-In2_Cu.gbr"));
    assert!(!flashes("t-B_Cu.gbr"));
    // Its own drill file, layers 1 to 2; not in the through holes.
    let span = file(&drawing, &footprints, "t-L1-L2.drl").unwrap();
    assert!(span.contains("X30.000Y25.000"), "{span}");
    let through = file(&drawing, &footprints, "t.drl").unwrap();
    assert!(!through.contains("X30.000Y25.000"), "{through}");
    assert!(through.contains("X40.000Y25.000"), "{through}");
}

#[test]
fn a_blind_via_on_a_two_layer_board_is_flagged() {
    let (drawing, footprints) = board(4);
    assert!(!problems(&drawing, &footprints)
        .iter()
        .any(|m| m.starts_with("A via joins")));
    let (drawing, footprints) = board(2);
    assert!(problems(&drawing, &footprints)
        .iter()
        .any(|m| m.starts_with("A via joins layers this 2-layer board")));
}
