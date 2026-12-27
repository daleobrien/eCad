//! Rip-up and retry (R11): a connection the order left unrouted takes up
//! the routes laid before it in the same run, routes first, and they're
//! laid again after it; kept only when every one routes again.
//!
//! The boards here have one copper layer and a pocket in a corner, walled
//! off by rows of pads on no net. Its only way out is a gap at the
//! pocket's corner that fits one track.

mod common;

use std::collections::HashMap;

use common::*;
use ecad_core::board::Track;
use ecad_core::engine::{
    sequencers, BandShaper, Can, Finder, Job, RouteEngine, Staged, MAZE, TOPOLOGICAL,
};
use ecad_core::footprint::Footprint;
use ecad_core::model::{Drawing, Size};
use ecad_core::suggest::{
    best_first, candidates_every, put, suggest_rip_up, ways_tried, Suggestion, BUS_SHARE,
    MCTS_SHARE, MEND_SHARE, PATHFINDER_SHARE, RE_LAY_SHARE,
};
use ecad_core::topo::{Map, NoWay, Plan, Steer};
use ecad_core::{Board, CopperLayer, Pt};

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

/// How many connections cross [`many_gaps`] from edge to edge: more than one
/// try takes up.
const CROSSING: usize = 5;

/// A board 40 mm across with a wall down its middle and a gap in it every 3
/// mm, each for one track. Connections from edge to edge take the gap
/// nearest each, all but the bottom one, and shut a last connection in above
/// them: its only way is the top gap, and then each of the others must take
/// the next one's.
fn many_gaps() -> (Drawing, HashMap<String, Footprint>) {
    let gap = |k: usize| 3.0 + 3.0 * k as f64;
    let top = gap(CROSSING);
    let mut ends: Vec<(Pt, Pt)> = (1..=CROSSING)
        .map(|k| gap(k) - 1.0)
        .map(|y| (Pt::new(1.0, y), Pt::new(39.0, y)))
        .collect();
    ends.push((Pt::new(3.0, top + 1.5), Pt::new(37.0, top + 1.5)));
    let (mut drawing, mut footprints) = walled_with(&ends);
    let mut ys = vec![0.5, 1.15, 2.15, top + 0.85, top + 1.85, top + 2.5];
    for k in 0..CROSSING {
        ys.extend([gap(k) + 0.85, gap(k) + 1.5, gap(k) + 2.15]);
    }
    let wall = ys.iter().enumerate();
    let pads = wall.map(|(i, y)| pad(100 + i as i32, Pt::new(0.0, *y), 0.9));
    footprints.get_mut("TOP").unwrap().pads = pads.collect();
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.outline = Board::rectangle(Size::new(40.0, top + 3.0), Pt::ORIGIN);
    board.placements.retain(|p| p.footprint != "SIDE");
    for p in &mut board.placements {
        if p.footprint == "TOP" {
            p.offset = Pt::new(20.0, 0.0);
        }
    }
    (drawing, footprints)
}

#[test]
fn a_route_taken_up_may_take_up_another_in_its_way() {
    let (drawing, footprints) = many_gaps();
    let mut wanted = wanted(&drawing, &footprints);
    // Those from edge to edge, then the one shut in, which is the highest.
    wanted.sort_by(|a, b| a.0.at.y.total_cmp(&b.0.at.y));
    let steer = Steer::default().with_engine(Some(&MAZE));
    let first = plain(&drawing, &footprints, &wanted, steer);
    let went =
        |found: &[Suggestion]| -> Vec<bool> { found.iter().map(|s| s.result.is_ok()).collect() };
    assert_eq!(went(&first), [true, true, true, true, true, false]);
    let found = suggest_rip_up(&drawing, &footprints, &wanted, steer, &mut || true).unwrap();
    assert_eq!(routed(&found), CROSSING + 1, "{found:?}");
    let mut laid = drawing.clone();
    for s in &found {
        put(&mut laid, s.result.as_ref().unwrap());
    }
    assert_eq!(errors(&laid, &footprints), Vec::<String>::new());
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
    // Only what it tries at full width.
    let drawing = full_width(drawing);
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

#[test]
fn best_of_all_adds_a_rip_up_twin_only_where_something_failed() {
    let engines: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
    let (drawing, footprints) = clear();
    let found = candidates_every(
        &drawing,
        &footprints,
        &wanted(&drawing, &footprints),
        &engines,
        None,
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
        None,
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
        assert_eq!(
            ways_tried(board, &engines, true),
            2 * pairs + BUS_SHARE + PATHFINDER_SHARE + MCTS_SHARE + MEND_SHARE + RE_LAY_SHARE
        );
        let one: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
        assert_eq!(
            ways_tried(board, &one, true),
            2 * ways_tried(board, &one, false)
                + BUS_SHARE
                + PATHFINDER_SHARE
                + MCTS_SHARE
                + MEND_SHARE
                + RE_LAY_SHARE
        );
    }
}
