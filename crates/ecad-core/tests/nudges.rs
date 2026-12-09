//! Placement nudges on small boards: two parts whose connections cross,
//! uncrossed by turning one; a lone connection shortened by moving a part
//! towards the other, but not into a third part or a track.

use std::collections::HashMap;

use ecad_core::connections::Connections;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::nudges;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Pt, Track};
use uuid::Uuid;

fn part(prefix: &str, footprint: &str, pins: &[(i32, Pt)]) -> Part {
    let pins = pins
        .iter()
        .map(|&(number, at)| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
            pin.number = number;
            pin.radius = 10.0;
            pin
        })
        .collect();
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

fn wire(a: Pt, b: Pt) -> Part {
    Part::new(vec![Primitive::new(PrimitiveKind::Wire, vec![a, b])], None)
}

fn footprint(name: &str, pads: &[(i32, Pt, f64)]) -> (String, Footprint) {
    let pads = pads
        .iter()
        .map(|&(number, center, size)| Pad {
            number,
            center,
            size: Size::new(size, size),
            ..Pad::default()
        })
        .collect();
    (
        name.to_string(),
        Footprint {
            name: name.into(),
            pads,
            ..Footprint::default()
        },
    )
}

fn placement(part: &Part, footprint: &str, at: Pt) -> BoardPlacement {
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: footprint.into(),
        offset: at,
        ..BoardPlacement::default()
    }
}

/// A drawing of `parts` and `wires` on a 40 × 20 mm board with
/// `placements`.
fn drawing(parts: Vec<Part>, placements: Vec<BoardPlacement>) -> Drawing {
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(40.0, 0.0),
                Pt::new(40.0, 20.0),
                Pt::new(0.0, 20.0),
            ],
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing
}

fn board(drawing: &Drawing) -> &Board {
    drawing.pages[1].board.as_ref().unwrap()
}

fn suggest(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<nudges::Nudge> {
    nudges::suggest(
        board(drawing),
        &BoardCopper::new(drawing, footprints),
        footprints,
    )
}

/// R1's pins 1 and 2 wired to J1's, J1's pads the other way up: the two
/// connections cross.
fn crossed() -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part(
        "R",
        "DOWN",
        &[(1, Pt::new(0.0, 0.0)), (2, Pt::new(0.0, 40.0))],
    );
    let j1 = part(
        "J",
        "UP",
        &[(1, Pt::new(100.0, 0.0)), (2, Pt::new(100.0, 40.0))],
    );
    let placements = vec![
        placement(&r1, "DOWN", Pt::new(10.0, 10.0)),
        placement(&j1, "UP", Pt::new(30.0, 10.0)),
    ];
    let parts = vec![
        r1,
        j1,
        wire(Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)),
        wire(Pt::new(0.0, 40.0), Pt::new(100.0, 40.0)),
    ];
    let footprints = HashMap::from([
        footprint(
            "DOWN",
            &[(1, Pt::new(0.0, -1.0), 0.8), (2, Pt::new(0.0, 1.0), 0.8)],
        ),
        footprint(
            "UP",
            &[(1, Pt::new(0.0, 1.0), 0.8), (2, Pt::new(0.0, -1.0), 0.8)],
        ),
    ]);
    (drawing(parts, placements), footprints)
}

