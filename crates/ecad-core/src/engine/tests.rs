use std::collections::HashSet;

use super::stage::Ready;
use super::*;
use crate::board::{Board, CopperLayer};
use crate::connections::End;
use crate::geometry::Pt;
use crate::laid::Ends;
use crate::rules::{FabLimits, NetLimits};
use crate::suggest::route_along;
use crate::test_copper::{copper, pad};
use crate::topo::{Map, NoWay, Plan};

#[test]
fn the_registry_starts_with_the_topological_engine() {
    assert_eq!(engines()[0].id(), "topo");
    assert_eq!(default_engine().id(), "topo");
    assert_eq!(by_id("nope").id(), "topo");
}

#[test]
fn ids_are_unique() {
    let ids: HashSet<_> = engines().iter().map(|engine| engine.id()).collect();
    assert_eq!(ids.len(), engines().len());
}

#[test]
fn naming_the_default_engine_routes_the_same_as_naming_none() {
    // GND pads at (0, 0) and (20, 0), a +3V3 pad between them to go round.
    let pads = vec![
        pad("R1", 0.0, 0.0, 0),
        pad("R3", 20.0, 0.0, 0),
        pad("U1", 10.0, 0.0, 1),
    ];
    let router = Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let setup = Setup {
        outline: vec![
            Pt::new(-5.0, -5.0),
            Pt::new(25.0, -5.0),
            Pt::new(25.0, 5.0),
            Pt::new(-5.0, 5.0),
        ],
        stack: vec![CopperLayer::Top],
        track_width: 0.2,
        via: (0.6, 0.3),
    };
    let request = Request {
        from: Pt::ORIGIN,
        from_layers: None,
        to: Pt::new(20.0, 0.0),
        to_layers: None,
        width: Some(0.2),
    };
    let style = |_| Style::Diagonal;
    let plain = route_along(&router, &setup, style, request, Steer::default()).unwrap();
    let named = Steer {
        engine: Some(by_id("topo")),
        ..Steer::default()
    };
    let topo = route_along(&router, &setup, style, request, named).unwrap();
    assert!(!plain.tracks.is_empty());
    let shape = |laying: &Laying| {
        laying
            .tracks
            .iter()
            .map(|t| (t.layer, t.width, t.points.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(shape(&plain), shape(&topo));
}

/// A finder that never finds a way.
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
        steer: false,
        vias: false,
    },
    finder: &NoFinder,
    shaper: &BandShaper,
};

#[test]
fn a_staged_engine_uses_its_finder() {
    let pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    let router = Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into()],
    );
    let setup = Setup {
        outline: vec![
            Pt::new(-5.0, -5.0),
            Pt::new(25.0, -5.0),
            Pt::new(25.0, 5.0),
            Pt::new(-5.0, 5.0),
        ],
        stack: vec![CopperLayer::Top],
        track_width: 0.2,
        via: (0.6, 0.3),
    };
    let request = Request {
        from: Pt::ORIGIN,
        from_layers: None,
        to: Pt::new(20.0, 0.0),
        to_layers: None,
        width: Some(0.2),
    };
    let steer = Steer {
        engine: Some(&TEST),
        ..Steer::default()
    };
    let why = route_along(&router, &setup, |_| Style::Diagonal, request, steer).unwrap_err();
    assert_eq!(why.reason, "test finder");
}

fn end(x: f64, y: f64) -> End {
    End {
        placement: uuid::Uuid::nil(),
        pad: 0,
        reference: "R".into(),
        number: 1,
        at: Pt::new(x, y),
    }
}

/// Three connections, 10, 30 and 20 mm long.
fn lengths() -> Vec<(End, End)> {
    vec![
        (end(0.0, 0.0), end(10.0, 0.0)),
        (end(0.0, 1.0), end(30.0, 1.0)),
        (end(0.0, 2.0), end(20.0, 2.0)),
    ]
}

fn spans(order: &[(End, End)]) -> Vec<f64> {
    order.iter().map(|(a, b)| a.at.distance(b.at)).collect()
}

