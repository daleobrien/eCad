//! Return paths on a two-layer board: U1 pin 1 to J1 pin 1 by a top track
//! along y = 25, over a bottom plane. With one GND pour under all of it
//! there's no warning; split into GND and +3V3 halves, a High-speed net
//! gets one where it crosses, a plain signal doesn't; with the plane
//! under half the track, it runs off the plane's edge.

use std::collections::HashMap;

use ecad_core::checks::{self, Rule};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::net_props::NetProps;
use ecad_core::pour::fill_board;
use ecad_core::{Board, BoardPlacement, CopperLayer, Pt, Track, Zone};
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
        footprint: "SMD".into(),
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

fn rect(x0: f64, x1: f64) -> Vec<Pt> {
    vec![
        Pt::new(x0, 0.0),
        Pt::new(x1, 0.0),
        Pt::new(x1, 50.0),
        Pt::new(x0, 50.0),
    ]
}

fn pour(net: &str, x0: f64, x1: f64) -> Zone {
    Zone {
        outline: rect(x0, x1),
        keep_islands: true,
        ..Zone::new(net, CopperLayer::Bottom)
    }
}

/// The board with `zones` on the bottom, and the net called CLK of class
/// `class`.
fn board(zones: Vec<Zone>, class: Option<&str>) -> (Drawing, HashMap<String, Footprint>) {
    let u1 = part("U", vec![pin(1, Pt::new(0.0, 0.0))]);
    let j1 = part("J", vec![pin(1, Pt::new(100.0, 0.0))]);
    let placement = |part: &Part, at: Pt| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "SMD".into(),
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    };
    let placements = vec![
        placement(&u1, Pt::new(10.0, 25.0)),
        placement(&j1, Pt::new(70.0, 25.0)),
    ];
    let mut parts = vec![u1, j1];
    parts.extend(named("SIG", Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)));
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            outline: rect(0.0, 80.0),
            placements,
            layer_count: 2,
            tracks: vec![Track::new(
                CopperLayer::Top,
                0.25,
                vec![Pt::new(10.0, 25.0), Pt::new(70.0, 25.0)],
            )],
            zones,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    if let Some(class) = class {
        drawing.set_net_props(
            "SIG",
            NetProps {
                class: Some(class.into()),
                ..NetProps::default()
            },
        );
    }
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
    (drawing, HashMap::from([("SMD".to_string(), smd)]))
}

/// Design Check's return-path warnings: message and where.
fn warnings(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(String, Pt)> {
    let fills = fill_board(drawing, footprints);
    checks::run(drawing, footprints, Some(&fills))
        .open
        .into_iter()
        .filter(|issue| issue.rule == Rule::ReturnPath)
        .map(|issue| {
            assert!(!issue.is_error());
            let checks::Place::Board { at, .. } = issue.place else {
                panic!("not on the board");
            };
            (issue.message, at)
        })
        .collect()
}

#[test]
fn a_whole_plane_beneath_is_a_good_return_path() {
    let (drawing, footprints) = board(vec![pour("GND", 0.0, 80.0)], Some("High-speed"));
    assert!(warnings(&drawing, &footprints).is_empty());
}

#[test]
fn a_fast_track_over_a_split_is_warned_of_where_it_crosses() {
    let split = || vec![pour("GND", 0.0, 40.0), pour("+3V3", 40.0, 80.0)];
    let (drawing, footprints) = board(split(), Some("High-speed"));
    let found = warnings(&drawing, &footprints);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].0,
        "SIG crosses a split in the plane on Bottom beneath it"
    );
    assert!((found[0].1.x - 40.0).abs() < 0.5, "{:?}", found[0].1);
    assert!((found[0].1.y - 25.0).abs() < 1e-6);
    // A clock too.
    let (drawing, footprints) = board(split(), Some("Clock"));
    assert_eq!(warnings(&drawing, &footprints).len(), 1);
    // A plain signal isn't fast enough to matter.
    let (drawing, footprints) = board(split(), None);
    assert!(warnings(&drawing, &footprints).is_empty());
}

#[test]
fn a_fast_track_running_off_the_plane_is_warned_of() {
    let (drawing, footprints) = board(vec![pour("GND", 0.0, 40.0)], Some("High-speed"));
    let found = warnings(&drawing, &footprints);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].0.contains("runs off the edge of the plane"));
    assert!((found[0].1.x - 40.0).abs() < 0.5, "{:?}", found[0].1);
}
