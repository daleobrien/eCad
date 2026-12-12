//! Rip-up and retry (R11): a connection the order left unrouted takes up
//! the routes laid before it in the same run, routes first, and they're
//! laid again after it; kept only when every one routes again.
//!
//! The boards here have one copper layer and a pocket in a corner, walled
//! off by rows of pads on no net. Its only way out is a gap at the
//! pocket's corner that fits one track.

use std::collections::HashMap;

use ecad_core::board::Track;
use ecad_core::connections::{Connections, End};
use ecad_core::engine::{
    sequencers, BandShaper, Can, Finder, Job, RouteEngine, Staged, MAZE, TOPOLOGICAL,
};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::rules::NetLimits;
use ecad_core::suggest::{
    best_first, candidates_every, put, suggest_rip_up, suggest_steered, ways_tried, Suggestion,
};
use ecad_core::topo::{Map, NoWay, Plan, Steer};
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt};
use uuid::Uuid;

/// The pocket's walls: a row along the top from the board's left edge,
/// and a row down its right side to the board's bottom edge, leaving a
/// gap at the corner between their ends.
const TOP_ROW: (Pt, usize) = (Pt { x: 0.5, y: 30.0 }, 29);
const SIDE_ROW: (Pt, usize) = (Pt { x: 30.0, y: 31.7 }, 19);
/// The middle of the gap.
const GAP: Pt = Pt { x: 29.25, y: 30.85 };

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(prefix: &str, index: i32, footprint: &str, at: Pt) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin(1, at)], Some(info))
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

fn pad(number: i32, center: Pt, size: f64) -> Pad {
    Pad {
        number,
        center,
        size: Size::new(size, size),
        ..Pad::default()
    }
}

