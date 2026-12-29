//! Tracks kept to 90°: every engine, Route and Improve lay level and upright
//! pieces only, by the board's rules, and so do moves and pushing aside; what
//! has no such way is left open.

mod common;

use std::collections::HashSet;

use common::*;
use ecad_core::band::Style;
use ecad_core::engine::engines;
use ecad_core::laid::settle;
use ecad_core::model::Drawing;
use ecad_core::route::Router;
use ecad_core::rules::set_board_style;
use ecad_core::shove::{shove, Pushable};
use ecad_core::suggest::{
    best_first, candidates_every, improve, lay, put, route_along, setup, Improve, Request,
};
use ecad_core::topo::Steer;
use ecad_core::Pt;

fn slanting(drawing: &Drawing) -> usize {
    let tracks = &board_of(drawing).tracks;
    tracks
        .iter()
        .filter(|t| !Style::Square.allows(&t.points))
        .count()
}

#[test]
fn every_engine_goes_square_through_a_tight_gap() {
    let (mut drawing, footprints) = crowded();
    set_board_style(&mut drawing, Style::Square);
    // The long one alone: it can only leave the pocket by the gap.
    let long: Vec<_> = wanted(&drawing, &footprints).into_iter().skip(1).collect();
    for engine in engines() {
        let steer = Steer::default().with_engine(Some(*engine));
        let found = plain(&drawing, &footprints, &long, steer);
        assert_eq!(routed(&found), 1, "{}", engine.name());
        let mut done = drawing.clone();
        for s in &found {
            put(&mut done, s.result.as_ref().unwrap());
        }
        assert_eq!(slanting(&done), 0, "{}", engine.name());
        assert!(errors(&done, &footprints).is_empty(), "{}", engine.name());
    }
}

#[test]
fn route_and_improve_stay_square() {
    let (mut drawing, footprints) = crowded_and_far();
    set_board_style(&mut drawing, Style::Square);
    let wanted = wanted(&drawing, &footprints);
    let ways = candidates_every(
        &drawing,
        &footprints,
        &wanted,
        engines(),
        None,
        &mut || true,
        &mut |_| {},
    );
    for way in &ways {
        let mut on = drawing.clone();
        lay(&mut on, &way.suggestions);
        assert_eq!(slanting(&on), 0, "{}", way.name);
    }
    lay(&mut drawing, &ways[best_first(&ways)[0]].suggestions);
    let ask = Improve {
        drawing: &drawing,
        footprints: &footprints,
        engines: engines(),
        budget: 60,
        finish: false,
        from: None,
        shorten: None,
        clear: false,
        scope: None,
    };
    let done = improve(ask, &mut || true, &mut |_| {}).unwrap();
    assert_eq!(slanting(&done.drawing), 0);
    assert!(errors(&done.drawing, &footprints).is_empty());
}

#[test]
fn a_route_follows_a_move_square() {
    let (mut drawing, footprints) = clear();
    set_board_style(&mut drawing, Style::Square);
    let wanted = wanted(&drawing, &footprints);
    for s in plain(&drawing, &footprints, &wanted, Steer::default()) {
        put(&mut drawing, &s.result.unwrap());
    }
    let ids = HashSet::from([board_of(&drawing).placements[1].id]);
    // Off to one side, at neither 0, 45 nor 90° from the other.
    assert!(board_mut(&mut drawing).move_items(&ids, Pt::new(3.0, 7.0)));
    let reflow = settle(&mut drawing, &footprints, &ids);
    assert_eq!((reflow.laid.len(), reflow.left.len()), (1, 0));
    assert_eq!(slanting(&drawing), 0);
    assert!(errors(&drawing, &footprints).is_empty());
}

#[test]
fn a_square_track_pushed_aside_stays_square() {
    let (mut drawing, footprints) = beside();
    for route in &mut board_mut(&mut drawing).routes {
        route.style = Style::Square;
    }
    assert_eq!(slanting(&drawing), 0);
    let track = new_track();
    let router = Router::new(&drawing, &footprints).unwrap();
    let shoved = shove(
        board_of(&drawing),
        &router,
        router.start_at(track.points[0], track.layer),
        (std::slice::from_ref(&track), &[]),
        &Pushable::of(&drawing, &footprints),
    )
    .unwrap();
    assert_eq!(shoved.tracks.len(), 1);
    let points = &shoved.tracks[0].points;
    assert!(Style::Square.allows(points), "{points:?}");
}

#[test]
fn a_connection_with_only_a_slanting_way_is_left_open() {
    // A channel at 45°, a track wide and the gaps, from pad to pad.
    let (mut drawing, footprints) = clear();
    let board = board_mut(&mut drawing);
    board.layer_count = 1;
    board.placements[1].offset = board.placements[0].offset + Pt::new(10.0, 10.0);
    let (a, b) = (board.placements[0].offset, board.placements[1].offset);
    let (out, on) = (Pt::new(-0.8, 0.8), Pt::new(0.8, 0.8));
    let ends = [a - on, b + on];
    board.outline = vec![ends[0] - out, ends[1] - out, ends[1] + out, ends[0] + out];
    let router = Router::new(&drawing, &footprints).unwrap();
    let setup = setup(&drawing).unwrap();
    let request = Request {
        from: a,
        from_layers: None,
        to: b,
        to_layers: None,
        width: None,
    };
    for engine in engines() {
        let steer = || Steer::default().with_engine(Some(*engine));
        let way = |style| route_along(&router, &setup, move |_| style, request, steer());
        assert!(way(Style::Diagonal).is_ok(), "{}", engine.name());
        assert!(way(Style::Square).is_err(), "{}", engine.name());
    }
}
