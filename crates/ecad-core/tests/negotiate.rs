//! PathFinder (R13): every connection routed on Maze's grid at once, ways
//! sharing room at a price that rises each round until they settle, then
//! laid one by one.

mod common;

use common::*;
use ecad_core::band::Style;
use ecad_core::engine::{negotiate, Ask, Job, Rounds, RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::route::Router;
use ecad_core::suggest::{candidates_every, put, setup, suggest_negotiated, Negotiated, Request};
use ecad_core::topo::Steer;
use ecad_core::{CopperLayer, Pt};

fn maze() -> Steer<'static> {
    Steer {
        engine: Some(&MAZE),
        ..Steer::default()
    }
}

fn negotiated(
    drawing: &ecad_core::model::Drawing,
    footprints: &std::collections::HashMap<String, ecad_core::footprint::Footprint>,
) -> Negotiated {
    let wanted = wanted(drawing, footprints);
    suggest_negotiated(drawing, footprints, &wanted, None, &mut || true).unwrap()
}

/// The rounds alone on the board in `drawing` (with no pours), as
/// `suggest_negotiated` runs them.
fn rounds(
    drawing: &ecad_core::model::Drawing,
    footprints: &std::collections::HashMap<String, ecad_core::footprint::Footprint>,
) -> Rounds {
    let router = Router::new(drawing, footprints).unwrap();
    let setup = setup(drawing).unwrap();
    let asks: Vec<Ask> = wanted(drawing, footprints)
        .iter()
        .map(|(from, to)| Ask {
            request: Request {
                from: from.at,
                from_layers: None,
                to: to.at,
                to_layers: None,
                width: None,
            },
            pour: None,
        })
        .collect();
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    negotiate(&job, &asks, &|| true, &mut |_| true).unwrap()
}

/// The length of a laying's tracks, millimetres.
fn length(laying: &ecad_core::laid::Laying) -> f64 {
    laying
        .tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum()
}

#[test]
fn pathfinder_routes_what_the_order_blocked() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 2);
    let first = plain(&drawing, &footprints, &wanted, Steer::default());
    assert_eq!(routed(&first), 1, "{first:?}");
    let found = suggest_negotiated(&drawing, &footprints, &wanted, None, &mut || true).unwrap();
    assert_eq!(routed(&found.suggestions), 2, "{:?}", found.suggestions);
    assert_eq!(found.fighting, 0);
    assert!((3..=12).contains(&found.rounds), "{}", found.rounds);
    let rounds = rounds(&drawing, &footprints);
    assert_eq!(rounds.rounds, found.rounds);
    assert_eq!(rounds.fights.first(), Some(&2), "{:?}", rounds.fights);
    assert_eq!(rounds.fights.last(), Some(&0), "{:?}", rounds.fights);
    let mut laid = drawing.clone();
    for s in &found.suggestions {
        put(&mut laid, s.result.as_ref().unwrap());
    }
    assert_eq!(errors(&laid, &footprints), Vec::<String>::new());
    // The short one kept its way: the long one gave way round its pad.
    let short = &found.suggestions[0];
    let straight = short.from.at.distance(short.to.at);
    let laying = short.result.as_ref().unwrap();
    assert!(
        length(laying) < 1.3 * straight,
        "{} against {straight}",
        length(laying)
    );
}

#[test]
fn pathfinder_lays_one_and_says_where_the_other_fought() {
    let (drawing, footprints) = both_inside();
    let found = negotiated(&drawing, &footprints);
    assert_eq!(routed(&found.suggestions), 1, "{:?}", found.suggestions);
    let why = found
        .suggestions
        .iter()
        .find_map(|s| s.result.as_ref().err())
        .unwrap();
    assert!(why.at.unwrap().distance(GAP) < 1.5, "{why:?}");
    assert!(why.reason.contains("rounds"), "{}", why.reason);
    assert_eq!(found.fighting, 2);
    assert!(
        found.rounds < ecad_core::tuning::current().negotiate.rounds,
        "{}",
        found.rounds
    );
}

#[test]
fn pathfinder_routes_no_fewer_than_maze_shortest_first() {
    for (drawing, footprints) in [crowded(), both_inside(), clear()] {
        let wanted = wanted(&drawing, &footprints);
        let by_maze = plain(&drawing, &footprints, &wanted, maze());
        let found = negotiated(&drawing, &footprints);
        assert!(routed(&found.suggestions) >= routed(&by_maze));
    }
}