fn crossings(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> usize {
    Connections::new(&BoardCopper::new(drawing, footprints))
        .routability()
        .crossings
}

#[test]
fn turning_a_part_uncrosses_its_connections() {
    let (mut drawing, footprints) = crossed();
    assert_eq!(crossings(&drawing, &footprints), 1);
    let found = suggest(&drawing, &footprints);
    // Either part turned half round uncrosses them.
    assert_eq!(found.len(), 2, "{found:?}");
    for nudge in &found {
        assert_eq!((nudge.before.crossings, nudge.after.crossings), (1, 0));
        assert!(nudge.text.starts_with("Turn "), "{}", nudge.text);
    }
    let r1 = found.iter().find(|n| n.text.contains("R1")).unwrap();
    assert_eq!(r1.text, "Turn R1 180°");
    assert_eq!(r1.lines.len(), 2);
    let board = drawing.pages[1].board.as_mut().unwrap();
    assert!(nudges::apply(board, r1));
    assert!(!nudges::apply(board, r1));
    assert_eq!(crossings(&drawing, &footprints), 0);
}

/// R1 (one pad) wired to J1 20 mm to its right, and maybe a third part in
/// the way.
fn apart(blocker: bool) -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part("R", "ONE", &[(1, Pt::new(0.0, 0.0))]);
    let j1 = part("J", "ONE", &[(1, Pt::new(100.0, 0.0))]);
    let mut placements = vec![
        placement(&r1, "ONE", Pt::new(10.0, 10.0)),
        placement(&j1, "ONE", Pt::new(30.0, 10.0)),
    ];
    let mut parts = vec![r1, j1, wire(Pt::new(0.0, 0.0), Pt::new(100.0, 0.0))];
    if blocker {
        // A big unconnected part just right of R1, from x 11 to 17.
        let c1 = part("C", "BIG", &[(1, Pt::new(0.0, 80.0))]);
        placements.push(placement(&c1, "BIG", Pt::new(14.0, 10.0)));
        parts.push(c1);
    }
    let footprints = HashMap::from([
        footprint("ONE", &[(1, Pt::ORIGIN, 1.0)]),
        footprint("BIG", &[(1, Pt::ORIGIN, 6.0)]),
    ]);
    (drawing(parts, placements), footprints)
}

#[test]
fn moving_a_part_shortens_its_connection() {
    let (drawing, footprints) = apart(false);
    let found = suggest(&drawing, &footprints);
    let r1 = found.iter().find(|n| n.text.contains("R1")).unwrap();
    assert_eq!(r1.text, "Move R1 2 mm right");
    assert!((r1.before.length - r1.after.length - 2.0).abs() < 1e-6);
    assert_eq!(r1.gain(), "2.0 mm shorter");
}

#[test]
fn a_nudge_keeps_clear_of_other_parts() {
    let (drawing, footprints) = apart(true);
    let found = suggest(&drawing, &footprints);
    // Moving right runs into C1: R1 isn't moved there.
    for nudge in found.iter().filter(|n| n.text.contains("R1")) {
        assert!(nudge.placement.offset.x <= 10.0, "{}", nudge.text);
    }
}

#[test]
fn a_part_with_a_track_on_it_isnt_nudged() {
    let (mut drawing, footprints) = apart(false);
    let board = drawing.pages[1].board.as_mut().unwrap();
    board.tracks.push(Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(10.0, 10.0), Pt::new(12.0, 10.0)],
    ));
    let found = suggest(&drawing, &footprints);
    assert!(!found.iter().any(|n| n.text.contains("R1")), "{found:?}");
    // J1 isn't routed: moving it left is no clash with the track's net.
    assert!(found.iter().any(|n| n.text.contains("J1")));
}

#[test]
fn a_nudge_stays_on_the_board() {
    let (mut drawing, footprints) = apart(false);
    // J1 on the right edge, R1 beyond it: moving J1 right would leave the
    // board.
    let board = drawing.pages[1].board.as_mut().unwrap();
    board.placements[1].offset = Pt::new(39.0, 10.0);
    board.placements[0].offset = Pt::new(39.0, 30.0);
    let found = suggest(&drawing, &footprints);
    for nudge in found.iter().filter(|n| n.text.contains("J1")) {
        assert!(nudge.placement.offset.x <= 39.0, "{}", nudge.text);
    }
}

#[test]
fn a_locked_part_isnt_nudged() {
    let (mut drawing, footprints) = apart(false);
    drawing.pages[1].board.as_mut().unwrap().placements[0].locked = true;
    let found = suggest(&drawing, &footprints);
    assert!(!found.iter().any(|n| n.text.contains("R1")), "{found:?}");
    // J1 isn't locked: it's moved towards R1 instead.
    assert!(
        found.iter().any(|n| n.text == "Move J1 2 mm left"),
        "{found:?}"
    );
}
