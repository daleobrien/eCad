//! Pin and gate swaps on a real drawing: R1's pin 1 wired to J1's pin 1
//! and pin 2 to pin 2, but J1's pads placed the other way up, so the two
//! connections cross on the board. Swapping R1's ends uncrosses them; the
//! schematic's pins are renumbered and noted until reviewed. Improve
//! (`suggest::improve`), which makes swaps and routes them, is tried on
//! the same boards.

use std::collections::HashMap;

use ecad_core::connections::{Connection, Connections};
use ecad_core::engine::engines;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size, Unit};
use ecad_core::suggest::{
    breed, improve, lay, suggest, swap_all, thorough, Breed, Effort, Improve, Improved, Scope,
    Start, SwapDoing, SwapStage, SwapsJudged, Thorough,
};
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
    assert_eq!(suggestion.gain_short(), "−1 crossing · −0.2 mm");
    assert_eq!(swaps::short(&drawing, &suggestion.swap), "R1 1↔2");

    assert!(swaps::apply(&mut drawing, &suggestion.swap));
    // The pin at the top of the sheet is now pin 2; the wiring stays put.
    let part = &drawing.pages[0].parts[0];
    let top = part.items.iter().find(|i| i.points[0].y == 0.0).unwrap();
    assert_eq!(top.number, 2);
    assert_eq!(crossings(&drawing, &footprints), 0);
    assert!(swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints)).is_empty());

    // Noted until reviewed.
    assert_eq!(drawing.swapped.len(), 1);
    assert_eq!(drawing.swapped[0].text, "R1 1↔2");
    assert_eq!(drawing.swapped[0].pins, [1, 2]);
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
fn a_stub_reaching_no_other_pad_moves_with_its_pad() {
    let (mut drawing, footprints, _) = crossed(Vec::new());
    let board = drawing.pages[1].board.as_mut().unwrap();
    // A stub on R1's pin 1 pad, going nowhere.
    board.tracks.push(Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(10.0, 9.0), Pt::new(12.0, 9.0)],
    ));
    let found = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!found[0].rips(), "{found:?}");
}

#[test]
fn a_routed_pin_swaps_and_its_tracks_go_with_it() {
    let (mut drawing, footprints, _) = crossed(Vec::new());
    let board = drawing.pages[1].board.as_mut().unwrap();
    // R1's pin 1 routed to J1's pin 1, across the way pin 2 goes.
    let track = Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(10.0, 9.0), Pt::new(20.0, 9.0), Pt::new(30.0, 11.0)],
    );
    let id = track.id;
    board.tracks.push(track);
    let copper = BoardCopper::new(&drawing, &footprints);
    assert_eq!(copper.unrouted().len(), 1);
    let found = swaps::suggest(&drawing, &copper);
    assert_eq!(found.len(), 1, "{found:?}");
    let suggestion = &found[0];
    // Scored with R1's pins unrouted, before and after.
    assert_eq!(
        (suggestion.before.crossings, suggestion.after.crossings),
        (1, 0)
    );
    assert_eq!(suggestion.rip_tracks, vec![id]);
    assert_eq!(suggestion.rip_short(), "deletes 1 track");
    // Its key is the same when it's suggested again, and another when it
    // would delete other copper.
    let again = &swaps::suggest(&drawing, &copper)[0];
    assert_eq!(suggestion.key(), again.key());
    let bare = swaps::Suggestion {
        rip_tracks: Vec::new(),
        ..again.clone()
    };
    assert_ne!(bare.key(), again.key());
    let (swap, _) = bare
        .key()
        .split_once('#')
        .map(|(a, b)| (a.to_string(), b.len()))
        .unwrap();
    assert!(again.key().starts_with(&format!("{swap}#")));
    assert!(
        swap.starts_with("pins:") && swap.ends_with(":1-2"),
        "{swap}"
    );

    assert!(swaps::take(&mut drawing, suggestion));
    assert!(drawing.pages[1].board.as_ref().unwrap().tracks.is_empty());
    let copper = BoardCopper::new(&drawing, &footprints);
    assert_eq!(copper.unrouted().len(), 2);
    assert_eq!(crossings(&drawing, &footprints), 0);
    assert!(swaps::suggest(&drawing, &copper).is_empty());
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
    assert_eq!(drawing.swapped[0].text, "U1A↔U1B");
    assert!(drawing.swapped[0].parts.contains(&a_id));
    assert!(drawing.swapped[0].pins.is_empty());
}

