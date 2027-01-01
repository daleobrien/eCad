use std::collections::HashSet;

use super::route_along;
use super::stage::Ready;
use super::*;
use crate::board::{Board, CopperLayer};
use crate::connections::End;
use crate::geometry::Pt;
use crate::laid::Ends;
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad};
use crate::topo::{Map, NoWay, Plan};
use crate::tuning;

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
        ]
        .into(),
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
        ]
        .into(),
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
        ]
        .into(),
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

/// The setup of the thread tests' board, on `stack`.
fn maze_setup(stack: Vec<CopperLayer>) -> Setup {
    Setup {
        outline: vec![
            Pt::new(-5.0, -6.0),
            Pt::new(25.0, -6.0),
            Pt::new(25.0, 6.0),
            Pt::new(-5.0, 6.0),
        ]
        .into(),
        stack,
        track_width: 0.2,
        via: (0.6, 0.3),
    }
}

fn maze_steer() -> Steer<'static> {
    Steer {
        engine: Some(&MAZE),
        ..Steer::default()
    }
}

/// The request from the first GND pad to the second.
fn across() -> Request {
    Request {
        from: Pt::ORIGIN,
        from_layers: None,
        to: Pt::new(20.0, 0.0),
        to_layers: None,
        width: Some(0.2),
    }
}

#[test]
fn the_maze_engine_routes_a_clear_board() {
    let setup = maze_setup(vec![CopperLayer::Top]);
    let laying = route_along(
        &thread_router(false),
        &setup,
        |_| Style::Diagonal,
        across(),
        maze_steer(),
    )
    .unwrap();
    assert!(laying.vias.is_empty());
    let points: Vec<Pt> = laying
        .tracks
        .iter()
        .flat_map(|t| t.points.clone())
        .collect();
    assert_eq!(points.first().copied(), Some(Pt::ORIGIN));
    assert_eq!(points.last().copied(), Some(Pt::new(20.0, 0.0)));
    let length: f64 = laying
        .tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    assert!((length - 20.0).abs() < 1e-6, "{length}");
}

#[test]
fn the_maze_engine_goes_round_an_obstacle() {
    let setup = maze_setup(vec![CopperLayer::Top]);
    let router = thread_router(true);
    let laying = route_along(&router, &setup, |_| Style::Diagonal, across(), maze_steer()).unwrap();
    assert!(!laying.tracks.is_empty());
    let wall = [-1.0, 0.0, 1.0].map(|y| Pt::new(10.0, y));
    for track in &laying.tracks {
        for w in track.points.windows(2) {
            for pad in wall {
                let d = crate::geometry::Geometry::distance_to_segment(pad, w[0], w[1]);
                assert!(d > 0.2, "{d} from a pad: {:?}", track.points);
            }
        }
    }
    let (hi, lo) = thread_swing(
        &laying
            .tracks
            .iter()
            .map(|t| t.points.clone())
            .collect::<Vec<_>>(),
    );
    assert!(hi > 1.0 || lo < -1.0, "{hi} {lo}");
}

/// The job for `router` on `setup`, the map of the route across, and its
/// ends; for calling a finder or threading by hand.
fn ready_across(router: &Router, setup: &Setup) -> Ready {
    let style = |_| Style::Diagonal;
    let job = Job {
        router,
        setup,
        style_of: &style,
    };
    Ready::new(&job, across()).unwrap()
}

/// The board of [`thread_router`], with a wall of pads 1.5 mm from the first
/// GND pad. The one gap in it is `slack` wider than the track and its
/// clearances, and halfway between two rows of Maze's grid.
fn slit_router(slack: f64) -> Router {
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    for i in 0..6 {
        let off = 0.8 + slack / 2.0 + f64::from(i);
        pads.push(pad(&format!("U{i}"), 1.5, 0.05 + off, 1));
        pads.push(pad(&format!("V{i}"), 1.5, 0.05 - off, 1));
    }
    Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    )
}

#[test]
fn maze_finds_a_gap_between_the_rows_of_its_grid() {
    let setup = maze_setup(vec![CopperLayer::Top]);
    let across_slit = |slack: f64| {
        let router = slit_router(slack);
        route_along(&router, &setup, |_| Style::Diagonal, across(), maze_steer())
    };
    let laying = across_slit(0.02).unwrap();
    for w in laying.tracks.iter().flat_map(|t| t.points.windows(2)) {
        for y in [0.05 + 0.81, 0.05 - 0.81] {
            let at = Pt::new(1.5, y);
            let d = crate::geometry::Geometry::distance_to_segment(at, w[0], w[1]);
            assert!(d > 0.8 - 1e-6, "{d} from {at:?}");
        }
    }
    // A gap too narrow for the track stays shut, though its cells are eased.
    assert!(across_slit(-0.04).is_err());
}