/// A row of `n` pads 1 mm apart, 0.9 mm across, numbered past any pin so
/// they're on no net.
fn row(name: &str, step: Pt, n: usize) -> (String, Footprint) {
    let pads = (0..n)
        .map(|i| {
            pad(
                100 + i as i32,
                Pt::new(step.x * i as f64, step.y * i as f64),
                0.9,
            )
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

/// The walled board with two connections: `short` (its ends) and `long`.
fn walled(short: (Pt, Pt), long: (Pt, Pt)) -> (Drawing, HashMap<String, Footprint>) {
    let mut parts = Vec::new();
    let mut placements = Vec::new();
    for (k, (a, b)) in [short, long].into_iter().enumerate() {
        let y = 20.0 * k as f64;
        let from = part("R", 2 * k as i32 + 1, "PAD", Pt::new(0.0, y));
        let to = part("R", 2 * k as i32 + 2, "PAD", Pt::new(50.0, y));
        placements.push(placement(&from, "PAD", a));
        placements.push(placement(&to, "PAD", b));
        parts.push(from);
        parts.push(to);
        parts.push(Part::new(
            vec![Primitive::new(
                PrimitiveKind::Wire,
                vec![Pt::new(0.0, y), Pt::new(50.0, y)],
            )],
            None,
        ));
    }
    for (k, (name, (at, _))) in [("TOP", TOP_ROW), ("SIDE", SIDE_ROW)]
        .into_iter()
        .enumerate()
    {
        let wall = part(
            "W",
            k as i32 + 1,
            name,
            Pt::new(0.0, 100.0 + 20.0 * k as f64),
        );
        placements.push(placement(&wall, name, at));
        parts.push(wall);
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            layer_count: 1,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let footprints = HashMap::from([
        (
            "PAD".to_string(),
            Footprint {
                name: "PAD".into(),
                pads: vec![pad(1, Pt::ORIGIN, 1.0)],
                ..Footprint::default()
            },
        ),
        row("TOP", Pt::new(1.0, 0.0), TOP_ROW.1),
        row("SIDE", Pt::new(0.0, 1.0), SIDE_ROW.1),
    ]);
    (drawing, footprints)
}

/// The first fixture: a short connection straight across the gap, outside
/// the pocket (it could go round the walls' ends), and a long one from
/// inside the pocket, which can only leave by the gap.
fn crowded() -> (Drawing, HashMap<String, Footprint>) {
    walled(
        (
            Pt::new(GAP.x - 4.0, GAP.y - 4.0),
            Pt::new(GAP.x + 4.0, GAP.y + 4.0),
        ),
        (Pt::new(15.0, 40.0), Pt::new(45.0, 18.0)),
    )
}

/// Both connections leave the pocket by the gap: there's room for one.
fn both_inside() -> (Drawing, HashMap<String, Footprint>) {
    walled(
        (
            Pt::new(GAP.x - 3.0, GAP.y + 3.0),
            Pt::new(GAP.x + 3.0, GAP.y - 3.0),
        ),
        (Pt::new(15.0, 40.0), Pt::new(45.0, 18.0)),
    )
}

/// The connections still to route, shortest first.
fn wanted(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(End, End)> {
    let mut wanted: Vec<(End, End)> = Connections::new(&BoardCopper::new(drawing, footprints))
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    wanted.sort_by(|a, b| a.0.at.distance(a.1.at).total_cmp(&b.0.at.distance(b.1.at)));
    wanted
}

fn plain(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    steer: Steer<'_>,
) -> Vec<Suggestion> {
    let mut found = Vec::new();
    suggest_steered(drawing, footprints, wanted, steer, &mut |s| {
        found.push(s);
        true
    });
    found
}

fn routed(found: &[Suggestion]) -> usize {
    found.iter().filter(|s| s.result.is_ok()).count()
}

fn board_of(drawing: &Drawing) -> &Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_ref().unwrap()
}

/// Design Check's errors on the board in `drawing`.
fn errors(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    let board = board_of(drawing);
    let netlist = Netlist::new(drawing);
    let limits = NetLimits::new(drawing, &netlist, board);
    BoardCopper::new(drawing, footprints)
        .problems(board, &limits, |n| netlist.nets[n].name.clone())
        .into_iter()
        .filter(|p| p.error)
        .map(|p| p.message)
        .collect()
}

/// The copper laid, rounded to a micron, sorted: to compare two results.
fn copper(found: &[Suggestion]) -> Vec<String> {
    let mut out: Vec<String> = found
        .iter()
        .filter_map(|s| s.result.as_ref().ok())
        .flat_map(|l| {
            l.tracks.iter().map(|t| {
                let points: Vec<(i64, i64)> = t
                    .points
                    .iter()
                    .map(|p| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64))
                    .collect();
                format!("{:?}{points:?}", t.layer)
            })
        })
        .collect();
    out.sort();
    out
}

#[test]
fn rip_up_routes_what_the_order_blocked() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 2);
    let first = plain(&drawing, &footprints, &wanted, Steer::default());
    assert_eq!(routed(&first), 1, "{first:?}");
    assert!(first[1].result.is_err());
    let found = suggest_rip_up(
        &drawing,
        &footprints,
        &wanted,
        Steer::default(),
        &mut || true,
    )
    .unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(routed(&found), 2, "{found:?}");
    let mut laid = drawing.clone();
    for s in &found {
        put(&mut laid, s.result.as_ref().unwrap());
    }
    assert_eq!(errors(&laid, &footprints), Vec::<String>::new());
}

#[test]
fn rip_up_never_takes_up_copper_already_on_the_board() {
    let (mut drawing, footprints) = crowded();
    let all = wanted(&drawing, &footprints);
    // The short connection drawn by hand, straight through the gap.
    let track = Track::new(CopperLayer::Top, 0.25, vec![all[0].0.at, all[0].1.at]);
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page]
        .board
        .as_mut()
        .unwrap()
        .tracks
        .push(track.clone());
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 1);
    let found = suggest_rip_up(
        &drawing,
        &footprints,
        &wanted,
        Steer::default(),
        &mut || true,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].result.is_err());
    let board = board_of(&drawing);
    assert_eq!(board.tracks, vec![track]);
}

#[test]
fn rip_up_puts_back_what_it_took_when_the_try_fails() {
    let (drawing, footprints) = both_inside();
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 2);
    let first = plain(&drawing, &footprints, &wanted, Steer::default());
    assert_eq!(routed(&first), 1, "{first:?}");
    let mut calls = 0;
    let found = suggest_rip_up(
        &drawing,
        &footprints,
        &wanted,
        Steer::default(),
        &mut || {
            calls += 1;
            true
        },
    )
    .unwrap();
    // It tried: more calls than the first pass's.
    assert!(calls > wanted.len(), "{calls}");
    assert_eq!(routed(&found), 1);
    assert_eq!(copper(&found), copper(&first));
    assert_eq!(
        found.iter().map(|s| s.result.is_ok()).collect::<Vec<_>>(),
        first.iter().map(|s| s.result.is_ok()).collect::<Vec<_>>()
    );
}