#[test]
fn pins_are_put_in_sets_one_by_one_or_together() {
    let mut sets = Vec::new();
    // A new set starts with one pin, and waits for more.
    swaps::put_in_set(&mut sets, &[7], Some(0));
    assert_eq!(sets, vec![vec![7]]);
    swaps::put_in_set(&mut sets, &[5, 6, 7], Some(0));
    assert_eq!(sets, vec![vec![5, 6, 7]]);
    // Into a second set, out of the first.
    swaps::put_in_set(&mut sets, &[6, 9], Some(1));
    assert_eq!(sets, vec![vec![5, 7], vec![6, 9]]);
    assert_eq!(swaps::set_of(&sets, 9), Some(1));
    // Taken out; an emptied set goes.
    swaps::put_in_set(&mut sets, &[5, 7], None);
    assert_eq!(sets, vec![vec![6, 9]]);
    assert_eq!(swaps::set_of(&sets, 5), None);
    // The last pin of a set, moved to a new one.
    let mut sets = vec![vec![1], vec![2, 3]];
    swaps::put_in_set(&mut sets, &[1], Some(2));
    assert_eq!(sets, vec![vec![2, 3], vec![1]]);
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

/// Twins: U1 on top and U2 flipped under it (pads 1 2 / 3 4 in a square,
/// so U1's pin 1 lies on U2's pin 2 and 3 on 4), each switch wired to a
/// U1 pin and the U2 pin under it. SW1 sits by pins 3 and 4 but is wired
/// to U1-1 and U2-2, SW2 the other way, so the two connections cross.
/// `u2_sets`: U2's swappable pins. Returns the drawing, footprints, U1, U2.
fn twins(u2_sets: Vec<Vec<i32>>) -> (Drawing, HashMap<String, Footprint>, Uuid, Uuid) {
    let module = |x: f64| {
        (1..=4)
            .map(|n| pin(n, &format!("D{n}"), Pt::new(x, f64::from(n - 1) * 20.0)))
            .collect::<Vec<_>>()
    };
    let mut u1 = part("U", "MOD", module(100.0));
    let mut u2 = part("U", "MOD", module(200.0));
    u2.info.as_mut().unwrap().index = Some(2);
    u1.info.as_mut().unwrap().swaps = vec![vec![1, 3], vec![2, 4]];
    u2.info.as_mut().unwrap().swaps = u2_sets;
    let sw1 = part("SW", "ONE", vec![pin(1, "", Pt::new(0.0, 0.0))]);
    let mut sw2 = part("SW", "ONE", vec![pin(1, "", Pt::new(0.0, 40.0))]);
    sw2.info.as_mut().unwrap().index = Some(2);
    let path = |points: &[(f64, f64)]| {
        Part::new(
            vec![Primitive::new(
                PrimitiveKind::Wire,
                points.iter().map(|&(x, y)| Pt::new(x, y)).collect(),
            )],
            None,
        )
    };
    let (u1_id, u2_id) = (u1.id, u2.id);
    let mut bottom = placement(&u2, "MOD", Pt::new(20.0, 10.0));
    bottom.side = Some(CopperLayer::Bottom);
    let placements = vec![
        placement(&u1, "MOD", Pt::new(20.0, 10.0)),
        bottom,
        placement(&sw1, "ONE", Pt::new(20.0, 20.0)),
        placement(&sw2, "ONE", Pt::new(20.0, 0.0)),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![
        u1,
        u2,
        sw1,
        sw2,
        // SW1 to U1-1 to U2-2; SW2 to U1-3 to U2-4.
        wire(Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)),
        path(&[(100.0, 0.0), (150.0, 0.0), (150.0, 20.0), (200.0, 20.0)]),
        wire(Pt::new(0.0, 40.0), Pt::new(100.0, 40.0)),
        path(&[(100.0, 40.0), (160.0, 40.0), (160.0, 60.0), (200.0, 60.0)]),
    ];
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, -5.0),
                Pt::new(40.0, -5.0),
                Pt::new(40.0, 25.0),
                Pt::new(0.0, 25.0),
            ],
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let square = |number: i32, x: f64, y: f64| Pad {
        number,
        center: Pt::new(x, y),
        size: Size::new(0.8, 0.8),
        ..Pad::default()
    };
    let footprints = HashMap::from([
        (
            "MOD".to_string(),
            Footprint {
                name: "MOD".into(),
                pads: vec![
                    square(1, -1.0, -1.0),
                    square(2, 1.0, -1.0),
                    square(3, -1.0, 1.0),
                    square(4, 1.0, 1.0),
                ],
                ..Footprint::default()
            },
        ),
        footprint("ONE", &[(1, 0.0)]),
    ]);
    (drawing, footprints, u1_id, u2_id)
}

