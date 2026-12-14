//! Bus routing (R14): a bundle of three or more connections between two
//! headers laid side by side on one layer along one spine, past a wall of
//! pads; the connections out of order, or too few or short, routed as
//! usual.

mod common;

use common::*;
use ecad_core::connections::End;
use ecad_core::engine::TOPOLOGICAL;
use ecad_core::footprint::Footprint;
use ecad_core::model::Drawing;
use ecad_core::suggest::{bus_bundles, candidates_every, put, suggest_bus, Bused, Suggestion};
use ecad_core::topo::Steer;
use ecad_core::Pt;
use std::collections::{HashMap, HashSet};

fn bus(drawing: &Drawing, footprints: &HashMap<String, Footprint>, wanted: &[(End, End)]) -> Bused {
    suggest_bus(drawing, footprints, wanted, &TOPOLOGICAL, &mut || true).unwrap()
}

/// `drawing` with every route in `found` laid.
fn laid(drawing: &Drawing, found: &[Suggestion]) -> Drawing {
    let mut out = drawing.clone();
    for laying in found.iter().filter_map(|s| s.result.as_ref().ok()) {
        put(&mut out, laying);
    }
    out
}

/// Where the route of `s` crosses the line `x`, if it does.
fn crossing(s: &Suggestion, x: f64) -> Option<f64> {
    let laying = s.result.as_ref().ok()?;
    laying
        .tracks
        .iter()
        .flat_map(|t| t.segments())
        .find(|(a, b)| (a.x - x) * (b.x - x) <= 0.0 && (a.x - b.x).abs() > 1e-9)
        .map(|(a, b)| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x))
}

/// The pin on J1 a connection starts at.
fn pin_of(s: &Suggestion) -> i32 {
    let end = if s.from.at.x < 20.0 { &s.from } else { &s.to };
    end.number
}

#[test]
fn four_connections_are_laid_as_a_bus() {
    let (drawing, footprints) = headers(&[1, 2, 3, 4], true);
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 4);
    let found = bus(&drawing, &footprints, &wanted);
    assert_eq!(routed(&found.suggestions), 4, "{:?}", found.suggestions);
    assert_eq!((found.buses, found.on_bus), (1, 4));
    let tracks: Vec<_> = found
        .suggestions
        .iter()
        .flat_map(|s| s.result.as_ref().unwrap().tracks.iter())
        .collect();
    assert!(tracks
        .iter()
        .all(|t| t.layer == ecad_core::CopperLayer::Top));
    assert!(found
        .suggestions
        .iter()
        .all(|s| s.result.as_ref().unwrap().vias.is_empty()));
    for s in &found.suggestions {
        let laying = s.result.as_ref().unwrap();
        assert_eq!(laying.tracks.len(), 1);
        assert_eq!(laying.route.legs.len(), 1);
        assert_eq!(laying.route.legs[0].layer, ecad_core::CopperLayer::Top);
    }
    let after = laid(&drawing, &found.suggestions);
    assert_eq!(errors(&after, &footprints), Vec::<String>::new());
    // Across the wall's column: clear of it, on one side, in pin order,
    // each a pitch or so from the last.
    let mut at: Vec<(i32, f64)> = found
        .suggestions
        .iter()
        .map(|s| (pin_of(s), crossing(s, 22.5).expect("crosses the wall")))
        .collect();
    at.sort_by_key(|(pin, _)| *pin);
    let ys: Vec<f64> = at.iter().map(|(_, y)| *y).collect();
    assert!(
        ys.iter().all(|y| *y < 7.55) || ys.iter().all(|y| *y > 15.45),
        "{ys:?}"
    );
    let ascending = ys.windows(2).all(|w| w[1] > w[0]);
    let descending = ys.windows(2).all(|w| w[1] < w[0]);
    assert!(ascending || descending, "{ys:?}");
    for w in ys.windows(2) {
        let step = (w[1] - w[0]).abs();
        assert!(
            step > 0.45 - 0.01 && step < 0.45 * std::f64::consts::SQRT_2 + 0.01,
            "{ys:?}"
        );
    }
}

#[test]
fn a_connection_out_of_order_leaves_the_bus() {
    let (drawing, footprints) = headers(&[1, 2, 4, 3], false);
    let wanted = wanted(&drawing, &footprints);
    let found = bus(&drawing, &footprints, &wanted);
    assert_eq!(found.on_bus, 3, "{:?}", found.suggestions);
    assert_eq!(found.buses, 1);
    assert_eq!(routed(&found.suggestions), 4, "{:?}", found.suggestions);
    let after = laid(&drawing, &found.suggestions);
    assert_eq!(errors(&after, &footprints), Vec::<String>::new());
}