#[test]
fn pathfinder_joins_through_the_pour_as_suggest_does() {
    let (a, b) = (Pt::new(10.0, 20.0), Pt::new(50.0, 20.0));
    let drawing = pour_board(&[(SMD, a), (SMD, b)], true, Vec::new());
    let footprints = pour_footprints();
    let wanted = wanted(&drawing, &footprints);
    let by_maze = plain(&drawing, &footprints, &wanted, maze());
    let found = negotiated(&drawing, &footprints);
    assert_eq!(copper(&found.suggestions), copper(&by_maze));
    assert_eq!(found.rounds, 1);
    let laying = found.suggestions[0].result.as_ref().unwrap();
    assert!(length(laying) < 4.0, "no track across: {}", length(laying));
}

#[test]
fn pathfinder_settles_in_one_round_on_a_clear_board() {
    let (drawing, footprints) = clear();
    let found = negotiated(&drawing, &footprints);
    assert_eq!(found.suggestions.len(), 1);
    assert_eq!(routed(&found.suggestions), 1);
    assert_eq!(found.rounds, 1);
    assert_eq!(found.fighting, 0);
}

#[test]
fn pathfinder_says_why_when_there_is_no_way() {
    let (drawing, footprints) = walled_off();
    let found = negotiated(&drawing, &footprints);
    assert_eq!(found.suggestions.len(), 1);
    let why = found.suggestions[0].result.as_ref().unwrap_err();
    assert!(!why.reason.is_empty());
    assert!(!why.reason.contains("rounds"), "{}", why.reason);
    assert_eq!(found.rounds, 1);
}

#[test]
fn pathfinder_is_the_same_twice() {
    let (drawing, footprints) = crowded();
    let once = negotiated(&drawing, &footprints);
    let twice = negotiated(&drawing, &footprints);
    assert_eq!(copper(&once.suggestions), copper(&twice.suggestions));
}

#[test]
fn pathfinder_stops_when_asked() {
    let (drawing, footprints) = crowded();
    let wanted = wanted(&drawing, &footprints);
    let mut calls = 0;
    let found = suggest_negotiated(&drawing, &footprints, &wanted, None, &mut || {
        calls += 1;
        calls < 3
    });
    assert_eq!(found, None);
    assert_eq!(calls, 3);
}

#[test]
fn best_of_all_adds_pathfinder_only_where_nothing_routed_everything() {
    let engines: [&'static dyn RouteEngine; 1] = [&TOPOLOGICAL];
    let every = |(drawing, footprints): (_, _)| {
        let wanted = wanted(&drawing, &footprints);
        let found = candidates_every(
            &drawing,
            &footprints,
            &wanted,
            &engines,
            None,
            &mut || true,
            &mut |_| {},
        );
        (drawing, footprints, found)
    };
    for board in [clear(), crowded()] {
        let (_, _, found) = every(board);
        assert!(found.iter().all(|c| c.name != "PathFinder"));
    }
    let (drawing, footprints, found) = every(both_inside());
    let ours = negotiated(&drawing, &footprints);
    assert!(
        found
            .iter()
            .any(|c| c.name == "PathFinder" || copper(&c.suggestions) == copper(&ours.suggestions)),
        "{:?}",
        found.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
}

#[test]
fn ways_of_one_net_share_a_via() {
    // From a top pad to two on the bottom: both want a via in one place.
    let (a, b, c) = (
        Pt::new(10.0, 20.0),
        Pt::new(40.0, 19.0),
        Pt::new(40.0, 21.5),
    );
    let mut drawing = pour_board(&[(SMD, a), (SMD, b), (SMD, c)], false, Vec::new());
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    for placement in &mut board.placements[1..] {
        placement.side = Some(CopperLayer::Bottom);
    }
    let footprints = pour_footprints();
    let ends: Vec<_> = wanted(&drawing, &footprints)
        .into_iter()
        .flat_map(|(from, to)| [from, to])
        .collect();
    let end = |at: Pt| ends.iter().find(|e| e.at.distance(at) < 1e-6).unwrap();
    let pairs = [b, c].map(|to| (end(a).clone(), end(to).clone()));
    let found = suggest_negotiated(&drawing, &footprints, &pairs, None, &mut || true).unwrap();
    assert_eq!(routed(&found.suggestions), 2, "{:?}", found.suggestions);
    for s in &found.suggestions {
        put(&mut drawing, s.result.as_ref().unwrap());
    }
    assert_eq!(errors(&drawing, &footprints), Vec::<String>::new());
    assert_eq!(wanted(&drawing, &footprints), Vec::new(), "all joined");
    let board = board_of(&drawing);
    assert_eq!(board.vias.len(), 1, "{:?}", board.vias);
    assert!(board.routes.iter().all(|route| route.intact(board)));
}

#[test]
fn pathfinder_stops_when_its_rounds_stop_helping() {
    // Two ways through a gap with room for one: they fight for ever.
    let (drawing, footprints) = both_inside();
    let fights = rounds(&drawing, &footprints).fights;
    // Counted from round 12, where the price is high enough to part them
    // if anything will: `crowded()` is still fighting in round 9.
    assert_eq!(fights, vec![2; 16]);
}