#[test]
fn twins_are_found_from_pads_lying_on_one_another() {
    let (drawing, footprints, u1, u2) = twins(vec![vec![2, 4], vec![1, 3]]);
    let found = swaps::twins(&drawing, &BoardCopper::new(&drawing, &footprints));
    let (twin, map) = &found[&u1];
    assert_eq!(*twin, u2);
    assert_eq!(map[&1], 2);
    assert_eq!(map[&3], 4);
    assert_eq!(found[&u2].0, u1);
    assert_eq!(found.len(), 2, "the switches have no twins");
}

#[test]
fn a_twins_pins_swap_only_with_the_pins_under_them() {
    let (mut drawing, footprints, u1, u2) = twins(vec![vec![2, 4], vec![1, 3]]);
    assert!(crossings(&drawing, &footprints) >= 1);
    let found = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    // No swap on U1 or U2 alone.
    assert!(
        found.iter().all(|s| matches!(s.swap, Swap::Linked(_))),
        "{found:?}"
    );
    let best = &found[0];
    assert_eq!(best.swap, Swap::Linked(vec![(u1, 1, 3), (u2, 2, 4)]));
    assert_eq!(
        best.text,
        "U1: swap pins 1 (D1) and 3 (D3), U2: swap pins 2 (D2) and 4 (D4)"
    );
    assert!(swaps::apply(&mut drawing, &best.swap));
    assert_eq!(crossings(&drawing, &footprints), 0);
    // Each part's swap noted, with the whole swap's words, reviewed as one;
    // U1's pin under U2's pin still shares its net.
    assert_eq!(drawing.swapped.len(), 2);
    assert_eq!(drawing.swapped[0].text, "U1 1↔3 · U2 2↔4");
    assert_eq!(swaps::review_groups(&drawing), vec![vec![0, 1]]);
    assert_eq!(drawing.swapped[0].parts, [u1]);
    assert_eq!(drawing.swapped[0].pins.len(), 2);
    let copper = BoardCopper::new(&drawing, &footprints);
    let net_of = |part: Uuid, n: i32| {
        copper
            .pads
            .iter()
            .find(|p| p.part == part && p.number == n)
            .unwrap()
            .net
    };
    for (a, b) in [(1, 2), (2, 1), (3, 4), (4, 3)] {
        assert_eq!(net_of(u1, a), net_of(u2, b), "U1-{a} over U2-{b}");
    }
}