/// The first board on one layer with a wall of pads right across the
/// board at x 22.5, with a gap that fits two tracks but not the bus.
fn walled_across() -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, mut footprints) = headers(&[1, 2, 3, 4], false);
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.layer_count = 1;
    let wall = part("W", 1, "FULL", Pt::new(0.0, 500.0));
    board
        .placements
        .push(placement(&wall, "FULL", Pt::new(22.5, 0.0)));
    drawing.pages[0].parts.push(wall);
    // Pads 1 mm square, 1 mm apart, from the top edge down to 12.5 and
    // from 13.8 to the bottom edge: a gap 1.3 mm across, room for two
    // tracks (1.1 mm with their clearances) and not three (1.55 mm).
    let centres = (-1..=12)
        .map(f64::from)
        .chain((0..38).map(|i| 14.3 + f64::from(i)));
    let pads = centres
        .enumerate()
        .map(|(i, y)| pad(100 + i as i32, Pt::new(0.0, y), 1.0))
        .collect();
    footprints.insert(
        "FULL".into(),
        Footprint {
            name: "FULL".into(),
            pads,
            ..Footprint::default()
        },
    );
    (drawing, footprints)
}

#[test]
fn a_bus_with_no_room_is_routed_plainly_and_says_why() {
    let (drawing, footprints) = walled_across();
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 4);
    let found = bus(&drawing, &footprints, &wanted);
    let plain = plain(&drawing, &footprints, &wanted, Steer::default());
    assert_eq!(found.buses, 0);
    assert_eq!(copper(&found.suggestions), copper(&plain));
    assert_eq!(routed(&found.suggestions), 2, "{:?}", found.suggestions);
    let gap = Pt::new(22.5, 13.15);
    for s in found.suggestions.iter().filter(|s| s.result.is_err()) {
        let why = s.result.as_ref().unwrap_err();
        let at = why.at.expect("says where");
        assert!(at.distance(gap) < 2.0, "{why:?}");
    }
}

#[test]
fn small_short_or_crossed_bundles_are_not_buses() {
    let few = headers(&[1, 2], false);
    let crossed = headers(&[4, 3, 2, 1], false);
    let (mut short, short_footprints) = headers(&[1, 2, 3], false);
    let page = short.board_page_index().unwrap();
    let board = short.pages[page].board.as_mut().unwrap();
    board.placements[1].offset = Pt::new(13.0, 10.0);
    let short = (short, short_footprints);
    for (name, (drawing, footprints), listed) in [
        ("two", few, false),
        ("crossed", crossed, true),
        ("short", short, false),
    ] {
        let wanted = wanted(&drawing, &footprints);
        assert_eq!(!bus_bundles(&wanted).is_empty(), listed, "{name}");
        let found = bus(&drawing, &footprints, &wanted);
        let plain = plain(&drawing, &footprints, &wanted, Steer::default());
        assert_eq!(found.buses, 0, "{name}");
        assert_eq!(copper(&found.suggestions), copper(&plain), "{name}");
    }
}

#[test]
fn the_bus_is_the_same_twice() {
    let (drawing, footprints) = headers(&[1, 2, 3, 4], true);
    let wanted = wanted(&drawing, &footprints);
    let first = bus(&drawing, &footprints, &wanted);
    let second = bus(&drawing, &footprints, &wanted);
    assert_eq!(copper(&first.suggestions), copper(&second.suggestions));
}

#[test]
fn the_bus_stops_when_asked() {
    let (drawing, footprints) = headers(&[1, 2, 3, 4], true);
    let wanted = wanted(&drawing, &footprints);
    let mut calls = 0;
    let found = suggest_bus(&drawing, &footprints, &wanted, &TOPOLOGICAL, &mut || {
        calls += 1;
        calls < 2
    });
    assert!(found.is_none());
    assert_eq!(calls, 2);
}

#[test]
fn best_of_all_adds_a_bus_way_only_for_a_bundle() {
    let every = |(drawing, footprints): (Drawing, HashMap<String, Footprint>)| {
        let wanted = wanted(&drawing, &footprints);
        let found = candidates_every(
            &drawing,
            &footprints,
            &wanted,
            &[&TOPOLOGICAL],
            None,
            &mut || true,
            &mut |_| {},
        );
        (drawing, footprints, wanted, found)
    };
    let (_, _, _, found) = every(clear());
    assert!(found.iter().all(|c| c.name != "Bus"));
    let (drawing, footprints, wanted, found) = every(headers(&[1, 2, 3, 4], true));
    let bused = bus(&drawing, &footprints, &wanted);
    assert!(
        found
            .iter()
            .any(|c| c.name == "Bus" || copper(&c.suggestions) == copper(&bused.suggestions)),
        "{:?}",
        found.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
}

#[test]
fn bus_lanes_are_routes_that_reflow() {
    let (drawing, footprints) = headers(&[1, 2, 3, 4], true);
    let wanted = wanted(&drawing, &footprints);
    let found = bus(&drawing, &footprints, &wanted);
    let after = laid(&drawing, &found.suggestions);
    let board = board_of(&after);
    assert_eq!(board.routes.len(), 4);
    assert!(board.routes.iter().all(|r| r.intact(board)));
    let mut moved = after.clone();
    let page = moved.board_page_index().unwrap();
    let board = moved.pages[page].board.as_mut().unwrap();
    let j2 = board
        .placements
        .iter()
        .find(|p| p.offset.x == 35.0)
        .map(|p| p.id)
        .unwrap();
    for p in board.placements.iter_mut().filter(|p| p.id == j2) {
        p.offset = Pt::new(p.offset.x, p.offset.y + 1.0);
    }
    let relaid = ecad_core::laid::reflow_routes(&moved, &footprints, &HashSet::from([j2]));
    assert_eq!(relaid.len(), 4);
}