/// A finder that never finds a way, and says nowhere where it got stuck.
struct NoFinder;

impl Finder for NoFinder {
    fn find(
        &self,
        _job: &Job,
        _map: &Map,
        _from: (Pt, u32),
        _to: (Pt, u32),
        _steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        Err(NoWay {
            reason: "test finder".into(),
            near: None,
        })
    }
}

static TEST: Staged = Staged {
    id: "test",
    name: "Test",
    about: "Never finds a way",
    can: Can {
        steer: true,
        vias: true,
    },
    finder: &NoFinder,
    shaper: &BandShaper,
};

#[test]
fn rip_up_gives_up_without_a_place() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    let steer = Steer::default().with_engine(Some(&TEST));
    let first = plain(&drawing, &footprints, &wanted, steer);
    assert!(first
        .iter()
        .all(|s| s.result.as_ref().unwrap_err().at.is_none()));
    let mut calls = 0;
    let found = suggest_rip_up(&drawing, &footprints, &wanted, steer, &mut || {
        calls += 1;
        true
    })
    .unwrap();
    assert_eq!(found, first);
    // No try: only the first pass's calls.
    assert_eq!(calls, wanted.len());
}

#[test]
fn rip_up_stops_when_asked() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    let mut calls = 0;
    let found = suggest_rip_up(
        &drawing,
        &footprints,
        &wanted,
        Steer::default(),
        &mut || {
            calls += 1;
            calls < 3
        },
    );
    assert_eq!(found, None);
    assert_eq!(calls, 3);
}

/// R1 pin 1 wired to R2 pin 1, 20 mm apart on a clear two-layer board
/// (as `engine_choice.rs` has it).
fn clear() -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part("R", 1, "PAD", Pt::new(0.0, 0.0));
    let r2 = part("R", 2, "PAD", Pt::new(50.0, 0.0));
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let placements = vec![
        placement(&r1, "PAD", Pt::new(10.0, 25.0)),
        placement(&r2, "PAD", Pt::new(30.0, 25.0)),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, wire];
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let pad = Footprint {
        name: "PAD".into(),
        pads: vec![pad(1, Pt::ORIGIN, 1.5)],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("PAD".to_string(), pad)]))
}

#[test]
fn best_of_all_adds_a_rip_up_twin_only_where_something_failed() {
    let engines: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
    let (drawing, footprints) = clear();
    let found = candidates_every(
        &drawing,
        &footprints,
        &wanted(&drawing, &footprints),
        &engines,
        &mut || true,
        &mut |_| {},
    );
    assert!(!found.is_empty());
    assert!(found.iter().all(|c| !c.name.ends_with(" \u{b7} Rip-up")));

    let (drawing, footprints) = crowded();
    let found = candidates_every(
        &drawing,
        &footprints,
        &wanted(&drawing, &footprints),
        &engines,
        &mut || true,
        &mut |_| {},
    );
    let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
    let order = best_first(&found);
    let rank = |name: &str| order.iter().position(|&i| found[i].name == name);
    let twins: Vec<&str> = names
        .iter()
        .filter_map(|n| n.strip_suffix(" \u{b7} Rip-up"))
        .collect();
    assert!(!twins.is_empty(), "{names:?}");
    for plain in twins {
        let ripped = rank(&format!("{plain} \u{b7} Rip-up")).unwrap();
        if let Some(plain) = rank(plain) {
            assert!(ripped < plain, "{names:?}");
        }
    }
    let best = &found[order[0]];
    assert_eq!(best.routed, 2, "{}", best.name);
}

#[test]
fn ways_tried_counts_rip_up_ways() {
    for (drawing, _) in [clear(), crowded()] {
        let board = board_of(&drawing);
        let engines: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &MAZE];
        // The (engine, sequencer) pairs tried every way.
        let pairs = engines
            .iter()
            .flat_map(|e| sequencers().iter().map(move |s| (*e, *s)))
            .filter(|(e, s)| {
                s.applies(board.layer_count.max(1) as usize)
                    && (s.paint(board).is_none() || e.can().steer)
            })
            .count();
        assert_eq!(ways_tried(board, &engines, true), 2 * pairs);
        let one: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
        assert_eq!(
            ways_tried(board, &one, true),
            2 * ways_tried(board, &one, false)
        );
    }
}
