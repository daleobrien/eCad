//! Pushing in Route, Suggest and Best of all (R16b): a connection the
//! engine can't route is tried again pushing aside the copper in its way,
//! only when the run is given what may be pushed.

mod common;

use common::*;
use ecad_core::engine::{MAZE, TOPOLOGICAL};
use ecad_core::route::Router;
use ecad_core::shove::{shove, Pushable};
use ecad_core::suggest::{
    best_first, candidates_every, plan_pushing, put, suggest_negotiated, Request,
};
use ecad_core::topo::Steer;
use ecad_core::{CopperLayer, Netlist, Pt, Track};

/// B's request on [`squeeze`]: R3 to R4.
fn b_request() -> Request {
    Request {
        from: Pt::new(30.0, 30.0),
        from_layers: None,
        to: Pt::new(50.0, 30.0),
        to_layers: None,
        width: None,
    }
}

#[test]
fn route_pushes_a_laid_track_to_make_room() {
    let (drawing, footprints) = squeeze();
    let a = board_of(&drawing).tracks[0].clone();
    let a_route = board_of(&drawing).routes[0].id;
    let wanted = wanted(&drawing, &footprints);
    assert_eq!(wanted.len(), 1);
    let may = Pushable::of(&drawing, &footprints);
    let found = plain(
        &drawing,
        &footprints,
        &wanted,
        Steer::default().with_push(Some(&may)),
    );
    let laying = found[0].result.as_ref().expect("B routed by pushing");
    assert_eq!(laying.shoved.tracks.len(), 1);
    assert_eq!(laying.shoved.tracks[0].id, a.id);
    assert_eq!(laying.shoved.routes.len(), 1);
    assert_eq!(laying.shoved.routes[0].id, a_route);
    let mut laid = drawing.clone();
    put(&mut laid, laying);
    assert!(errors(&laid, &footprints).is_empty());
    // A still joins R1 and R2, and B is joined: nothing left to route.
    assert!(wanted_of(&laid, &footprints).is_empty());
}

/// The connections still to route.
fn wanted_of(
    drawing: &ecad_core::model::Drawing,
    footprints: &std::collections::HashMap<String, ecad_core::footprint::Footprint>,
) -> Vec<(Pt, Pt)> {
    wanted(drawing, footprints)
        .into_iter()
        .map(|(a, b)| (a.at, b.at))
        .collect()
}

#[test]
fn nothing_is_pushed_unless_asked() {
    let (drawing, footprints) = squeeze();
    let before = board_of(&drawing).clone();
    let found = plain(
        &drawing,
        &footprints,
        &wanted(&drawing, &footprints),
        Steer::default(),
    );
    let why = found[0].result.as_ref().unwrap_err();
    assert!(!why.reason.contains("pushing aside"), "{}", why.reason);
    assert_eq!(*board_of(&drawing), before);
}

#[test]
fn a_way_with_no_room_even_pushed_is_refused() {
    let (drawing, footprints) = shut();
    let may = Pushable::of(&drawing, &footprints);
    let found = plain(
        &drawing,
        &footprints,
        &wanted(&drawing, &footprints),
        Steer::default().with_push(Some(&may)),
    );
    let why = found[0].result.as_ref().unwrap_err();
    assert!(why.reason.contains("; pushing aside: "), "{}", why.reason);
}

#[test]
fn copper_not_in_may_is_never_pushed() {
    let (drawing, footprints) = squeeze();
    let router = Router::new(&drawing, &footprints).unwrap();
    let track = Track::new(
        CopperLayer::Top,
        0.25,
        vec![
            Pt::new(30.0, 30.0),
            Pt::new(34.67, 25.33),
            Pt::new(45.33, 25.33),
            Pt::new(50.0, 30.0),
        ],
    );
    let start = router.start_at(track.points[0], CopperLayer::Top);
    let none = Pushable::default();
    let why = shove(
        board_of(&drawing),
        &router,
        start,
        (std::slice::from_ref(&track), &[]),
        &none,
    )
    .unwrap_err();
    assert!(
        why.reason.ends_with("it was laid in this run, so it stays"),
        "{}",
        why.reason
    );
    let netlist = Netlist::new(&drawing);
    let pushing = plan_pushing(&router, &drawing, &footprints, &netlist, b_request(), &none);
    assert!(pushing.is_err());
}

#[test]
fn put_applies_a_laying_s_moves() {
    let (drawing, footprints) = squeeze();
    let a = board_of(&drawing).tracks[0].clone();
    let router = Router::new(&drawing, &footprints).unwrap();
    let may = Pushable::of(&drawing, &footprints);
    let netlist = Netlist::new(&drawing);
    let laying = plan_pushing(&router, &drawing, &footprints, &netlist, b_request(), &may)
        .expect("a pushing way");
    let mut laid = drawing.clone();
    put(&mut laid, &laying);
    let board = board_of(&laid);
    let moved = board.tracks.iter().find(|t| t.id == a.id).unwrap();
    assert_ne!(moved.points, a.points);
    assert_eq!(moved.points, laying.shoved.tracks[0].points);
    let record = board.routes.iter().find(|r| r.tracks.contains(&a.id));
    assert!(record.is_some_and(|r| r.intact(board)));
    assert_eq!(*record.unwrap(), laying.shoved.routes[0]);
}

