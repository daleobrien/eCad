//! Tree search (R15): the connections the best way left unrouted and the
//! routes it laid in their way are laid again in the order, and by the
//! engine, a small Monte Carlo tree search picks; the rest kept as they
//! were.
//!
//! The boards are R11's walled boards: one copper layer and a pocket in
//! a corner whose only way out is a gap that fits one track.

mod common;

use std::collections::HashMap;

use common::*;
use ecad_core::connections::End;
use ecad_core::engine::{RouteEngine, Sequencer, ShortestFirst, MAZE, TOPOLOGICAL};
use ecad_core::footprint::Footprint;
use ecad_core::model::Drawing;
use ecad_core::suggest::{
    best_first, candidates_every, put, suggest_mcts, suggest_rip_up, Searched, Suggestion,
    MCTS_SHARE,
};
use ecad_core::topo::Steer;

const BOTH: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &MAZE];
const TOPO: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];

/// Tree search from plain Shortest first on Topological.
fn search(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    budget: usize,
) -> (Vec<Suggestion>, Searched) {
    let best = plain(drawing, footprints, wanted, Steer::default());
    let found = suggest_mcts(
        drawing,
        footprints,
        wanted,
        &[&best],
        engines,
        None,
        budget,
        &mut || true,
    )
    .unwrap();
    (best, found)
}

fn laid_errors(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    found: &[Suggestion],
) -> Vec<String> {
    let mut laid = drawing.clone();
    for s in found {
        if let Ok(laying) = &s.result {
            put(&mut laid, laying);
        }
    }
    errors(&laid, footprints)
}

#[test]
fn one_rollout_lays_what_rip_up_lays() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    let (_, found) = search(&drawing, &footprints, &wanted, &TOPO, 1);
    assert_eq!(found.rollouts, 1);
    assert_eq!(found.routings, 2);
    assert_eq!(found.knot, 2);
    assert_eq!(routed(&found.suggestions), 2, "{found:?}");
    let ripped = suggest_rip_up(
        &drawing,
        &footprints,
        &wanted,
        Steer::default(),
        &mut || true,
    )
    .unwrap();
    assert_eq!(copper(&found.suggestions), copper(&ripped));
    assert_eq!(
        laid_errors(&drawing, &footprints, &found.suggestions),
        Vec::<String>::new()
    );
}

#[test]
fn tree_search_leaves_the_rest_as_they_were() {
    let (drawing, footprints) = crowded_and_far();
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 3);
    let (best, found) = search(&drawing, &footprints, &wanted, &TOPO, 12);
    assert_eq!(routed(&best), 2, "{best:?}");
    assert_eq!(routed(&found.suggestions), 3, "{found:?}");
    assert_eq!(found.knot, 2);
    // The far connection is laid first, shortest first.
    let far = |s: &[Suggestion]| s[0].result.clone().unwrap();
    let (was, now) = (far(&best), far(&found.suggestions));
    assert_eq!(
        was.tracks
            .iter()
            .map(|t| (t.id, t.points.clone()))
            .collect::<Vec<_>>(),
        now.tracks
            .iter()
            .map(|t| (t.id, t.points.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        laid_errors(&drawing, &footprints, &found.suggestions),
        Vec::<String>::new()
    );
}

#[test]
fn tree_search_tries_every_way_when_the_budget_allows() {
    let (drawing, footprints) = both_inside();
    // Only what it tries at full width.
    let drawing = full_width(drawing);
    let wanted = wanted(&drawing, &footprints);
    let (_, found) = search(&drawing, &footprints, &wanted, &BOTH, 100);
    assert_eq!(found.knot, 2);
    assert!(found.exhausted);
    // 4 first steps with a rollout of 1 each, then 8 second steps.
    assert_eq!(found.routings, 16);
    assert_eq!(found.rollouts, 12);
    assert_eq!(routed(&found.suggestions), 1);
}

#[test]
fn tree_search_keeps_to_its_budget() {
    let (drawing, footprints) = both_inside();
    // Only what it tries at full width.
    let drawing = full_width(drawing);
    let wanted = wanted(&drawing, &footprints);
    let (_, found) = search(&drawing, &footprints, &wanted, &BOTH, 5);
    // The third rollout finishes.
    assert_eq!(found.routings, 6);
    assert_eq!(found.rollouts, 3);
    assert!(!found.exhausted);
}

#[test]
fn tree_search_has_nothing_to_do_where_everything_routed() {
    let (drawing, footprints) = clear();
    let wanted = wanted(&drawing, &footprints);
    let best = plain(&drawing, &footprints, &wanted, Steer::default());
    let mut calls = 0;
    let found = suggest_mcts(
        &drawing,
        &footprints,
        &wanted,
        &[&best],
        &BOTH,
        None,
        12,
        &mut || {
            calls += 1;
            true
        },
    )
    .unwrap();
    assert_eq!(found.knot, 0);
    assert_eq!(found.rollouts, 0);
    assert_eq!(found.routings, 0);
    assert_eq!(copper(&found.suggestions), copper(&best));
    assert_eq!(calls, 0);
}

#[test]
fn tree_search_is_the_same_twice() {
    for (drawing, footprints) in [crowded_and_far(), both_inside()] {
        let wanted = wanted(&drawing, &footprints);
        let (_, a) = search(&drawing, &footprints, &wanted, &BOTH, 12);
        let (_, b) = search(&drawing, &footprints, &wanted, &BOTH, 12);
        assert_eq!(copper(&a.suggestions), copper(&b.suggestions));
        assert_eq!(a.rollouts, b.rollouts);
        assert_eq!(a.routings, b.routings);
    }
}

#[test]
fn tree_search_stops_when_asked() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    let best = plain(&drawing, &footprints, &wanted, Steer::default());
    let mut calls = 0;
    let found = suggest_mcts(
        &drawing,
        &footprints,
        &wanted,
        &[&best],
        &TOPO,
        None,
        8,
        &mut || {
            calls += 1;
            calls < 2
        },
    );
    assert_eq!(found, None);
    assert_eq!(calls, 2);
}

#[test]
fn best_of_all_adds_tree_search_only_where_the_order_decided() {
    let every = |drawing: &Drawing, footprints: &HashMap<String, Footprint>| {
        candidates_every(
            drawing,
            footprints,
            &wanted(drawing, footprints),
            &TOPO,
            None,
            &mut || true,
            &mut |_| {},
        )
    };
    for (drawing, footprints) in [clear(), crowded()] {
        let found = every(&drawing, &footprints);
        assert!(!found.is_empty());
        assert!(found.iter().all(|c| c.name != "Tree search"));
    }
    let (drawing, footprints) = both_inside();
    let found = every(&drawing, &footprints);
    let others: Vec<_> = found.iter().filter(|c| c.name != "Tree search").collect();
    let ranked = best_first(&others.iter().map(|c| (*c).clone()).collect::<Vec<_>>());
    let tried: Vec<&[Suggestion]> = ranked
        .iter()
        .map(|&i| others[i].suggestions.as_slice())
        .collect();
    let wanted = wanted(&drawing, &footprints);
    let order = ShortestFirst.order(board_of(&drawing), &wanted);
    let searched = suggest_mcts(
        &drawing,
        &footprints,
        &order,
        &tried,
        &TOPO,
        None,
        MCTS_SHARE * 2,
        &mut || true,
    )
    .unwrap();
    assert!(searched.rollouts > 0);
    let mine = copper(&searched.suggestions);
    assert!(
        found.iter().any(|c| copper(&c.suggestions) == mine),
        "{:?}",
        found.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
}