#[test]
fn twins_swap_with_vias_joining_them_but_not_without_the_twins_pins() {
    // Vias joining each U1 pad to the U2 pad under it don't hold them.
    let (mut drawing, footprints, _, _) = twins(vec![vec![2, 4], vec![1, 3]]);
    let board = drawing.pages[1].board.as_mut().unwrap();
    for (x, y) in [(19.0, 9.0), (19.0, 11.0)] {
        board.vias.push(ecad_core::board::Via {
            id: Uuid::new_v4(),
            at: Pt::new(x, y),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        });
    }
    let found = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    assert!(
        matches!(found.first().map(|s| &s.swap), Some(Swap::Linked(_))),
        "{found:?}"
    );

    // U2's pins under U1's 1 and 3 can't trade: nothing is suggested.
    let (drawing, footprints, _, _) = twins(vec![vec![1, 2], vec![3, 4]]);
    let found = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn swappable_pins_are_those_that_can_really_trade() {
    // A resistor's ends trade anyway, but aren't marked.
    let (drawing, footprints, _) = crossed(Vec::new());
    let found = swaps::twins(&drawing, &BoardCopper::new(&drawing, &footprints));
    assert!(swaps::swappable(&drawing, &found).is_empty());
    let (drawing, footprints, _) = crossed(vec![vec![1, 2]]);
    let found = swaps::twins(&drawing, &BoardCopper::new(&drawing, &footprints));
    let marked = swaps::swappable(&drawing, &found);
    assert_eq!(marked.len(), 1);
    assert_eq!(marked.values().next().unwrap().len(), 2);

    // Twins: every pin, when the pins under them can trade too.
    let (drawing, footprints, u1, u2) = twins(vec![vec![2, 4], vec![1, 3]]);
    let found = swaps::twins(&drawing, &BoardCopper::new(&drawing, &footprints));
    let marked = swaps::swappable(&drawing, &found);
    assert_eq!(marked[&u1].len(), 4);
    assert_eq!(marked[&u2].len(), 4);
    // Each with its set: U1's are 1 3 and 2 4, U2's 2 4 and 1 3, so pins
    // under one another have the same.
    assert_eq!((marked[&u1][&1], marked[&u1][&2]), (0, 1));
    assert_eq!((marked[&u2][&2], marked[&u2][&1]), (0, 1));
    // A pin and the pin under it, lit together.
    assert_eq!(
        swaps::pin_pair(&drawing, &found, u1, 3),
        vec![(u1, 3), (u2, 4)]
    );
    // None, when they can't.
    let (drawing, footprints, _, _) = twins(vec![vec![1, 2], vec![3, 4]]);
    let found = swaps::twins(&drawing, &BoardCopper::new(&drawing, &footprints));
    assert!(swaps::swappable(&drawing, &found).is_empty());
}

#[test]
fn parts_back_to_back_told_not_to_pair_swap_alone() {
    let (mut drawing, footprints, u1, u2) = twins(Vec::new());
    let copper = BoardCopper::new(&drawing, &footprints);
    let found = swaps::back_to_back(&drawing, &copper);
    // Paired unless told not to: U2 has no sets, so nothing can swap.
    assert_eq!(swaps::twins(&drawing, &copper), found);
    assert!(swaps::swappable(&drawing, &found).is_empty());

    assert!(swaps::set_paired(&mut drawing, u1, &found[&u1], false));
    assert!(!swaps::set_paired(&mut drawing, u2, &found[&u2], false));
    let alone = swaps::twins(&drawing, &copper);
    assert!(alone.is_empty());
    let marked = swaps::swappable(&drawing, &alone);
    assert_eq!(marked[&u1].len(), 4);
    assert!(!marked.contains_key(&u2));
    for swap in swaps::suggest(&drawing, &copper) {
        assert!(!matches!(swap.swap, Swap::Linked(_)), "{:?}", swap.swap);
    }

    // Paired again, from the other part: U2 is given matching sets where
    // the pins under a set are in it too, which here none are.
    assert!(swaps::set_paired(&mut drawing, u2, &found[&u2], true));
    assert!(drawing.unpaired.is_empty());
    assert!(!swaps::has_own_sets(&drawing, u2));
    // With all four in one set they are.
    swaps::set_sets(&mut drawing, u1, vec![vec![1, 2, 3, 4]]);
    swaps::set_paired(&mut drawing, u1, &found[&u1], false);
    swaps::set_paired(&mut drawing, u2, &found[&u2], true);
    assert_eq!(swaps::swap_sets(&drawing, u2)[0].len(), 4);
}

#[test]
fn a_twin_gets_the_pins_under_a_parts_sets() {
    // Pins 1-4 lie on one another's twins; 5 on 9, a pin not in the set
    // (a power pin under a GPIO); 6 on nothing.
    let map = HashMap::from([(1, 4), (4, 1), (2, 3), (3, 2), (5, 9)]);
    let sets = swaps::twin_sets(&[vec![1, 2, 3, 4, 5, 6]], &map);
    assert_eq!(sets, vec![vec![4, 3, 2, 1]]);
    // A set left with one pin goes.
    let sets = swaps::twin_sets(&[vec![1, 2], vec![5, 6]], &map);
    assert!(sets.is_empty(), "{sets:?}");
}

/// Improve on `drawing`, stopped after `most` connections routed.
fn improved(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    most: usize,
    finish: bool,
) -> Improved {
    let mut routed = 0;
    let ask = Improve {
        drawing,
        footprints,
        engines: engines(),
        budget: 200,
        finish,
        from: None,
        shorten: None,
        clear: false,
        scope: None,
    };
    let mut go_on = || {
        routed += 1;
        routed <= most
    };
    improve(ask, &mut go_on, &mut |_| {}).expect("a board")
}

/// The board's copper as numbers, without its ids.
fn copper_of(drawing: &Drawing) -> String {
    let board = drawing.pages[1].board.as_ref().unwrap();
    let tracks: Vec<_> = board.tracks.iter().map(|t| (t.layer, &t.points)).collect();
    let vias: Vec<_> = board.vias.iter().map(|v| v.at).collect();
    format!("{tracks:?} {vias:?}")
}

#[test]
fn improve_swaps_a_resistors_ends_and_routes_both_connections() {
    let (drawing, footprints, r1) = crossed(Vec::new());
    let out = improved(&drawing, &footprints, usize::MAX, false);
    assert!(out.better() && !out.stopped, "{out:?}");
    let swap = Swap::Pins {
        group: r1,
        a: 1,
        b: 2,
    };
    assert_eq!(out.swaps, vec![swap], "{:?}", out.steps);
    // Uncrossed, both go straight across on one layer.
    assert_eq!((out.after.open, out.after.broken), (0, 0));
    assert_eq!((out.after.vias, out.after.bends), (0, 0));
    assert_eq!(out.drawing.swapped.len(), 1);
    // Every board of a run is measured by one length, though the swap
    // made the straight lines shorter.
    assert_eq!(out.before.reference, out.after.reference);
    assert!(out.after.length < out.after.reference);
    // The drawing given is as it was, and a run repeats exactly.
    assert!(drawing.swapped.is_empty());
    let again = improved(&drawing, &footprints, usize::MAX, false);
    assert_eq!(copper_of(&again.drawing), copper_of(&out.drawing));
    assert_eq!(again.steps, out.steps);
}

#[test]
fn pins_told_to_stay_do_and_the_board_is_still_improved() {
    let (drawing, footprints, _) = crossed(Vec::new());
    let scope = Scope {
        swaps: false,
        ..Scope::default()
    };
    let engines = engines();
    for effort in [Effort::Routed, Effort::Thorough] {
        let ask = Thorough {
            drawing: &drawing,
            footprints: &footprints,
            engines,
            effort,
            budget: 200,
            from: None,
            scope: Some(&scope),
        };
        let out = thorough(ask, &mut || true, &mut |_| {}, &mut |_| {}).expect("a board");
        assert!(out.better(), "{effort:?}");
        assert!(out.swaps.is_empty(), "{:?}", out.steps);
        assert!(out.drawing.swapped.is_empty());
    }
}

#[test]
fn boards_bred_swap_pins_too_and_say_so() {
    let (drawing, footprints, _) = crossed(Vec::new());
    // The only way: nothing routed.
    let ask = Breed {
        drawing: &drawing,
        footprints: &footprints,
        engines: engines(),
        starts: &[Start::way(&drawing, &[])],
        budget: 400,
        cross: true,
        from: None,
        scope: None,
    };
    let out = breed(ask, &mut || true, &mut |_| {}).expect("a board");
    let out = out.improved;
    assert_eq!((out.after.open, out.after.broken), (0, 0));
    assert!(!out.swaps.is_empty(), "{:?}", out.steps);
    // The swaps it lists are those the board has.
    let mut again = drawing.clone();
    for swap in &out.swaps {
        assert!(swaps::apply(&mut again, swap));
    }
    let nets = |d: &Drawing| {
        let copper = BoardCopper::new(d, &footprints);
        copper.pads.iter().map(|p| p.net).collect::<Vec<_>>()
    };
    assert_eq!(nets(&again), nets(&out.drawing));
    assert_ne!(nets(&again), nets(&drawing));
}

#[test]
fn improve_leaves_a_track_drawn_by_hand() {
    let (mut drawing, footprints, _) = crossed(Vec::new());
    let track = Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(10.0, 9.0), Pt::new(20.0, 9.0), Pt::new(30.0, 11.0)],
    );
    let board = drawing.pages[1].board.as_mut().unwrap();
    board.tracks.push(track.clone());
    let out = improved(&drawing, &footprints, usize::MAX, true);
    // Swapping R1's ends would need the track gone, so it isn't done;
    // the other connection is routed round it.
    assert!(out.swaps.is_empty(), "{:?}", out.steps);
    assert_eq!(out.after.open, 0);
    let board = out.drawing.pages[1].board.as_ref().unwrap();
    assert!(board.tracks.contains(&track));
}