#[test]
fn maze_blocked_cells_follow_clearance_plus_half_width() {
    // The +3V3 pad at (10, 0) is 0.5 mm round; the route needs 0.2 mm from
    // it and is 0.1 mm either side, so a centre nearer than 0.8 is blocked.
    let router = thread_router(true);
    let setup = maze_setup(vec![CopperLayer::Top]);
    let ready = ready_across(&router, &setup);
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    // Cells at x = -4.95 + 0.1 i, so one is at 10.75 and one at 10.85.
    let window = maze::Window::round(
        Pt::new(0.05, 0.0),
        Pt::new(20.0, 0.0),
        &setup.outline.outline,
        Some(tuning::current().maze.margin),
    )
    .unwrap();
    let blocked = maze::blocked(&job, &ready.map, &window, CopperLayer::Top);
    let cell = |x: f64, y: f64| {
        let cell = window.snap(Pt::new(x, y));
        assert!(window.at(cell).distance(Pt::new(x, y)) < 1e-9);
        blocked[window.index(cell)]
    };
    assert!(cell(10.75, 0.0), "0.05 mm inside the gap");
    assert!(!cell(10.85, 0.0), "0.05 mm outside the gap");
    // The route's own pad is open.
    assert!(!cell(0.05, 0.0) && !cell(0.25, 0.0));
}

#[test]
fn maze_no_way_names_the_grid_and_where() {
    // A wall of +3V3 pads the board's full height at x = 10.
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    for (i, y) in (-6..=6).enumerate() {
        pads.push(pad(&format!("U{i}"), 10.0, f64::from(y), 1));
    }
    let router = Router::from_parts(
        copper(pads, Vec::new(), Vec::new()),
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    );
    let setup = maze_setup(vec![CopperLayer::Top]);
    let ready = ready_across(&router, &setup);
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    let no = MazeFinder { prefer: false }
        .find(&job, &ready.map, ready.from, ready.to, Steer::default())
        .unwrap_err();
    assert_eq!(no.reason, "No way found on the grid");
    let (near, layer) = no.near.unwrap();
    assert_eq!(layer, CopperLayer::Top);
    assert!(near.x < 10.0, "{near:?}");
}

#[test]
fn thread_layers_joins_runs_with_vias() {
    let router = thread_router(false);
    let setup = maze_setup(vec![CopperLayer::Top, CopperLayer::Bottom]);
    let ready = ready_across(&router, &setup);
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    let p = Pt::new(10.0, 2.0);
    let runs = [
        Run {
            layer: CopperLayer::Top,
            line: vec![Pt::ORIGIN, p],
        },
        Run {
            layer: CopperLayer::Bottom,
            line: vec![p, Pt::new(20.0, 0.0)],
        },
    ];
    let plan = thread_layers(&job, &ready.map, &runs, THREAD_SLACK).unwrap();
    assert_eq!(plan.legs.len(), 2);
    assert_eq!(plan.legs[0].layer, CopperLayer::Top);
    assert_eq!(plan.legs[1].layer, CopperLayer::Bottom);
    assert_eq!(plan.vias(), [p]);
    let none = thread_layers(&job, &ready.map, &[], THREAD_SLACK).unwrap_err();
    assert_eq!(none.reason, "Nothing to thread");
}

#[test]
fn the_maze_engine_is_registered_second() {
    assert_eq!(engines()[1].id(), "maze");
    assert!(!by_id("maze").can().steer && by_id("maze").can().vias);
}

#[test]
fn staged_engines_show_their_finder_for_previews() {
    assert!(TOPOLOGICAL.finder().is_some());
    assert!(MAZE.finder().is_some());
}

#[test]
fn steering_tools_use_the_default_with_an_engine_that_cannot_steer() {
    assert_eq!(steerable(&TOPOLOGICAL).id(), "topo");
    assert_eq!(steerable(&MAZE).id(), "topo");
    assert_eq!(steerable(&TEST).id(), "topo");
}