#[test]
fn best_of_all_pushes_and_counts_it() {
    let (drawing, footprints) = squeeze();
    let wanted = wanted(&drawing, &footprints);
    let engines = [&TOPOLOGICAL as &dyn ecad_core::engine::RouteEngine, &MAZE];
    let may = Pushable::of(&drawing, &footprints);
    let found = candidates_every(
        &drawing,
        &footprints,
        &wanted,
        &engines,
        Some(&may),
        &mut || true,
        &mut |_| {},
    );
    let best = &found[best_first(&found)[0]];
    assert_eq!(best.routed, wanted.len());
    assert_eq!(best.moved, 1);
    assert_eq!(best.clashes, 0);
    assert!(
        best.summary().ends_with("\u{b7} pushes 1"),
        "{}",
        best.summary()
    );
    let without = candidates_every(
        &drawing,
        &footprints,
        &wanted,
        &engines,
        None,
        &mut || true,
        &mut |_| {},
    );
    assert!(without.iter().all(|c| c.routed == 0 && c.moved == 0));
}

#[test]
fn pathfinder_pushes_in_its_fallback() {
    let (drawing, footprints) = squeeze();
    let a = board_of(&drawing).tracks[0].id;
    let wanted = wanted(&drawing, &footprints);
    let may = Pushable::of(&drawing, &footprints);
    let found =
        suggest_negotiated(&drawing, &footprints, &wanted, Some(&may), &mut || true).unwrap();
    let laying = found.suggestions[0]
        .result
        .as_ref()
        .expect("B routed by pushing");
    assert!(laying.shoved.tracks.iter().any(|t| t.id == a));
}

#[test]
fn pushing_is_the_same_twice() {
    let (drawing, footprints) = squeeze();
    let router = Router::new(&drawing, &footprints).unwrap();
    let may = Pushable::of(&drawing, &footprints);
    let netlist = Netlist::new(&drawing);
    let first = plan_pushing(&router, &drawing, &footprints, &netlist, b_request(), &may).unwrap();
    let second = plan_pushing(&router, &drawing, &footprints, &netlist, b_request(), &may).unwrap();
    // New copper gets new ids each time: compare its shape, and what moved.
    let shape = |l: &ecad_core::laid::Laying| {
        let tracks: Vec<_> = l.tracks.iter().map(|t| t.points.clone()).collect();
        let vias: Vec<_> = l.vias.iter().map(|v| v.at).collect();
        (tracks, vias, l.shoved.tracks.clone(), l.shoved.vias.clone())
    };
    assert_eq!(shape(&first), shape(&second));
}

#[test]
fn the_way_that_moves_less_wins() {
    use ecad_core::suggest::cost::Figures;
    let still = Figures {
        length: 20.0,
        direct: 16.0,
        vias: 1,
        worst_detour: 1.25,
        ..Figures::default()
    };
    let pushing = Figures { moved: 1, ..still };
    let (a, b) = (still.cost(), pushing.cost());
    assert!(a.compare(&b).is_lt());
    assert!(
        (b.quality - a.quality - ecad_core::tuning::current().cost.push_mm / still.direct).abs()
            < 1e-12
    );
}

/// Net A laid as a U on one layer, from R1 (30, 5) down to y = 25, along
/// and back up to R2 (50, 5); net B from R3 (25, 22) to R4 (55, 22),
/// unrouted. B's way keeps under the U (round it is far longer), and
/// pulled straight it would cut across both of A's sides.
fn under_a_u() -> (
    ecad_core::model::Drawing,
    std::collections::HashMap<String, ecad_core::footprint::Footprint>,
) {
    let (mut drawing, footprints) = pad_nets(&[
        (
            "A",
            ("PAD", Pt::new(30.0, 5.0)),
            ("PAD", Pt::new(50.0, 5.0)),
        ),
        (
            "B",
            ("PAD", Pt::new(25.0, 22.0)),
            ("PAD", Pt::new(55.0, 22.0)),
        ),
    ]);
    board_mut(&mut drawing).layer_count = 1;
    lay_track(
        &mut drawing,
        &footprints,
        vec![
            Pt::new(30.0, 5.0),
            Pt::new(30.0, 25.0),
            Pt::new(50.0, 25.0),
            Pt::new(50.0, 5.0),
        ],
    );
    (drawing, footprints)
}

#[test]
fn a_pushing_way_is_pulled_tight_round_pushable_copper_not_across_it() {
    let (drawing, footprints) = under_a_u();
    let a = board_of(&drawing).tracks[0].clone();
    let router = Router::new(&drawing, &footprints).unwrap();
    let may = Pushable::of(&drawing, &footprints);
    let netlist = Netlist::new(&drawing);
    let request = Request {
        from: Pt::new(25.0, 22.0),
        from_layers: None,
        to: Pt::new(55.0, 22.0),
        to_layers: None,
        width: None,
    };
    let laying = plan_pushing(&router, &drawing, &footprints, &netlist, request, &may)
        .expect("B routed under the U, pushing it");
    assert!(laying.shoved.tracks.iter().any(|t| t.id == a.id));
    // B keeps under the U: every bend is below A's bottom (y = 25).
    let track = &laying.tracks[0];
    let bends = &track.points[1..track.points.len() - 1];
    assert!(
        !bends.is_empty() && bends.iter().all(|p| p.y > 25.0),
        "{bends:?}"
    );
    let mut laid = drawing.clone();
    put(&mut laid, &laying);
    assert!(errors(&laid, &footprints).is_empty());
    // A still joins R1 and R2, and B is joined, its record kept.
    assert!(wanted_of(&laid, &footprints).is_empty());
    let board = board_of(&laid);
    let b = board.routes.iter().find(|r| r.id == laying.route.id);
    assert!(b.is_some_and(|r| r.intact(board)));
}