#[test]
fn improve_stopped_anywhere_keeps_the_best_so_far() {
    let (drawing, footprints, _) = crossed(Vec::new());
    let all = improved(&drawing, &footprints, usize::MAX, true);
    let nothing = improved(&drawing, &footprints, 0, true);
    assert!(nothing.stopped && !nothing.better());
    assert_eq!(copper_of(&nothing.drawing), copper_of(&drawing));
    let mut last = nothing.after.cost();
    for most in 1..all.routings {
        let cost = improved(&drawing, &footprints, most, true).after.cost();
        assert!(cost.compare(&last).is_le(), "worse after {most}");
        last = cost;
    }
}

#[test]
fn improve_swaps_routed_twins_and_leaves_the_vias_joining_them() {
    let (mut drawing, footprints, u1, u2) = twins(vec![vec![2, 4], vec![1, 3]]);
    // The router's own routes on the crossed pins, the twins' pads joined
    // by vias, which it keeps no record of.
    let wanted: Vec<_> = Connections::new(&BoardCopper::new(&drawing, &footprints))
        .list
        .into_iter()
        .map(|c| (c.from, c.to))
        .collect();
    let routes = ecad_core::suggest::suggest(&drawing, &footprints, &wanted);
    ecad_core::suggest::lay(&mut drawing, &routes);
    let vias = drawing.pages[1].board.as_ref().unwrap().vias.clone();
    assert!(vias.len() >= 2, "{vias:?}");
    let out = improved(&drawing, &footprints, usize::MAX, false);
    assert_eq!(
        out.swaps,
        vec![Swap::Linked(vec![(u1, 1, 3), (u2, 2, 4)])],
        "{:?}",
        out.steps
    );
    assert!(out.better());
    assert_eq!((out.after.open, out.after.broken), (0, 0));
    assert!(out.after.length < out.before.length);
}