/// A 10 mm square board's outline, from the origin.
fn square_outline() -> Vec<Pt> {
    vec![
        Pt::new(0.0, 0.0),
        Pt::new(10.0, 0.0),
        Pt::new(10.0, 10.0),
        Pt::new(0.0, 10.0),
    ]
}

#[test]
fn a_part_of_the_board_lattice_shares_its_cells() {
    let board = maze::Window::board(&maze_setup(vec![CopperLayer::Top]).outline.outline).unwrap();
    let (part, (i0, j0)) = board.part(Pt::new(2.0, -1.0), Pt::new(8.0, 1.0), Some(2.0));
    assert!(part.nx() < board.nx() && part.ny() < board.ny());
    let (nx, ny) = (part.nx() - 1, part.ny() - 1);
    for (i, j) in [(0, 0), (nx, 0), (0, ny), (nx, ny)] {
        let d = part.at((i, j)).distance(board.at((i + i0, j + j0)));
        assert!(d < 1e-9, "{d} at ({i}, {j})");
    }
    assert_eq!(
        board.part(Pt::ORIGIN, Pt::ORIGIN, None),
        (board.clone(), (0, 0))
    );
}

/// A toll of 50 on cells with x from 9 to 11 and |y| under 3.
struct Band<'a> {
    window: &'a maze::Window,
}

impl maze::Toll for Band<'_> {
    fn step(&self, _k: usize, cell: usize) -> f64 {
        let p = self.window.at(self.window.cell(cell));
        if (9.0..=11.0).contains(&p.x) && p.y.abs() < 3.0 {
            50.0
        } else {
            1.0
        }
    }

    fn via(&self, _cell: usize) -> f64 {
        1.0
    }
}

#[test]
fn a_toll_sends_the_grid_search_round() {
    let router = thread_router(false);
    let setup = maze_setup(vec![CopperLayer::Top]);
    let ready = ready_across(&router, &setup);
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    let window = maze::Window::round(
        ready.from.0,
        ready.to.0,
        &setup.outline.outline,
        Some(tuning::current().maze.margin),
    )
    .unwrap();
    let shut = vec![maze::blocked_for(
        &job,
        ready.start,
        ready.half,
        &window,
        CopperLayer::Top,
    )];
    let no_via = vec![true; window.cells()];
    let ends = (ready.from, ready.to);
    let points = |path: Vec<usize>| -> Vec<Pt> {
        path.into_iter()
            .map(|s| window.at(window.cell(s % window.cells())))
            .collect()
    };
    let plain = maze::find_path(
        &job,
        &window,
        &shut,
        &no_via,
        ends,
        Default::default(),
        None,
    )
    .unwrap();
    assert!(points(plain).iter().all(|p| p.y.abs() < 0.5));
    let band = Band { window: &window };
    let round = maze::find_path(
        &job,
        &window,
        &shut,
        &no_via,
        ends,
        Default::default(),
        Some(&band),
    );
    let round = points(round.unwrap());
    assert!(
        round
            .iter()
            .any(|p| (p.x - 10.0).abs() < 0.05 && p.y.abs() >= 3.0),
        "{round:?}"
    );
}

/// The middle of the board wanted, but for its edges.
#[derive(Debug)]
struct Middle(DemandMap);

impl Demand for Middle {
    fn map_for(&self, _from: Pt, _to: Pt) -> Option<DemandMap> {
        Some(self.0.clone())
    }
}

#[test]
fn maze_leaves_room_where_copper_is_wanted() {
    // Pads of the other net in the way, so the way round them is a choice.
    let router = thread_router(true);
    let setup = maze_setup(vec![CopperLayer::Top]);
    let lowest = |demand: Option<&dyn Demand>| {
        let steer = maze_steer().with_demand(demand);
        let laid = route_along(&router, &setup, |_| Style::Diagonal, across(), steer).unwrap();
        let points = laid.tracks.iter().flat_map(|t| t.points.iter());
        points.map(|p| p.y).fold(f64::INFINITY, f64::min)
    };
    let side = |y0: f64, y1: f64| {
        let mut map = DemandMap::empty(&setup.outline.outline, 1).unwrap();
        map.add(&map.area(0, Pt::new(8.0, y0), Pt::new(12.0, y1)));
        Middle(map)
    };
    // Whichever side is wanted, it goes round the other.
    assert!(lowest(Some(&side(-6.0, 0.0))) > -0.5);
    assert!(lowest(Some(&side(0.0, 6.0))) < -1.0);
    // A map for another number of layers is no map.
    let other = Middle(DemandMap::empty(&setup.outline.outline, 2).unwrap());
    assert_eq!(lowest(Some(&other)), lowest(None));
}

