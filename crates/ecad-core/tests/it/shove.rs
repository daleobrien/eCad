//! Push and shove (R16): other nets' tracks and vias, however they were
//! placed, pushed aside for a new track by the router's rules, with Design
//! Check after; pads never move.

use std::collections::{HashMap, HashSet};

use crate::common::*;
use ecad_core::band::Style;
use ecad_core::checks::check_shove;
use ecad_core::connections::Connections;
use ecad_core::footprint::Footprint;
use ecad_core::laid::{lay_drawn, reflow_routes};
use ecad_core::model::Drawing;
use ecad_core::net_props::NetProps;
use ecad_core::route::Router;
use ecad_core::shove::{shove, Pushable, Shoved};
use ecad_core::suggest::{put, Why};
use ecad_core::{BoardCopper, CopperLayer, Pt, Track};
use uuid::Uuid;

/// `track` shoved onto the board in `drawing`, from the copper at its
/// first corner.
fn push(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    track: &Track,
) -> Result<Shoved, Why> {
    let router = Router::new(drawing, footprints).unwrap();
    let start = router.start_at(track.points[0], track.layer);
    let may = Pushable::of(drawing, footprints);
    shove(
        board_of(drawing),
        &router,
        start,
        (std::slice::from_ref(track), &[]),
        &may,
    )
}

/// `shoved` and `track` put on the board.
fn put_all(drawing: &mut Drawing, shoved: &Shoved, track: &Track) {
    let board = board_mut(drawing);
    board.apply_shove(shoved);
    board.tracks.push(track.clone());
}

/// The connections still to route, by their ends.
fn to_route(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(Pt, Pt)> {
    Connections::new(&BoardCopper::new(drawing, footprints))
        .list
        .iter()
        .map(|c| (c.from.at, c.to.at))
        .collect()
}

/// Whether every piece of `points` is level, upright or 45°.
fn octagonal(points: &[Pt]) -> bool {
    points.windows(2).all(|w| {
        let (dx, dy) = ((w[1].x - w[0].x).abs(), (w[1].y - w[0].y).abs());
        dx < 1e-6 || dy < 1e-6 || (dx - dy).abs() < 1e-6
    })
}

/// The id of the placement at `at`.
fn placement_at(drawing: &Drawing, at: Pt) -> Uuid {
    board_of(drawing)
        .placements
        .iter()
        .find(|p| p.offset.distance(at) < 1e-9)
        .unwrap()
        .id
}

/// Move the placement at `at` by `by`.
fn move_part(drawing: &mut Drawing, at: Pt, by: Pt) -> HashSet<Uuid> {
    let id = placement_at(drawing, at);
    let board = board_mut(drawing);
    let placement = board.placements.iter_mut().find(|p| p.id == id).unwrap();
    placement.offset += by;
    HashSet::from([id])
}

#[test]
fn a_track_pushes_a_neighbour_aside() {
    let (mut drawing, footprints) = beside();
    let before = to_route(&drawing, &footprints);
    let a = board_of(&drawing).tracks[0].clone();
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.tracks.len(), 1);
    assert!(shoved.vias.is_empty());
    assert_eq!(shoved.depth, 1);
    assert!(shoved.most > 0.2 && shoved.most < 0.5, "{}", shoved.most);
    assert_eq!(shoved.note(), "Pushes a track aside");
    let moved = &shoved.tracks[0];
    assert_eq!(moved.id, a.id);
    assert_eq!(moved.layer, a.layer);
    assert_eq!(moved.width, a.width);
    assert_eq!(moved.points.first(), a.points.first());
    assert_eq!(moved.points.last(), a.points.last());
    assert!(octagonal(&moved.points), "{:?}", moved.points);
    // Hugged round the new track: one jog out and one back, by the new
    // track's level run, the rest of A where it was.
    assert_eq!(moved.points.len(), 6, "{:?}", moved.points);
    for p in &moved.points[1..5] {
        assert!(p.x > 18.0 && p.x < 42.0, "{:?}", moved.points);
    }
    check_shove(
        &drawing,
        &footprints,
        &shoved,
        (std::slice::from_ref(&track), &[]),
    )
    .unwrap();
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
    let board = board_of(&drawing);
    assert_eq!(board.routes.len(), 1);
    assert!(board.routes[0].intact(board));
    let b = (Pt::new(10.0, 15.0), Pt::new(50.0, 15.0));
    let less_b: Vec<(Pt, Pt)> = before
        .into_iter()
        .filter(|c| *c != b && *c != (b.1, b.0))
        .collect();
    assert_eq!(to_route(&drawing, &footprints), less_b);
}