#[test]
fn the_sequencers_order_by_length() {
    let board = Board::default();
    let wanted = lengths();
    assert_eq!(
        spans(&ShortestFirst.order(&board, &wanted)),
        [10.0, 20.0, 30.0]
    );
    assert_eq!(
        spans(&LongestFirst.order(&board, &wanted)),
        [30.0, 20.0, 10.0]
    );
}

#[test]
fn bottom_first_only_on_two_or_more_layers() {
    assert!(!BottomFirst.applies(1));
    assert!(BottomFirst.applies(2));
    assert!(ShortestFirst.applies(1) && LongestFirst.applies(1));
    let names: Vec<_> = sequencers().iter().map(|s| s.name()).collect();
    assert_eq!(names, ["Shortest first", "Longest first", "Bottom first"]);
    let paint = BottomFirst.paint(&Board::default()).unwrap();
    assert_eq!(paint.layer, CopperLayer::Bottom);
    assert!(ShortestFirst.paint(&Board::default()).is_none());
}

/// GND pads at (0, 0) and (20, 0), with a +3V3 wall across x = 10 if `walled`.
fn thread_router(walled: bool) -> Router {
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    if walled {
        for (i, y) in [-1.0, 0.0, 1.0].into_iter().enumerate() {
            pads.push(pad(&format!("U{i}"), 10.0, y, 1));
        }
    }
    Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    )
}

/// Threads `line` across `router`'s board and lays it: the tracks' points.
fn threaded(router: &Router, line: &[Pt]) -> Vec<Vec<Pt>> {
    let setup = Setup {
        outline: vec![
            Pt::new(-5.0, -6.0),
            Pt::new(25.0, -6.0),
            Pt::new(25.0, 6.0),
            Pt::new(-5.0, 6.0),
        ],
        stack: vec![CopperLayer::Top],
        track_width: 0.2,
        via: (0.6, 0.3),
    };
    let style = |_| Style::Diagonal;
    let job = Job {
        router,
        setup: &setup,
        style_of: &style,
    };
    let request = Request {
        from: Pt::ORIGIN,
        from_layers: None,
        to: Pt::new(20.0, 0.0),
        to_layers: None,
        width: Some(0.2),
    };
    let ready = Ready::new(&job, request).unwrap();
    let plan = thread(&job, &ready.map, line, ready.from, ready.to, THREAD_SLACK).unwrap();
    let ends = Ends {
        from: request.from,
        from_pad: None,
        to: request.to,
        to_pad: None,
    };
    let laying = BandShaper.shape(
        &job,
        &ready.map,
        &plan,
        (Style::Diagonal, ready.width),
        ends,
    );
    laying.tracks.into_iter().map(|t| t.points).collect()
}

/// The furthest from y = 0 the tracks go, above (positive) or below.
fn thread_swing(tracks: &[Vec<Pt>]) -> (f64, f64) {
    let ys = tracks.iter().flatten().map(|p| p.y);
    ys.fold((0.0, 0.0), |(hi, lo), y| (f64::max(hi, y), f64::min(lo, y)))
}

#[test]
fn a_line_round_the_left_of_a_pad_threads_round_the_left() {
    let line = [Pt::ORIGIN, Pt::new(10.0, 4.0), Pt::new(20.0, 0.0)];
    let (hi, lo) = thread_swing(&threaded(&thread_router(true), &line));
    assert!(hi > 1.0 && lo > -0.5, "{hi} {lo}");
}

#[test]
fn a_line_round_the_right_of_a_pad_threads_round_the_right() {
    let line = [Pt::ORIGIN, Pt::new(10.0, -4.0), Pt::new(20.0, 0.0)];
    let (hi, lo) = thread_swing(&threaded(&thread_router(true), &line));
    assert!(lo < -1.0 && hi < 0.5, "{hi} {lo}");
}

#[test]
fn a_straight_line_on_a_clear_board_threads_straight() {
    let line = [Pt::ORIGIN, Pt::new(20.0, 0.0)];
    let tracks = threaded(&thread_router(false), &line);
    assert_eq!(tracks.len(), 1);
    let points = &tracks[0];
    let length: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    assert!((length - 20.0).abs() < 1e-6, "{length}");
}