/// A crowd on a 10 mm square board, one layer per `layers`, with `keys`.
fn new_crowd(layers: usize, keys: Vec<negotiate::Key>) -> negotiate::Crowd {
    let board = maze::Window::board(&square_outline()).unwrap();
    negotiate::Crowd::new(board, layers, keys)
}

/// The cell `about` millimetres from the board's middle cell (as near as
/// the grid has one), checked to be on the same side of `radius`.
fn probe(crowd: &negotiate::Crowd, about: f64, radius: f64) -> usize {
    let board = &crowd.board;
    let (mut best, mut cell) = (f64::INFINITY, (50, 50));
    for dj in 0..20 {
        for di in 0..20 {
            let d = (f64::from(di) * board.pitch()).hypot(f64::from(dj) * board.pitch());
            if (d - about).abs() < (best - about).abs() {
                (best, cell) = (d, (50 + di as usize, 50 + dj as usize));
            }
        }
    }
    assert!((best - about).abs() < 0.02, "{best} for {about}");
    assert_eq!(best < radius, about < radius, "{best} for {about}");
    board.index(cell)
}

#[test]
fn marks_reach_clearance_plus_both_half_widths() {
    let key = negotiate::Key {
        half: 0.125,
        gap: 0.2,
        partner: None,
    };
    let mut crowd = new_crowd(1, vec![key]);
    let limits = NetLimits::uniform(0.2, FabLimits::default());
    // Along row 50, from column 20 to 80.
    let row: Vec<usize> = (20..80).map(|i| crowd.board.index((i, 50))).collect();
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.125, &row);
    crowd.add(&marked);
    // The reach is 0.125 + 0.2 + 0.125 = 0.45 mm.
    assert!(
        crowd.marks[0][crowd.board.index((50, 54))] > 0,
        "0.4 mm off"
    );
    assert_eq!(crowd.marks[0][crowd.board.index((50, 55))], 0, "0.5 mm off");
    assert!(crowd.marks[0][crowd.board.index((50, 46))] > 0);
    assert_eq!(crowd.marks[0][crowd.board.index((50, 45))], 0);
}

#[test]
fn marks_are_exact_for_each_kind_of_lane() {
    let narrow = negotiate::Key {
        half: 0.15,
        gap: 0.2,
        partner: None,
    };
    let wide = negotiate::Key {
        half: 0.4,
        gap: 0.3,
        partner: None,
    };
    let mut limits = NetLimits::uniform(0.2, FabLimits::default());
    limits.set_gap(0, 0.2);
    limits.set_gap(1, 0.2);
    limits.set_gap(2, 0.3);
    let mut crowd = new_crowd(1, vec![narrow, wide]);
    let middle = crowd.board.index((50, 50));
    // Net A's way, one cell, 0.15 mm either side.
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.15, &[middle]);
    crowd.add(&marked);
    // B (narrow): 0.15 + 0.2 + 0.15; C (wide): 0.4 + 0.3 + 0.15.
    for (key, reach) in [(0, 0.5), (1, 0.85)] {
        let near = probe(&crowd, reach - 0.05, reach);
        let far = probe(&crowd, reach + 0.05, reach);
        assert!(crowd.marks[key][near] > 0, "key {key} inside {reach}");
        assert_eq!(crowd.marks[key][far], 0, "key {key} outside {reach}");
    }
    // A and B a pair 0.1 mm apart: B's key is its own.
    limits.set_pair_gap(0, 1, 0.1);
    let paired = negotiate::Key {
        partner: Some(0),
        ..narrow
    };
    let mut crowd = new_crowd(1, vec![paired]);
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.15, &[middle]);
    crowd.add(&marked);
    let reach = 0.15 + 0.1 + 0.15;
    assert!(crowd.marks[0][probe(&crowd, reach - 0.05, reach)] > 0);
    assert_eq!(crowd.marks[0][probe(&crowd, reach + 0.05, reach)], 0);
}

