//! Candidates on a small two-layer board: R1's pins wired to J1's, with
//! J1's pads the other way up so the two connections cross. Each way of
//! routing them finds both; steered onto the bottom takes vias.

use std::collections::HashMap;

use ecad_core::connections::Connections;
use ecad_core::engine::{MAZE, TOPOLOGICAL};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::suggest::{
    best_first, candidates_each, candidates_every, candidates_every_from, Resume,
};
use ecad_core::{Board, BoardCopper, BoardPlacement, Pt};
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

fn footprint(name: &str, pads: &[(i32, f64)]) -> (String, Footprint) {
    let pads = pads
        .iter()
        .map(|&(number, y)| Pad {
            number,
            center: Pt::new(0.0, y),
            size: Size::new(1.0, 1.0),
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
        placement(&r1, "DOWN", Pt::new(10.0, 15.0)),
        placement(&j1, "UP", Pt::new(30.0, 15.0)),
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
                Pt::new(40.0, 30.0),
                Pt::new(0.0, 30.0),
            ],
            placements,
            layer_count: 2,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let footprints = HashMap::from([
        footprint("DOWN", &[(1, -2.0), (2, 2.0)]),
        footprint("UP", &[(1, 2.0), (2, -2.0)]),
    ]);
    (drawing, footprints)
}

#[test]
fn each_way_routes_both_and_says_how_it_scores() {
    let (drawing, footprints) = crossed();
    let wanted: Vec<_> = Connections::new(&BoardCopper::new(&drawing, &footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    assert_eq!(wanted.len(), 2);
    let mut steps = 0;
    let mut handed = 0;
    let found = candidates_each(
        &drawing,
        &footprints,
        &wanted,
        &mut || {
            steps += 1;
            true
        },
        &mut |_| handed += 1,
    );
    assert_eq!(handed, found.len());
    assert!(steps >= 4, "{steps}");
    assert!(found.len() >= 2, "{:?}", names(&found));
    for candidate in &found {
        assert_eq!(candidate.routed, 2, "{}", candidate.name);
        assert!(candidate.length > 20.0, "{}", candidate.summary());
        assert!(candidate.summary().starts_with("2 of 2 routed, "));
    }
    // Steered onto the bottom, both go down and back up.
    if let Some(bottom) = found.iter().find(|c| c.name == "Bottom first") {
        assert!(bottom.vias >= 2, "{}", bottom.summary());
    }
    assert_eq!(found[0].name, "Shortest first");
}

#[test]
fn stopping_keeps_the_ways_done_so_far() {
    let (drawing, footprints) = crossed();
    let wanted: Vec<_> = Connections::new(&BoardCopper::new(&drawing, &footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let mut steps = 0;
    // Stop during the second way.
    let found = candidates_each(
        &drawing,
        &footprints,
        &wanted,
        &mut || {
            steps += 1;
            steps < 3
        },
        &mut |_| {},
    );
    assert_eq!(names(&found), ["Shortest first"]);
}

#[test]
fn the_ways_are_ranked_clean_and_complete_first() {
    let (drawing, footprints) = crossed();
    let wanted: Vec<_> = Connections::new(&BoardCopper::new(&drawing, &footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let found = candidates_each(&drawing, &footprints, &wanted, &mut || true, &mut |_| {});
    for candidate in &found {
        assert_eq!(candidate.clashes, 0, "{}", candidate.name);
        assert!(candidate.direct > 0.0);
        assert!(candidate.worst_detour >= 1.0);
        // Routed with 45s at worst: nothing sharp.
        assert_eq!(candidate.sharp, 0, "{}", candidate.cost_note());
        assert!(candidate.cost().quality >= 0.9, "{}", candidate.cost_note());
    }
    let order = best_first(&found);
    assert_eq!(order.len(), found.len());
    let best = &found[order[0]];
    for candidate in &found {
        assert!(
            best.cost().compare(&candidate.cost()).is_le(),
            "{} beat {}",
            candidate.name,
            best.name
        );
    }
    // A way that leaves one unrouted ranks below every complete one.
    let mut short = found[0].clone();
    short.routed -= 1;
    short.open += 1;
    short.length = 0.0;
    let mut with_short = found.clone();
    with_short.push(short);
    assert_eq!(*best_first(&with_short).last().unwrap(), found.len());
}

#[test]
fn a_run_stopped_and_carried_on_finds_what_one_let_run_does() {
    let (drawing, footprints) = crossed();
    let wanted: Vec<_> = Connections::new(&BoardCopper::new(&drawing, &footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let engines = [
        &TOPOLOGICAL as &'static dyn ecad_core::engine::RouteEngine,
        &MAZE,
    ];
    let whole = candidates_every(
        &drawing,
        &footprints,
        &wanted,
        &engines,
        None,
        &mut || true,
        &mut |_| {},
    );
    // Stop a few steps into the run, partway through a stage.
    let mut steps = 0;
    let mut stages = 0;
    let found = candidates_every_from(
        &drawing,
        &footprints,
        &wanted,
        &engines,
        None,
        &Resume::default(),
        &mut || {
            steps += 1;
            steps < 2 * wanted.len() + 2
        },
        &mut |_| {},
        &mut |n| stages = n,
        &mut |_| {},
    );
    assert_eq!(stages, 1, "the first stage finished, the second cut short");
    assert!(found.len() < whole.len());
    // Carry on: the rest come, none handed over twice.
    let mut handed = Vec::new();
    let mut last = 0;
    let rest = candidates_every_from(
        &drawing,
        &footprints,
        &wanted,
        &engines,
        None,
        &Resume { found, stages },
        &mut || true,
        &mut |c| handed.push(c.name.clone()),
        &mut |n| last = n,
        &mut |_| {},
    );
    assert_eq!(names(&rest), names(&whole));
    assert!(handed.iter().all(|n| n != &whole[0].name));
    assert!(last > stages);
}

fn names(found: &[ecad_core::suggest::Candidate]) -> Vec<&str> {
    found.iter().map(|c| c.name.as_str()).collect()
}