#[test]
fn swap_all_leaves_no_swap_that_deletes_nothing() {
    let sets = vec![vec![1, 3], vec![2, 4]];
    let boards = [crossed(Vec::new()), crossed(vec![vec![1, 2]])];
    let (twin_board, twin_prints, ..) = twins(sets);
    let boards = boards
        .into_iter()
        .map(|(d, f, _)| (d, f))
        .chain([(twin_board, twin_prints)]);
    for (drawing, footprints) in boards {
        let all = swap_all(&drawing, &footprints, engines(), &mut || true, &mut |_| {}).unwrap();
        assert!(all.made > 0);
        assert_eq!(all.after.crossings, crossings(&all.drawing, &footprints));
        assert!(all.after.crossings < all.before.crossings);
        assert!(!all.drawing.swapped.is_empty(), "to review");
        let copper = BoardCopper::new(&all.drawing, &footprints);
        assert!(swaps::suggest(&all.drawing, &copper).is_empty());
        // Again, there's nothing to do; stopped, nothing's given.
        let again = swap_all(
            &all.drawing,
            &footprints,
            engines(),
            &mut || true,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!((again.made, again.drawing == all.drawing), (0, true));
        assert!(swap_all(&drawing, &footprints, engines(), &mut || false, &mut |_| {}).is_none());
    }
}

#[test]
fn swap_all_leaves_tracks_drawn_by_hand() {
    let (mut drawing, footprints, _) = crossed(Vec::new());
    let board = drawing.pages[1].board.as_mut().unwrap();
    let ends = vec![Pt::new(10.0, 9.0), Pt::new(30.0, 11.0)];
    board.tracks.push(Track::new(CopperLayer::Top, 0.25, ends));
    let copper = BoardCopper::new(&drawing, &footprints);
    let found = swaps::suggest(&drawing, &copper);
    assert!(found.iter().all(|s| s.rips()));
    let all = swap_all(&drawing, &footprints, engines(), &mut || true, &mut |_| {}).unwrap();
    assert_eq!((all.made, all.put_back), (0, false));
    assert!(all.drawing == drawing);
}

#[test]
fn swap_all_swaps_routed_pins_and_routes_them_again() {
    let (mut drawing, footprints, _) = crossed(Vec::new());
    let open = |d: &Drawing| Connections::new(&BoardCopper::new(d, &footprints));
    let ends = |c: &Connection| (c.from.clone(), c.to.clone());
    let wanted: Vec<_> = open(&drawing).list.iter().map(ends).collect();
    let found = suggest(&drawing, &footprints, &wanted);
    assert_eq!(lay(&mut drawing, &found), 2);
    let all = swap_all(&drawing, &footprints, engines(), &mut || true, &mut |_| {}).unwrap();
    assert_eq!((all.made, all.routed), (1, 2), "{:?}", all.scores);
    let (was, is) = all.scores.unwrap();
    assert!(is.length < was.length && is.open == 0 && is.broken == 0);
    assert!(open(&all.drawing).list.is_empty());
    // Pressed again it changes nothing, whatever's still listed.
    let again = swap_all(
        &all.drawing,
        &footprints,
        engines(),
        &mut || true,
        &mut |_| {},
    )
    .unwrap();
    assert!(again.drawing == all.drawing);
    // Stopped anywhere, nothing's given.
    let mut steps = 0;
    let mut stages = Vec::new();
    let mut count = || {
        steps += 1;
        true
    };
    let mut tell = |stage: SwapStage| stages.push((stage.doing, stage.list.len(), stage.at));
    swap_all(&drawing, &footprints, engines(), &mut count, &mut tell);
    assert_eq!(stages[0].0, SwapDoing::Swapping);
    assert_eq!(stages[0].2, Some(0));
    assert!(
        stages.contains(&(SwapDoing::Routing, 1, None)),
        "{stages:?}"
    );
    for at in 1..=steps {
        let mut n = 0;
        let mut go_on = || {
            n += 1;
            n < at
        };
        let stopped = swap_all(&drawing, &footprints, engines(), &mut go_on, &mut |_| {});
        assert!(stopped.is_none(), "at {at} of {steps}");
    }
}

/// R1 and J1 with their pads at the corners of a box, joined and routed up
/// its sides. With R1's ends swapped the connections would go along its
/// top and bottom, 4 mm shorter in all.
fn boxed() -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, mut footprints, _) = crossed(Vec::new());
    for (name, corners) in [
        ("DOWN", [Pt::new(-6.0, -7.0), Pt::new(6.0, 7.0)]),
        ("UP", [Pt::new(-6.0, 7.0), Pt::new(6.0, -7.0)]),
    ] {
        let pads = &mut footprints.get_mut(name).unwrap().pads;
        for (pad, at) in pads.iter_mut().zip(corners) {
            pad.center = at;
        }
    }
    let board = drawing.pages[1].board.as_mut().unwrap();
    for placement in &mut board.placements {
        placement.offset = Pt::new(20.0, 10.0);
    }
    let open = Connections::new(&BoardCopper::new(&drawing, &footprints));
    let ends = |c: &Connection| (c.from.clone(), c.to.clone());
    let wanted: Vec<_> = open.list.iter().map(ends).collect();
    let found = suggest(&drawing, &footprints, &wanted);
    assert_eq!(lay(&mut drawing, &found), 2);
    (drawing, footprints)
}