#[test]
fn a_via_marks_the_fabs_hole_gap() {
    let key = negotiate::Key {
        half: 0.15,
        gap: 0.2,
        partner: None,
    };
    let fab = FabLimits {
        hole_gap: 0.9,
        via_gap: 0.2,
        ..FabLimits::default()
    };
    let limits = NetLimits::uniform(0.2, fab);
    let mut crowd = new_crowd(2, vec![key]);
    let cells = crowd.board.cells();
    let middle = crowd.board.index((50, 50));
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.15, &[middle, cells + middle]);
    crowd.add(&marked);
    // Two 0.3 mm holes 0.9 mm apart; the copper wants only 0.8 mm.
    let reach = 0.9 + 0.3;
    assert!(crowd.via_marks[0][probe(&crowd, reach - 0.05, reach)] > 0);
    assert_eq!(crowd.via_marks[0][probe(&crowd, reach + 0.05, reach)], 0);
}

#[test]
fn a_via_with_a_thin_ring_marks_by_its_hole() {
    let key = negotiate::Key {
        half: 0.15,
        gap: 0.2,
        partner: None,
    };
    let fab = FabLimits {
        via_gap: 0.2,
        plated_hole: Some(0.55),
        ..FabLimits::default()
    };
    let limits = NetLimits::uniform(0.2, fab);
    let mut crowd = new_crowd(2, vec![key]);
    let cells = crowd.board.cells();
    let middle = crowd.board.index((50, 50));
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.15, &[middle, cells + middle]);
    crowd.add(&marked);
    // Its hole's half, 0.15 mm, the gap from it, and the track's half.
    let reach = 0.15 + 0.55 + 0.15;
    assert!(crowd.marks[0][probe(&crowd, reach - 0.05, reach)] > 0);
    assert_eq!(crowd.marks[0][probe(&crowd, reach + 0.05, reach)], 0);
}

#[test]
fn a_via_marks_by_its_own_size() {
    let key = negotiate::Key {
        half: 0.15,
        gap: 0.2,
        partner: None,
    };
    let fab = FabLimits {
        via_gap: 0.3,
        ..FabLimits::default()
    };
    let limits = NetLimits::uniform(0.2, fab);
    let mut crowd = new_crowd(2, vec![key]);
    let cells = crowd.board.cells();
    let middle = crowd.board.index((50, 50));
    // A via (0.6 mm, so 0.3 round) at the middle: on layer 0, then 1.
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.15, &[middle, cells + middle]);
    crowd.add(&marked);
    let reach = 0.15 + 0.3 + 0.3;
    for layer in 0..2 {
        let near = probe(&crowd, reach - 0.05, reach);
        let far = probe(&crowd, reach + 0.05, reach);
        assert!(crowd.marks[0][layer * cells + near] > 0);
        assert_eq!(crowd.marks[0][layer * cells + far], 0);
    }
    let reach = 0.3 + 0.3 + 0.3;
    assert!(crowd.via_marks[0][probe(&crowd, reach - 0.05, reach)] > 0);
    assert_eq!(crowd.via_marks[0][probe(&crowd, reach + 0.05, reach)], 0);
    // A track 0.15 mm either side marks vias' cells at 0.3 + 0.3 + 0.15.
    let mut crowd = new_crowd(2, vec![key]);
    let marked = crowd.stamps(&limits, 0.3, Some(0), 0.15, &[middle]);
    crowd.add(&marked);
    let reach = 0.3 + 0.3 + 0.15;
    assert!(crowd.via_marks[0][probe(&crowd, reach - 0.05, reach)] > 0);
    assert_eq!(crowd.via_marks[0][probe(&crowd, reach + 0.05, reach)], 0);
}

#[test]
fn best_of_all_is_a_choice_but_not_an_engine() {
    assert_eq!(by_id("best").id(), "best");
    assert!(engines().iter().all(|e| e.id() != "best"));
    let ids: HashSet<_> = choices().iter().map(|c| c.id()).collect();
    assert_eq!(ids.len(), choices().len());
    assert_eq!(choices().len(), engines().len() + 1);
}

#[test]
fn best_of_all_keeps_the_cheapest_engines_route() {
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
        ]
        .into(),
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
    let with = |engine: &'static dyn RouteEngine| {
        let steer = Steer {
            engine: Some(engine),
            ..Steer::default()
        };
        route_along(&router, &setup, style, request, steer).unwrap()
    };
    let best = laying_cost(&with(&BEST), request);
    for engine in engines() {
        let cost = laying_cost(&with(*engine), request);
        assert!(
            best.compare(&cost).is_le(),
            "{}: {cost:?} beat {best:?}",
            engine.name()
        );
    }
}

