//! A differential pair sketched across: U1 and J1 joined by DP (pins 1)
//! and DM (pins 2), DP pairing with DM, a hole in the way between them. **Sketch** routes the two as one,
//! the partner kept beside the first at the pair's gap, and stops when
//! told to.

use std::collections::HashMap;

use ecad_core::connections::{Connections, End};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::geometry::Geometry;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::net_props::NetProps;
use ecad_core::suggest::sketch_each;
use ecad_core::suggest::Suggestion;
use ecad_core::{Board, BoardCopper, BoardPlacement, Pt};
use uuid::Uuid;

/// The pair's own gap, millimetres.
const GAP: f64 = 0.3;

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
    let footprint = part.info.as_ref().unwrap().footprint.clone();
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint,
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    }
}

/// A wire from `a` to `b` named `name` by a label at `a`.
fn named_wire(name: &str, a: Pt, b: Pt) -> Vec<Part> {
    let wire = Primitive::new(PrimitiveKind::Wire, vec![a, b]);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![a]);
    label.text = name.into();
    vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
}

/// The board, its pairs' pads `pitch` apart.
fn board(pitch: f64) -> (Drawing, HashMap<String, Footprint>) {
    let u1 = part(
        "U",
        vec![pin(1, Pt::new(0.0, 0.0)), pin(2, Pt::new(0.0, -20.0))],
    );
    let j1 = part(
        "J",
        vec![pin(1, Pt::new(100.0, 0.0)), pin(2, Pt::new(100.0, -20.0))],
    );
    let mut h1 = part("H", Vec::new());
    h1.info.as_mut().unwrap().footprint = "HOLE".into();
    let placements = vec![
        placement(&u1, Pt::new(10.0, 25.0)),
        placement(&j1, Pt::new(70.0, 25.0)),
        placement(&h1, Pt::new(40.0, 25.6)),
    ];
    let mut parts = vec![u1, j1, h1];
    parts.extend(named_wire("DP", Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)));
    parts.extend(named_wire("DM", Pt::new(0.0, -20.0), Pt::new(100.0, -20.0)));
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing.set_net_props(
        "DP",
        NetProps {
            pair_with: Some("DM".into()),
            pair_gap: Some(GAP),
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
        pads: vec![pad(1, 0.0), pad(2, pitch)],
        ..Footprint::default()
    };
    let hole = Footprint {
        name: "HOLE".into(),
        pads: vec![Pad {
            number: 0,
            center: Pt::ORIGIN,
            size: Size::new(3.0, 3.0),
            drill: Some(3.0),
            unplated: true,
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (
        drawing,
        HashMap::from([("TWO".to_string(), two), ("HOLE".to_string(), hole)]),
    )
}

fn wanted(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(End, End)> {
    Connections::new(&BoardCopper::new(drawing, footprints))
        .list
        .into_iter()
        .map(|c| (c.from, c.to))
        .collect()
}

#[test]
fn a_sketched_pair_is_routed_side_by_side_at_its_gap() {
    for pitch in [1.0, 1.2, 1.21, 1.3, 1.5, 2.0] {
        side_by_side(pitch);
    }
}

fn side_by_side(pitch: f64) {
    let (drawing, footprints) = board(pitch);
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 2);
    // A stroke over the hole.
    let stroke = [
        Pt::new(10.0, 25.6),
        Pt::new(40.0, 35.0),
        Pt::new(70.0, 25.6),
    ];
    let mut got: Vec<Suggestion> = Vec::new();
    sketch_each(&drawing, &footprints, &wanted, &stroke, &mut |s| {
        got.push(s);
        true
    });
    assert_eq!(got.len(), 2);
    let tracks = |s: &Suggestion| s.result.as_ref().unwrap().tracks.clone();
    let (first, second) = (tracks(&got[0]), tracks(&got[1]));
    // Both pass the hole on the stroke's side.
    let top = |ts: &[ecad_core::Track]| {
        ts.iter()
            .flat_map(|t| t.points.iter())
            .map(|p| p.y)
            .fold(f64::MIN, f64::max)
    };
    assert!(
        top(&first) > 27.1 && top(&second) > 27.1,
        "{} {}",
        top(&first),
        top(&second)
    );
    // Side by side: every corner of the second near the first, and no
    // nearer than the pair's gap.
    let nearest = |p: Pt| {
        first
            .iter()
            .flat_map(|t| t.segments())
            .map(|(a, b)| Geometry::distance_to_segment(p, a, b))
            .fold(f64::MAX, f64::min)
    };
    let width = first[0].width;
    for p in second.iter().flat_map(|t| t.points.iter()) {
        let d = nearest(*p);
        // Its ends are the pads, a pad pitch off. With them 1.2 mm apart or
        // nearer it can't leave one at 45° clear of the first's pad, and
        // goes level past that, 3.12 mm off by where it bends.
        let most = if pitch > 1.2 { pitch + 1e-6 } else { 3.2 };
        assert!(d < most, "{p:?} is {d} from the first, pads {pitch} apart");
        assert!(d >= width + GAP - 1e-4, "{p:?} is {d} from the first");
    }
}

#[test]
fn sketching_a_pair_stops_when_told() {
    let (drawing, footprints) = board(1.2);
    let wanted = wanted(&drawing, &footprints);
    let stroke = [Pt::new(10.0, 25.6), Pt::new(70.0, 25.6)];
    let mut seen = 0;
    sketch_each(&drawing, &footprints, &wanted, &stroke, &mut |_| {
        seen += 1;
        false
    });
    assert_eq!(seen, 1);
}