#[test]
fn a_swap_that_leaves_the_board_worse_isnt_worthy() {
    let (mut drawing, footprints) = boxed();
    let suggested = |d: &Drawing| swaps::suggest(d, &BoardCopper::new(d, &footprints));
    let judged = |d: &Drawing| {
        let list = suggested(d);
        assert_eq!(list.len(), 1, "{list:?}");
        let mut judged = SwapsJudged::default();
        judged.carry_on(
            d,
            &footprints,
            engines(),
            &list,
            5,
            &mut |_| true,
            &mut |_| {},
        );
        assert_eq!(judged.checked, 1);
        judged.kept
    };
    // Laid as it was judged, all is routed, and shorter.
    let kept = judged(&drawing);
    assert_eq!(kept.len(), 1);
    let length = |d: &Drawing| -> f64 {
        let tracks = &d.pages[1].board.as_ref().unwrap().tracks;
        let along = |t: &Track| ecad_core::geometry::path_length(&t.points);
        tracks.iter().map(along).sum()
    };
    let mut made = drawing.clone();
    assert_eq!(kept[0].make(&mut made, true), Some(2));
    assert!(BoardCopper::new(&made, &footprints).unrouted().is_empty());
    assert!(length(&made) < length(&drawing) - 3.0);
    // A wall down the middle on both faces: still suggested, by straight
    // lines, but it couldn't be routed again.
    let board = drawing.pages[1].board.as_mut().unwrap();
    for layer in [CopperLayer::Top, CopperLayer::Bottom] {
        let ends = vec![Pt::new(20.0, 0.4), Pt::new(20.0, 19.6)];
        board.tracks.push(Track::new(layer, 0.25, ends));
    }
    assert!(judged(&drawing).is_empty());
}

#[test]
fn a_swap_of_pins_not_routed_is_worthy_with_nothing_to_lay() {
    let (drawing, footprints, _) = crossed(Vec::new());
    let list = swaps::suggest(&drawing, &BoardCopper::new(&drawing, &footprints));
    let mut judged = SwapsJudged::default();
    let mut carry_on = |go: bool| {
        let mut heard = Vec::new();
        judged.carry_on(
            &drawing,
            &footprints,
            engines(),
            &list,
            5,
            &mut |_| go,
            &mut |now| heard.push((now.checked, now.kept.len())),
        );
        (judged.checked, heard)
    };
    // Stopped, nothing's judged; carried on, it is, and once only.
    assert_eq!(carry_on(false), (0, vec![]));
    assert_eq!(carry_on(true), (1, vec![(1, 1)]));
    assert_eq!(carry_on(true), (1, vec![]));
    assert!(judged.kept[0].routes.is_empty());
    let mut made = drawing.clone();
    assert_eq!(judged.kept[0].make(&mut made, true), Some(0));
    assert_eq!(crossings(&made, &footprints), 0);
}
