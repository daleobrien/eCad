//! Pin and gate swaps on a real drawing: R1's pin 1 wired to J1's pin 1
//! and pin 2 to pin 2, but J1's pads placed the other way up, so the two
//! connections cross on the board. Swapping R1's ends uncrosses them; the
//! schematic's pins are renumbered and noted until reviewed.

use std::collections::HashMap;

use ecad_core::connections::Connections;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size, Unit};
use ecad_core::swaps::{self, Swap};
use ecad_core::units::group_id;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Pt, Track};
use uuid::Uuid;

fn pin(number: i32, name: &str, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.text = name.into();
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

fn wire(a: Pt, b: Pt) -> Part {
    Part::new(vec![Primitive::new(PrimitiveKind::Wire, vec![a, b])], None)
}

fn footprint(name: &str, pads: &[(i32, f64)]) -> (String, Footprint) {
    let pads = pads
        .iter()
        .map(|&(number, y)| Pad {
            number,
            center: Pt::new(0.0, y),
            size: Size::new(0.8, 0.8),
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

/// The crossed board, R1's id and the footprints.
fn crossed(j1_sets: Vec<Vec<i32>>) -> (Drawing, HashMap<String, Footprint>, Uuid) {
    let r1 = part(
        "R",
        "DOWN",
        vec![
            pin(1, "", Pt::new(0.0, 0.0)),
            pin(2, "", Pt::new(0.0, 40.0)),
        ],
    );
    let mut j1 = part(
        "J",
        "UP",
        vec![
            pin(1, "", Pt::new(100.0, 0.0)),
            pin(2, "", Pt::new(100.0, 40.0)),
        ],
    );
    j1.info.as_mut().unwrap().swaps = j1_sets;
    let r1_id = r1.id;
    let placements = vec![
        placement(&r1, "DOWN", Pt::new(10.0, 10.0)),
        placement(&j1, "UP", Pt::new(30.0, 10.0)),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![
        r1,
        j1,
        wire(Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)),
        wire(Pt::new(0.0, 40.0), Pt::new(100.0, 40.0)),
    ];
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
    let footprints = HashMap::from([
        footprint("DOWN", &[(1, -1.0), (2, 1.0)]),
        footprint("UP", &[(1, 1.0), (2, -1.0)]),
    ]);
    (drawing, footprints, r1_id)
}

fn crossings(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> usize {
    Connections::new(&BoardCopper::new(drawing, footprints))
        .routability()
        .crossings
}

#[test]
fn swapping_a_resistors_ends_uncrosses_its_connections() {
    let (mut drawing, footprints, r1) = crossed(Vec::new());
    assert_eq!(crossings(&drawing, &footprints), 1);
    let copper = BoardCopper::new(&drawing, &footprints);
    let found = swaps::suggest(&drawing, &copper);
    // J1 has no swappable pins of its own; R1's ends trade anyway.
    assert_eq!(found.len(), 1, "{found:?}");
    let suggestion = &found[0];
    assert_eq!(
        suggestion.swap,
        Swap::Pins {
            group: r1,
            a: 1,
            b: 2
        }
    );
    assert_eq!(suggestion.text, "R1: swap pins 1 and 2");
    assert_eq!(
        (suggestion.before.crossings, suggestion.after.crossings),
        (1, 0)
    );
    assert_eq!(suggestion.gain(), "1 fewer crossing, 0.2 mm shorter");

    assert!(swaps::apply(&mut drawing, &suggestion.swap));
    // The pin at the top of the sheet is now pin 2; the wiring stays put.
    let part = &drawing.pages[0].parts[0];
    let top = part.items.iter().find(|i| i.points[0].y == 0.0).unwrap();
    assert_eq!(top.number, 2);
    assert_eq!(crossings(&drawing, &footprints), 0);
    assert!(swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints)).is_empty());

    // Noted until reviewed.
    assert_eq!(drawing.swapped.len(), 1);
    assert_eq!(drawing.swapped[0].text, "R1: pins 1 and 2 swapped");
    let shown = swaps::shown(&drawing);
    assert_eq!(shown[&r1].as_ref().unwrap().len(), 2);
    assert!(swaps::reviewed(&mut drawing, Some(0)));
    assert!(drawing.swapped.is_empty());
}

#[test]
fn a_parts_own_swappable_pins_are_suggested_too() {
    let (drawing, footprints, _) = crossed(vec![vec![1, 2]]);
    let found = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    let texts: Vec<&str> = found.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(texts.contains(&"J1: swap pins 1 and 2"));
}

#[test]
fn a_pad_with_a_track_on_it_stays_put() {
    let (mut drawing, footprints, _) = crossed(Vec::new());
    let board = drawing.pages[1].board.as_mut().unwrap();
    // A stub on R1's pin 1 pad.
    board.tracks.push(Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(10.0, 9.0), Pt::new(12.0, 9.0)],
    ));
    let found = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn gates_with_the_same_pins_trade_places() {
    let group = Uuid::new_v4();
    let unit = |number: u8, pins: Vec<Primitive>| {
        let mut part = part("U", "SO8", pins);
        part.unit = Some(Unit {
            group,
            number,
            count: 2,
            ..Unit::default()
        });
        part
    };
    let a = unit(
        1,
        vec![
            pin(1, "IN", Pt::new(0.0, 0.0)),
            pin(2, "OUT", Pt::new(20.0, 0.0)),
        ],
    );
    let b = unit(
        2,
        vec![
            pin(3, "IN", Pt::new(0.0, 50.0)),
            pin(4, "OUT", Pt::new(20.0, 50.0)),
        ],
    );
    assert_eq!(swaps::gate_pairs(&a, &b), Some(vec![(1, 3), (2, 4)]));
    let (a_id, b_id) = (a.id, b.id);
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![a, b];
    let swap = Swap::Gates { a: a_id, b: b_id };
    assert_eq!(swaps::describe(&drawing, &swap), "Swap gates U1A and U1B");
    assert!(swaps::apply(&mut drawing, &swap));
    let parts = &drawing.pages[0].parts;
    // A's place now holds unit B, with B's pin numbers.
    assert_eq!(parts[0].unit.as_ref().unwrap().number, 2);
    let numbers: Vec<i32> = parts[0].items.iter().map(|i| i.number).collect();
    assert_eq!(numbers, [3, 4]);
    assert_eq!(parts[1].unit.as_ref().unwrap().number, 1);
    assert_eq!(group_id(&parts[0]), group);
    assert_eq!(drawing.swapped[0].text, "Gates U1A and U1B swapped");
    assert!(swaps::shown(&drawing)[&a_id].is_none());
}

#[test]
fn swappable_pins_read_and_write_as_text() {
    assert_eq!(
        swaps::parse_sets("1 2; 5,6, 7 ; 10-12; 9"),
        Some(vec![vec![1, 2], vec![5, 6, 7], vec![10, 11, 12]])
    );
    assert_eq!(swaps::parse_sets("1 x"), None);
    assert_eq!(swaps::parse_sets(""), Some(vec![]));
    assert_eq!(
        swaps::format_sets(&[vec![1, 2], vec![5, 6, 7]]),
        "1 2; 5 6 7"
    );
}

#[test]
fn a_swap_stays_when_the_part_is_redrawn_from_the_library() {
    let pins = |numbers: [(i32, &str); 2]| -> Vec<Primitive> {
        vec![
            pin(numbers[0].0, numbers[0].1, Pt::new(0.0, 0.0)),
            pin(numbers[1].0, numbers[1].1, Pt::new(0.0, 40.0)),
        ]
    };
    // Swapped on the sheet: the top pin is 2.
    let old = pins([(2, "B"), (1, "A")]);
    // The library draws 1 at the top, and has renamed 2.
    let mut new = pins([(1, "A"), (2, "B2")]);
    swaps::keep_swaps(&old, &mut new);
    let kept: Vec<(i32, &str)> = new.iter().map(|i| (i.number, i.text.as_str())).collect();
    assert_eq!(kept, [(2, "B2"), (1, "A")]);
    // A pin moved in the library: drawn as the library has it.
    let mut moved = pins([(1, "A"), (2, "B")]);
    moved[1].points[0] = Pt::new(0.0, 50.0);
    swaps::keep_swaps(&old, &mut moved);
    assert_eq!(moved[0].number, 1);
}