#[test]
fn a_via_is_pushed_and_its_tracks_follow() {
    let (mut drawing, footprints) = beside_a_via();
    let was = board_of(&drawing).vias[0].clone();
    let track = over_the_via();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.vias.len(), 1);
    let via = &shoved.vias[0];
    assert_eq!(via.id, was.id);
    let moved = via.at.distance(was.at);
    assert!(moved > 0.0 && moved < 1.0, "{moved}");
    // Away from the new track, which runs above it.
    assert!(via.at.y > was.at.y);
    assert_eq!(shoved.tracks.len(), 2);
    for t in &shoved.tracks {
        let ends = [t.points[0], t.points[t.points.len() - 1]];
        assert!(ends.iter().any(|p| p.distance(via.at) < 1e-6), "{t:?}");
    }
    check_shove(
        &drawing,
        &footprints,
        &shoved,
        (std::slice::from_ref(&track), &[]),
    )
    .unwrap();
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
    // A's pads still joined: only nothing is left to route.
    assert!(to_route(&drawing, &footprints).is_empty());
}

#[test]
fn a_pad_is_never_moved() {
    let (mut drawing, footprints) = beside_pads();
    let r5 = part("R", 5, "PAD", Pt::new(0.0, 200.0));
    let at = Pt::new(30.0, 25.0);
    board_mut(&mut drawing)
        .placements
        .push(placement(&r5, "PAD", at));
    drawing.pages[0].parts.push(r5);
    let why = push(&drawing, &footprints, &new_track()).unwrap_err();
    assert!(why.reason.ends_with("pads don't move"), "{}", why.reason);
    assert_eq!(why.at, Some(at));
}

#[test]
fn a_shove_that_breaks_a_rule_is_refused() {
    let (mut drawing, footprints) = beside();
    drawing.set_net_props(
        "A",
        NetProps {
            length: Some(40.1),
            ..NetProps::default()
        },
    );
    let before = board_of(&drawing).clone();
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    let why = check_shove(
        &drawing,
        &footprints,
        &shoved,
        (std::slice::from_ref(&track), &[]),
    )
    .unwrap_err();
    assert!(
        why.reason.starts_with("Pushing aside would break a rule: "),
        "{}",
        why.reason
    );
    assert!(why.reason.contains("A is routed"), "{}", why.reason);
    assert_eq!(*board_of(&drawing), before);
}

#[test]
fn a_pinned_route_is_pushed() {
    // A laid route given a corner by hand: its record kept (pinned) or
    // forgotten, its copper moves either way, with no record made again.
    for forget in [false, true] {
        let (mut drawing, footprints) = beside();
        let board = board_mut(&mut drawing);
        board.tracks[0].points = vec![
            Pt::new(10.0, 25.0),
            Pt::new(30.0, 25.01),
            Pt::new(50.0, 25.0),
        ];
        if forget {
            board.forget_pinned_routes();
            assert!(board.routes.is_empty());
        }
        let id = board.tracks[0].id;
        let track = new_track();
        let shoved = push(&drawing, &footprints, &track).unwrap();
        assert_eq!(shoved.tracks.len(), 1);
        assert_eq!(shoved.tracks[0].id, id);
        assert!(shoved.routes.is_empty());
        check_shove(
            &drawing,
            &footprints,
            &shoved,
            (std::slice::from_ref(&track), &[]),
        )
        .unwrap();
        put_all(&mut drawing, &shoved, &track);
        assert!(errors(&drawing, &footprints).is_empty());
    }
}

#[test]
fn a_hand_drawn_track_is_pushed() {
    let (mut drawing, footprints) = beside_pads();
    let a = Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(10.0, 25.0), Pt::new(50.0, 25.0)],
    );
    board_mut(&mut drawing).tracks.push(a.clone());
    let before = to_route(&drawing, &footprints);
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.tracks.len(), 1);
    assert!(shoved.routes.is_empty());
    let moved = &shoved.tracks[0];
    assert_eq!(moved.id, a.id);
    assert_eq!(moved.points.first(), a.points.first());
    assert_eq!(moved.points.last(), a.points.last());
    assert!(octagonal(&moved.points), "{:?}", moved.points);
    check_shove(
        &drawing,
        &footprints,
        &shoved,
        (std::slice::from_ref(&track), &[]),
    )
    .unwrap();
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
    assert!(board_of(&drawing).routes.is_empty());
    // A still joins its pads: only B is gone from what's left to route.
    assert_eq!(to_route(&drawing, &footprints).len(), before.len() - 1);
}

#[test]
fn a_via_placed_by_hand_is_pushed() {
    // A's tracks and the via between them with no record, as the Route
    // tool's V leaves a via.
    let (mut drawing, footprints) = beside_a_via();
    board_mut(&mut drawing).routes.clear();
    let was = board_of(&drawing).vias[0].clone();
    let track = over_the_via();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.vias.len(), 1);
    let via = &shoved.vias[0];
    assert_eq!(via.id, was.id);
    assert!(via.at.y > was.at.y);
    assert_eq!(shoved.tracks.len(), 2);
    for t in &shoved.tracks {
        let ends = [t.points[0], t.points[t.points.len() - 1]];
        assert!(ends.iter().any(|p| p.distance(via.at) < 1e-6), "{t:?}");
    }
    assert!(shoved.routes.is_empty());
    check_shove(
        &drawing,
        &footprints,
        &shoved,
        (std::slice::from_ref(&track), &[]),
    )
    .unwrap();
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
    assert!(to_route(&drawing, &footprints).is_empty());
}

