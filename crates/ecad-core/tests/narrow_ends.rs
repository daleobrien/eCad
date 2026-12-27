//! Narrow ends: a connection whose pad is too tight for its net's width is
//! laid narrow from the pad to where the full width fits, as one route that
//! moves with its parts, unless its net or class says no.

mod common;

use std::collections::{HashMap, HashSet};

use common::*;
use ecad_core::checks::{self, Rule};
use ecad_core::engine::{RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::laid::settle;
use ecad_core::model::{Drawing, Page, Part, Primitive, PrimitiveKind, Size};
use ecad_core::net_props::{BaseClass, ClassPick, NetProps};
use ecad_core::suggest::{candidates_every, put, suggest_negotiated, suggest_rip_up, Suggestion};
use ecad_core::topo::Steer;
use ecad_core::{Board, Footprint, Pt, Track};
use uuid::Uuid;

const FULL: f64 = 0.5;

/// U1, five pins 0.5 mm apart, its middle one wired to R1's pad 15 mm
/// away: a 0.5 mm track doesn't fit between its neighbours. Its net is
/// called `net`.
fn tight(net: &str) -> (Drawing, HashMap<String, Footprint>) {
    let mut u1 = part("U", 1, "FINE", Pt::ORIGIN);
    u1.items = (1..=5)
        .map(|n| pin(n, Pt::new(0.0, 10.0 * f64::from(n))))
        .collect();
    let r1 = part("R", 1, "ONE", Pt::new(50.0, 30.0));
    let wire = Primitive::new(
        PrimitiveKind::Wire,
        vec![Pt::new(0.0, 30.0), Pt::new(50.0, 30.0)],
    );
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(25.0, 30.0)]);
    label.text = net.into();
    let placements = vec![
        placement(&u1, "FINE", Pt::new(10.0, 10.0)),
        placement(&r1, "ONE", Pt::new(25.0, 10.0)),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![
        u1,
        r1,
        Part::new(vec![wire], None),
        Part::new(vec![label], None),
    ];
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(35.0, 0.0),
                Pt::new(35.0, 20.0),
                Pt::new(0.0, 20.0),
            ],
            placements,
            track_width: FULL,
            clearance: 0.2,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let fine = (1..=5)
        .map(|n| {
            let mut pad = pad(n, Pt::new(0.0, 0.5 * f64::from(n - 3)), 0.3);
            pad.size = Size::new(1.2, 0.3);
            pad
        })
        .collect();
    let footprint = |name: &str, pads| {
        let footprint = Footprint {
            name: name.into(),
            pads,
            ..Footprint::default()
        };
        (name.to_string(), footprint)
    };
    let one = vec![pad(1, Pt::ORIGIN, 1.0)];
    let footprints = [footprint("FINE", fine), footprint("ONE", one)];
    (drawing, footprints.into())
}

fn maze() -> Steer<'static> {
    Steer {
        engine: Some(&MAZE),
        ..Steer::default()
    }
}

/// The board with what was found laid on it.
fn with(drawing: &Drawing, found: &[Suggestion]) -> Drawing {
    let mut after = drawing.clone();
    for s in found {
        put(&mut after, s.result.as_ref().unwrap());
    }
    after
}

fn long(track: &Track) -> f64 {
    track.points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The board's route is one, joined, breaks no rule, and is narrow only
/// near U1's pad.
fn check(drawing: &Drawing, footprints: &HashMap<String, Footprint>) {
    let board = board_of(drawing);
    assert!(wanted(drawing, footprints).is_empty());
    assert_eq!(errors(drawing, footprints), Vec::<String>::new());
    assert_eq!(board.routes.len(), 1);
    let route = &board.routes[0];
    assert!(route.intact(board));
    assert_eq!(route.tracks.len(), board.tracks.len());
    assert!(route.from_pad.is_some() && route.to_pad.is_some());
    let (narrow, full): (Vec<&Track>, Vec<_>) =
        board.tracks.iter().partition(|t| t.width < FULL - 1e-6);
    assert_eq!(narrow.len(), 1);
    assert!(long(narrow[0]) <= 3.0 + 1e-6 && narrow[0].width >= 0.1);
    assert!(full.iter().map(|t| long(t)).sum::<f64>() > 8.0);
}

fn narrow_messages(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    checks::run(drawing, footprints, None)
        .open
        .into_iter()
        .filter(|i| i.rule == Rule::NarrowForNet)
        .map(|i| i.message)
        .collect()
}

#[test]
fn every_engine_narrows_at_a_tight_pad_only() {
    let (drawing, footprints) = tight("SDA");
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 1);
    let topological = Steer {
        engine: Some(&TOPOLOGICAL),
        ..Steer::default()
    };
    for steer in [topological, maze()] {
        let after = with(&drawing, &plain(&drawing, &footprints, &wanted, steer));
        check(&after, &footprints);
        assert!(narrow_messages(&after, &footprints).is_empty());
    }
    // PathFinder's rounds find it no way; it's laid after them.
    let found = suggest_negotiated(&drawing, &footprints, &wanted, None, &mut || true).unwrap();
    check(&with(&drawing, &found.suggestions), &footprints);
}