#[test]
fn where_no_via_fits_is_as_asked_cell_by_cell() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kicad/ladder.kicad_pcb");
    let mut imported = crate::kicad::import_board_file(&path).unwrap();
    let drawing = &mut imported.drawing;
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    // A keep-out for vias over a corner, and vias to keep clear of.
    let corner = board.outline[0];
    let off = |x: f64, y: f64| Pt::new(corner.x + x, corner.y + y);
    let area = vec![
        off(-4.0, -4.0),
        off(4.0, -4.0),
        off(3.0, 5.0),
        off(-4.0, 4.0),
    ];
    board.keepouts.push(crate::keepout::Keepout::new(area));
    drawing.footprints = imported.footprints.into_iter().collect();
    let footprints = crate::footprints::for_board(drawing, None);
    let copper = crate::board_copper::BoardCopper::new(drawing, &footprints);
    let wanted = crate::connections::Connections::new(&copper).list;
    let wanted: Vec<(End, End)> = wanted.into_iter().map(|c| (c.from, c.to)).collect();
    let mut laid = drawing.clone();
    crate::suggest::lay(
        &mut laid,
        &crate::suggest::suggest(drawing, &footprints, &wanted),
    );

    let router = Router::new(&laid, &footprints).unwrap();
    assert!(!router.copper().vias.is_empty(), "vias to keep clear of");
    let setup = crate::suggest::setup(&laid).unwrap();
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    let window = maze::Window::board(&setup.outline.outline).unwrap();
    let radius = setup.via.0 / 2.0;
    for (from, _) in wanted.iter().step_by(5) {
        let start = router.start_at(from.at, CopperLayer::Top);
        let no_via = maze::no_vias(&job, start, radius, &window);
        assert!(no_via.contains(&true) && no_via.contains(&false));
        for (cell, &no) in no_via.iter().enumerate() {
            let at = window.at(window.cell(cell));
            let fits = crate::topo::via_fits(&router, start, radius, &setup.outline, at);
            assert_eq!(no, !fits, "at {at:?}");
        }
    }
}

#[test]
fn a_look_round_the_end_first_finds_what_the_search_alone_does() {
    let router = thread_router(false);
    let setup = maze_setup(vec![CopperLayer::Top, CopperLayer::Bottom]);
    let style = |_| Style::Diagonal;
    let job = Job {
        router: &router,
        setup: &setup,
        style_of: &style,
    };
    // Boards of 40 by 40 cells, more and more of them closed at random.
    let outline = [Pt::ORIGIN, Pt::new(3.9, 0.0), Pt::new(3.9, 3.9)];
    let window = maze::Window::round(outline[0], outline[2], &outline, None).unwrap();
    let mut seed = 7u64;
    let mut chance = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let (mut found, mut boxed_in) = (0, 0);
    for board in 0..400 {
        let closed = 0.2 + 0.4 * f64::from(board) / 400.0;
        let mut some =
            |odds: f64| -> Vec<bool> { (0..window.cells()).map(|_| chance() < odds).collect() };
        let shut = vec![some(closed), some(closed)];
        let grid = reach::Grid {
            window: &window,
            shut: &shut,
            no_via: &some(0.95),
        };
        // Off the lattice, so no two cells are as near the end.
        let ends = ((Pt::new(0.52, 0.61), 1), (Pt::new(3.013, 2.927), 1));
        let alone = maze::find_path_after(0, &job, &grid, ends, Default::default(), None);
        // An end boxed in by fewer states than this is seen to be.
        for look in [10, 100, 400] {
            match (
                &alone,
                maze::find_path_after(look, &job, &grid, ends, Default::default(), None),
            ) {
                (Ok(path), Ok(same)) => assert_eq!(*path, same),
                (Err(no), Err(same)) => {
                    assert_eq!(no.reason, same.reason);
                    // The layer may differ, where the cell is open on both.
                    assert_eq!(no.near.map(|n| n.0), same.near.map(|n| n.0), "{board}");
                }
                (alone, other) => panic!("board {board}: {alone:?}, then {other:?}"),
            }
        }
        match &alone {
            Ok(_) => found += 1,
            Err(no) if no.reason == maze::NO_WAY => boxed_in += 1,
            Err(_) => {}
        }
    }
    assert!(found > 50 && boxed_in > 50, "{found} and {boxed_in}");
}
