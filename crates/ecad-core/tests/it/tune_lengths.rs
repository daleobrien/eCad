//! Meanders on a real drawing: U1 and J1 joined by DP (pins 1) and DM
//! (pins 2), each routed by a track, DM's with a dog-leg that makes it
//! longer. **Match lengths** brings DP up to DM, and **Lengthen** brings a
//! net up to its shortest without passing its longest; Design Check is
//! happy after.

use std::collections::HashMap;

use ecad_core::footprint::{Footprint, Pad};
use ecad_core::lengths;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::net_props::NetProps;
use ecad_core::tune;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track};
use uuid::Uuid;

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(prefix: &str, pins: Vec<Primitive>) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        footprint: "TWO".into(),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

fn placement(part: &Part, at: Pt) -> BoardPlacement {
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "TWO".into(),
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    }
}

fn named_wire(name: &str, a: Pt, b: Pt) -> Vec<Part> {
    let wire = Primitive::new(PrimitiveKind::Wire, vec![a, b]);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![a]);
    label.text = name.into();
    vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
}

/// DP straight from (10, 20) to (40, 20); DM from (10, 30) to (40, 30)
/// with a dog-leg 2 mm up and back.
fn board() -> (Drawing, HashMap<String, Footprint>) {
    let u1 = part(
        "U",
        vec![pin(1, Pt::new(0.0, 0.0)), pin(2, Pt::new(0.0, -20.0))],
    );
    let j1 = part(
        "J",
        vec![pin(1, Pt::new(100.0, 0.0)), pin(2, Pt::new(100.0, -20.0))],
    );
    let placements = vec![
        placement(&u1, Pt::new(10.0, 20.0)),
        placement(&j1, Pt::new(40.0, 20.0)),
    ];
    let mut parts = vec![u1, j1];
    parts.extend(named_wire("DP", Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)));
    parts.extend(named_wire("DM", Pt::new(0.0, -20.0), Pt::new(100.0, -20.0)));
    let tracks = vec![
        Track::new(
            CopperLayer::Top,
            0.25,
            vec![Pt::new(10.0, 20.0), Pt::new(40.0, 20.0)],
        ),
        Track::new(
            CopperLayer::Top,
            0.25,
            vec![
                Pt::new(10.0, 30.0),
                Pt::new(20.0, 30.0),
                Pt::new(20.0, 32.0),
                Pt::new(22.0, 32.0),
                Pt::new(22.0, 30.0),
                Pt::new(40.0, 30.0),
            ],
        ),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            tracks,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing.set_net_props(
        "DP",
        NetProps {
            pair_with: Some("DM".into()),
            ..NetProps::default()
        },
    );
    let pad = |number: i32, y: f64| Pad {
        number,
        center: Pt::new(0.0, y),
        size: Size::new(0.6, 0.6),
        ..Pad::default()
    };
    let two = Footprint {
        name: "TWO".into(),
        pads: vec![pad(1, 0.0), pad(2, 10.0)],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("TWO".to_string(), two)]))
}

fn measured(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<lengths::NetLength> {
    let netlist = Netlist::new(drawing);
    lengths::lengths(drawing, &netlist, &BoardCopper::new(drawing, footprints))
}

fn length_of(found: &[lengths::NetLength], name: &str) -> f64 {
    found.iter().find(|n| n.name == name).unwrap().routed
}

fn index_of(drawing: &Drawing, name: &str) -> usize {
    Netlist::new(drawing)
        .nets
        .iter()
        .position(|n| n.name == name)
        .unwrap()
}

#[test]
fn matching_a_pair_brings_the_shorter_up_to_the_other() {
    let (mut drawing, footprints) = board();
    let before = measured(&drawing, &footprints);
    assert!((length_of(&before, "DP") - 30.0).abs() < 1e-9);
    assert!((length_of(&before, "DM") - 34.0).abs() < 1e-9);
    assert!(!lengths::problems(&before).is_empty());

    let pair = (index_of(&drawing, "DP"), index_of(&drawing, "DM"));
    let done = tune::tune_pair(&drawing, &footprints, pair).unwrap();
    assert_eq!(done.net, "DP");
    assert!((done.added - 4.0).abs() < 1e-6, "{}", done.added);
    assert!(tune::apply(&mut drawing, &done.tuned));

    let after = measured(&drawing, &footprints);
    assert!((length_of(&after, "DP") - 34.0).abs() < 1e-6);
    assert!(lengths::problems(&after).is_empty());
    // Matched: nothing more to do.
    assert!(tune::tune_pair(&drawing, &footprints, pair).is_none());
}

#[test]
fn lengthening_a_net_stops_at_its_longest() {
    let (mut drawing, footprints) = board();
    drawing.set_net_props(
        "DP",
        NetProps {
            min_length: Some(36.0),
            length: Some(33.0),
            ..NetProps::default()
        },
    );
    let dp = index_of(&drawing, "DP");
    let done = tune::tune_net(&drawing, &footprints, dp).unwrap();
    // Short by 6, but only 3 to its longest.
    assert!((done.short_by - 3.0).abs() < 1e-9, "{}", done.short_by);
    assert!((done.added - 3.0).abs() < 1e-6, "{}", done.added);
    tune::apply(&mut drawing, &done.tuned);
    let after = measured(&drawing, &footprints);
    let dp_len = after.iter().find(|n| n.name == "DP").unwrap();
    assert!(!dp_len.too_long());

    // With room to spare it reaches its shortest.
    drawing.set_net_props(
        "DP",
        NetProps {
            min_length: Some(36.0),
            ..NetProps::default()
        },
    );
    let done = tune::tune_net(&drawing, &footprints, dp).unwrap();
    tune::apply(&mut drawing, &done.tuned);
    let after = measured(&drawing, &footprints);
    let dp_len = after.iter().find(|n| n.name == "DP").unwrap();
    assert!((dp_len.routed - 36.0).abs() < 1e-6, "{}", dp_len.routed);
    assert!(!dp_len.too_short());
    assert!(tune::tune_net(&drawing, &footprints, dp).is_none());
}