#[test]
fn rip_up_makes_room_before_anything_is_narrowed() {
    // Rip-up routes both at full width; routed in turn, the second would
    // have narrowed instead of asking for room.
    let (drawing, footprints) = crowded();
    let ways = wanted(&drawing, &footprints);
    let found = suggest_rip_up(&drawing, &footprints, &ways, maze(), &mut || true).unwrap();
    let at_full = full_width(drawing.clone());
    let full = suggest_rip_up(&at_full, &footprints, &ways, maze(), &mut || true).unwrap();
    assert_eq!(routed(&full), ways.len());
    assert_eq!(copper(&found), copper(&full));
    // What it can't make room for is narrowed.
    let (drawing, footprints) = tight("SDA");
    let ways = wanted(&drawing, &footprints);
    let found = suggest_rip_up(&drawing, &footprints, &ways, maze(), &mut || true).unwrap();
    check(&with(&drawing, &found), &footprints);
}

#[test]
fn route_narrows_in_the_rip_up_ways_only() {
    let (drawing, footprints) = tight("SDA");
    let ways = wanted(&drawing, &footprints);
    let engines: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &MAZE];
    let found = candidates_every(
        &drawing,
        &footprints,
        &ways,
        &engines,
        None,
        &mut || true,
        &mut |_| {},
    );
    let open = |name: &str| found.iter().find(|c| c.name == name).map(|c| c.open);
    assert_eq!(open("Topological \u{b7} Shortest first"), Some(1));
    assert_eq!(
        open("Topological \u{b7} Shortest first \u{b7} Rip-up"),
        Some(0)
    );
}

#[test]
fn a_net_or_class_can_say_no() {
    let (mut drawing, footprints) = tight("SDA");
    let ways = wanted(&drawing, &footprints);
    let routes = |drawing: &Drawing| routed(&plain(drawing, &footprints, &ways, maze()));
    assert_eq!(routes(&drawing), 1);
    drawing.set_class_narrow_ends(ClassPick::Base(BaseClass::Signal), Some(false));
    assert_eq!(routes(&drawing), 0);
    let says = |narrow_ends| NetProps {
        narrow_ends: Some(narrow_ends),
        ..NetProps::default()
    };
    drawing.set_net_props("SDA", says(true));
    assert_eq!(routes(&drawing), 1);
    drawing.set_class_narrow_ends(ClassPick::Base(BaseClass::Signal), None);
    drawing.set_net_props("SDA", says(false));
    assert_eq!(routes(&drawing), 0);
}

#[test]
fn a_supply_is_never_narrower_than_its_current_needs() {
    let (mut drawing, footprints) = tight("+5V");
    let ways = wanted(&drawing, &footprints);
    // Nothing says what it carries: laid, and Design Check says to check.
    let after = with(&drawing, &plain(&drawing, &footprints, &ways, maze()));
    check(&after, &footprints);
    let said = narrow_messages(&after, &footprints);
    assert!(said.len() == 1 && said[0].contains("current"), "{said:?}");
    // With little current it's enough, and with a lot there's no way.
    let carries = |amps| NetProps {
        current: Some(amps),
        ..NetProps::default()
    };
    drawing.set_net_props("+5V", carries(0.1));
    let after = with(&drawing, &plain(&drawing, &footprints, &ways, maze()));
    check(&after, &footprints);
    assert!(narrow_messages(&after, &footprints).is_empty());
    drawing.set_net_props("+5V", carries(1.4));
    assert_eq!(routed(&plain(&drawing, &footprints, &ways, maze())), 0);
}

#[test]
fn it_moves_with_either_part_and_stays_narrow_only_at_the_pad() {
    let (drawing, footprints) = tight("SDA");
    let ways = wanted(&drawing, &footprints);
    let laid = with(&drawing, &plain(&drawing, &footprints, &ways, maze()));
    for moves in [0, 1] {
        for by in [Pt::new(-2.0, 1.5), Pt::new(1.0, -3.0)] {
            let mut after = laid.clone();
            let board = board_mut(&mut after);
            board.placements[moves].offset += by;
            let moved: HashSet<Uuid> = [board.placements[moves].id].into();
            let id = board.routes[0].id;
            let reflow = settle(&mut after, &footprints, &moved);
            assert_eq!((reflow.laid.len(), reflow.left.len()), (1, 0));
            assert!(reflow.laid[0].kept, "part {moves} by {by:?}");
            assert_eq!(board_of(&after).routes[0].id, id);
            check(&after, &footprints);
        }
    }
}