#[test]
fn copper_met_away_from_its_ends_stays() {
    // A hand-drawn stub of A's net ending on the middle of A's track: A
    // can't move without leaving it behind.
    let (mut drawing, footprints) = beside();
    board_mut(&mut drawing).tracks.push(Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(30.0, 25.0), Pt::new(30.0, 30.0)],
    ));
    let why = push(&drawing, &footprints, &new_track()).unwrap_err();
    assert!(
        why.reason.ends_with("other copper meets it there"),
        "{}",
        why.reason
    );
}

#[test]
fn the_cascade_stops_three_deep() {
    let (mut drawing, footprints) = stacked(3);
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.depth, 3);
    assert_eq!(shoved.tracks.len(), 3);
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
    let (drawing, footprints) = stacked(4);
    let why = push(&drawing, &footprints, &new_track()).unwrap_err();
    assert!(why.reason.contains("more than 3 deep"), "{}", why.reason);
}

#[test]
fn a_crossing_track_is_not_pushed() {
    let (drawing, footprints) = beside();
    let track = Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(30.0, 20.0), Pt::new(30.0, 30.0)],
    );
    let why = push(&drawing, &footprints, &track).unwrap_err();
    assert!(why.reason.contains("would cross"), "{}", why.reason);
}

#[test]
fn nothing_moves_where_there_is_room() {
    let (drawing, footprints) = beside();
    let shoved = push(&drawing, &footprints, &new_track_at(24.0)).unwrap();
    assert!(shoved.is_empty());
    assert_eq!(shoved.depth, 0);
}

#[test]
fn a_shove_is_the_same_twice() {
    let (drawing, footprints) = stacked(3);
    let track = new_track();
    let first = push(&drawing, &footprints, &track).unwrap();
    let second = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(first, second);
}

#[test]
fn a_shoved_route_still_reflows() {
    let (mut drawing, footprints) = beside();
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    put_all(&mut drawing, &shoved, &track);
    let id = board_of(&drawing).routes[0].id;
    let moved = move_part(&mut drawing, Pt::new(50.0, 25.0), Pt::new(1.0, 0.0));
    let reflowed = reflow_routes(&drawing, &footprints, &moved);
    assert!(reflowed.iter().any(|r| r.old.id == id));
}

/// [`beside_pads`] with A drawn with the Route tool, its track `id`.
fn drawn_beside(id: Uuid) -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = beside_pads();
    let router = Router::new(&drawing, &footprints).unwrap();
    let from = Pt::new(10.0, 25.0);
    let start = router.start_at(from, CopperLayer::Top);
    let laying = lay_drawn(
        &router,
        start,
        (CopperLayer::Top, Style::Diagonal, 0.25),
        id,
        vec![from, Pt::new(50.0, 25.0)],
    );
    put(&mut drawing, &laying);
    (drawing, footprints)
}

#[test]
fn a_click_routed_track_is_a_laid_route() {
    let id = Uuid::new_v4();
    let (mut drawing, footprints) = drawn_beside(id);
    let board = board_of(&drawing);
    assert_eq!(board.routes.len(), 1);
    let route = &board.routes[0];
    assert!(route.intact(board));
    assert_eq!(route.from_pad, pad_at(&drawing, Pt::new(10.0, 25.0)));
    assert_eq!(route.to_pad, pad_at(&drawing, Pt::new(50.0, 25.0)));
    assert!(route.from_pad.is_some() && route.to_pad.is_some());
    assert_eq!(route.tracks, vec![id]);
    assert_eq!(board.tracks[0].id, id);
    let moved = move_part(&mut drawing, Pt::new(50.0, 25.0), Pt::new(1.0, 0.0));
    let reflowed = reflow_routes(&drawing, &footprints, &moved);
    assert_eq!(reflowed.len(), 1);
}

#[test]
fn a_click_routed_track_is_later_shoved() {
    let id = Uuid::new_v4();
    let (mut drawing, footprints) = drawn_beside(id);
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.tracks.len(), 1);
    assert_eq!(shoved.tracks[0].id, id);
    check_shove(
        &drawing,
        &footprints,
        &shoved,
        (std::slice::from_ref(&track), &[]),
    )
    .unwrap();
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
}

#[test]
fn a_click_routed_track_edited_by_hand_is_pushed() {
    let (mut drawing, footprints) = drawn_beside(Uuid::new_v4());
    let board = board_mut(&mut drawing);
    board.tracks[0].points.insert(1, Pt::new(30.0, 25.01));
    board.forget_pinned_routes();
    assert!(board.routes.is_empty());
    let track = new_track();
    let shoved = push(&drawing, &footprints, &track).unwrap();
    assert_eq!(shoved.tracks.len(), 1);
    assert!(shoved.routes.is_empty());
    put_all(&mut drawing, &shoved, &track);
    assert!(errors(&drawing, &footprints).is_empty());
}