#[test]
fn a_route_moved_into_a_tight_place_narrows_there() {
    // Laid at full width with U1's neighbours not there yet.
    let (drawing, mut footprints) = tight("SDA");
    let fine = footprints["FINE"].clone();
    footprints.get_mut("FINE").unwrap().pads[1].center.y = -3.0;
    footprints.get_mut("FINE").unwrap().pads[3].center.y = 3.0;
    let ways = wanted(&drawing, &footprints);
    let mut after = with(&drawing, &plain(&drawing, &footprints, &ways, maze()));
    assert!(board_of(&after).tracks.iter().all(|t| t.width == FULL));
    footprints.insert("FINE".into(), fine);
    let moved: HashSet<Uuid> = [board_of(&after).placements[0].id].into();
    settle(&mut after, &footprints, &moved);
    check(&after, &footprints);
}

/// U1's middle pin wired to the middle one of three pads 2 mm away: 0.8 mm
/// from the end of one row to the other, too little for the full width.
fn facing() -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, mut footprints) = tight("SDA");
    let mut middle = footprints["FINE"].clone();
    for (pad, number) in middle.pads.iter_mut().zip([4, 2, 1, 3, 5]) {
        pad.number = number;
    }
    footprints.insert("ONE".into(), middle);
    board_mut(&mut drawing).placements[1].offset = Pt::new(12.0, 10.0);
    (drawing, footprints)
}

#[test]
fn a_hop_with_no_room_for_the_full_width_is_narrow_all_the_way() {
    let (drawing, footprints) = facing();
    let ways = wanted(&drawing, &footprints);
    assert_eq!(ways.len(), 1);
    let whole = |drawing: &Drawing, least: f64| {
        let board = board_of(drawing);
        assert!(wanted(drawing, &footprints).is_empty());
        assert_eq!(errors(drawing, &footprints), Vec::<String>::new());
        let route = &board.routes[0];
        assert!(route.intact(board) && route.width == FULL);
        assert!(route.from_pad.is_some() && route.to_pad.is_some());
        // As wide as fits between the pins: 0.3 mm, in steps from 0.1.
        let widths: Vec<f64> = board.tracks.iter().map(|t| t.width).collect();
        assert!(widths.iter().all(|w| *w > least && *w < 0.31), "{widths:?}");
    };
    let topological = Steer {
        engine: Some(&TOPOLOGICAL),
        ..Steer::default()
    };
    for steer in [topological, maze()] {
        let mut after = with(&drawing, &plain(&drawing, &footprints, &ways, steer));
        whole(&after, 0.24);
        // It moves with its part, the same way round, askew now.
        let board = board_mut(&mut after);
        board.placements[1].offset += Pt::new(0.03, 0.1);
        let moved: HashSet<Uuid> = [board.placements[1].id].into();
        let reflow = settle(&mut after, &footprints, &moved);
        assert_eq!((reflow.laid.len(), reflow.left.len()), (1, 0));
        assert!(reflow.laid[0].kept);
        whole(&after, 0.09);
    }
}

#[test]
fn a_track_fits_a_gap_exactly_its_size() {
    // Pins 0.4 mm apart and 0.2 mm wide leave 0.6 mm across the middle one
    // once it's its net's: just what a 0.2 mm track 0.2 mm clear needs,
    // wherever on the board rounding puts them.
    let (mut drawing, mut footprints) = tight("SDA");
    for (n, pad) in footprints
        .get_mut("FINE")
        .unwrap()
        .pads
        .iter_mut()
        .enumerate()
    {
        pad.center.y = 0.4 * (n as f64 - 2.0);
        pad.size = Size::new(1.2, 0.2);
    }
    board_mut(&mut drawing).track_width = 0.2;
    let drawing = full_width(drawing);
    let ways = wanted(&drawing, &footprints).len();
    for by in 0..12 {
        let mut drawing = drawing.clone();
        let step = f64::from(by) * 0.1137;
        board_mut(&mut drawing).placements[0].offset += Pt::new(step, step * 0.7);
        let asked = wanted(&drawing, &footprints);
        for engine in [&TOPOLOGICAL as &'static dyn RouteEngine, &MAZE] {
            let steer = Steer {
                engine: Some(engine),
                ..Steer::default()
            };
            let found = plain(&drawing, &footprints, &asked, steer);
            assert_eq!(routed(&found), ways, "{} moved {step}", engine.id());
            let after = with(&drawing, &found);
            assert_eq!(errors(&after, &footprints), Vec::<String>::new());
        }
    }
}
