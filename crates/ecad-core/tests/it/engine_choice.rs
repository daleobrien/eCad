//! The engine chosen in the app (R5) reaches every board-routing tool:
//! each `_with` / `_using` entry point routes with the engine it's given.

use std::collections::HashMap;

use ecad_core::board_copper::BoardCopper;
use ecad_core::connections::End;
use ecad_core::engine::{
    sequencers, BandShaper, Can, Finder, Job, RouteEngine, Staged, MAZE, TOPOLOGICAL,
};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::suggest::{
    best_first, candidates_among, candidates_every, candidates_using, nudge_using,
    paint_layer_using, pair, plan_connection_along, plan_route, plan_route_with, put,
    reroute_using, sketch_using, suggest_steered, Pours, Request, Reroute, Suggestion,
};
use ecad_core::topo::{LayerPaint, Map, NoWay, Plan, Steer};
use ecad_core::{Board, BoardPlacement, CopperLayer, Netlist, Pt};
use uuid::Uuid;

const WIDTH: f64 = 0.25;
const PAD_A: Pt = Pt { x: 10.0, y: 25.0 };
const PAD_B: Pt = Pt { x: 30.0, y: 25.0 };

/// A finder that never finds a way, so a route laid by its engine fails
/// with a reason no other engine gives.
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

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(index: i32, pins: Vec<Primitive>) -> Part {
    let info = PartInfo {
        prefix: "R".into(),
        index: Some(index),
        footprint: "PAD".into(),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

fn placement(part: &Part, at: Pt) -> BoardPlacement {
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "PAD".into(),
        offset: at,
        ..BoardPlacement::default()
    }
}

/// R1 pin 1 wired to R2 pin 1, their pads 20 mm apart on a clear
/// two-layer board.
fn board() -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part(1, vec![pin(1, Pt::new(0.0, 0.0))]);
    let r2 = part(2, vec![pin(1, Pt::new(50.0, 0.0))]);
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let placements = vec![placement(&r1, PAD_A), placement(&r2, PAD_B)];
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
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.5, 1.5),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("PAD".to_string(), pad)]))
}

fn board_of(drawing: &Drawing) -> &Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_ref().unwrap()
}

fn request() -> Request {
    Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    }
}

fn end(reference: &str, at: Pt) -> End {
    End {
        placement: Uuid::nil(),
        pad: 0,
        reference: reference.into(),
        number: 1,
        at,
    }
}

fn wanted() -> Vec<(End, End)> {
    vec![(end("R1", PAD_A), end("R2", PAD_B))]
}

fn test_engine() -> Steer<'static> {
    Steer::default().with_engine(Some(&TEST))
}

/// The board with the connection laid by the default engine, and the
/// laid route's id.
fn laid() -> (Drawing, HashMap<String, Footprint>, Laying) {
    let (mut drawing, footprints) = board();
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request()).unwrap();
    put(&mut drawing, &laying);
    (drawing, footprints, laying)
}

fn reasons(found: &[Suggestion]) -> Vec<String> {
    found
        .iter()
        .map(|s| match &s.result {
            Ok(_) => "routed".to_string(),
            Err(why) => why.reason.clone(),
        })
        .collect()
}

#[test]
fn the_maze_engine_routes_on_one_layer_where_the_default_routes() {
    let (drawing, footprints) = board();
    let netlist = Netlist::new(&drawing);
    assert!(plan_route(&drawing, &footprints, &netlist, request()).is_ok());
    let steer = Steer::default().with_engine(Some(&MAZE));
    let laying = plan_route_with(&drawing, &footprints, &netlist, request(), steer).unwrap();
    assert!(!laying.tracks.is_empty());
    assert!(laying.vias.is_empty());
    let layer = laying.tracks[0].layer;
    assert!(laying.tracks.iter().all(|t| t.layer == layer));
}

#[test]
fn planning_a_route_or_connection_uses_the_engine_given() {
    let (drawing, footprints) = board();
    let netlist = Netlist::new(&drawing);
    let why =
        plan_route_with(&drawing, &footprints, &netlist, request(), test_engine()).unwrap_err();
    assert_eq!(why.reason, "test finder");
    let mut pours = Pours::default();
    let why = plan_connection_along(
        &drawing,
        &footprints,
        &netlist,
        &mut pours,
        request(),
        test_engine(),
    )
    .unwrap_err();
    assert_eq!(why.reason, "test finder");
}

#[test]
fn suggesting_and_sketching_use_the_engine_given() {
    let (drawing, footprints) = board();
    let mut found = Vec::new();
    suggest_steered(&drawing, &footprints, &wanted(), test_engine(), &mut |s| {
        found.push(s);
        true
    });
    assert_eq!(reasons(&found), ["test finder"]);
    let stroke = [Pt::new(20.0, 20.0), Pt::new(20.0, 30.0)];
    let mut found = Vec::new();
    sketch_using(
        &drawing,
        &footprints,
        &wanted(),
        &stroke,
        Some(&TEST),
        &mut |s| {
            found.push(s);
            true
        },
    );
    assert_eq!(reasons(&found), ["test finder"]);
}

#[test]
fn comparing_routes_every_way_with_the_engine_given() {
    let (drawing, footprints) = board();
    let found = candidates_using(
        &drawing,
        &footprints,
        &wanted(),
        Some(&TEST),
        &mut || true,
        &mut |_| {},
    );
    assert!(!found.is_empty());
    for candidate in &found {
        assert_eq!(reasons(&candidate.suggestions), ["test finder"]);
    }
}

#[test]
fn pairs_use_the_engine_given() {
    let (drawing, footprints) = board();
    let pairs = vec![(
        (end("R1", PAD_A), end("R2", PAD_B)),
        (end("R1", PAD_A), end("R2", PAD_B)),
    )];
    let mut found = Vec::new();
    pair::route_pairs_using(&drawing, &footprints, &pairs, Some(&TEST), &mut |s| {
        found.push(s);
        true
    });
    assert_eq!(reasons(&found)[0], "test finder");
}

#[test]
fn re_routing_uses_the_engine_given() {
    let (drawing, footprints, laying) = laid();
    let board = board_of(&drawing);
    let copper = BoardCopper::new(&drawing, &footprints);
    let re = Reroute::of(board, &copper, laying.tracks[0].id).unwrap();
    let why = reroute_using(&drawing, &footprints, &[re], Some(&TEST), &mut || true).unwrap_err();
    assert_eq!(why, "test finder");
}

#[test]
fn nudging_and_painting_use_the_engine_given() {
    let (drawing, footprints, laying) = laid();
    let why = nudge_using(
        &drawing,
        &footprints,
        laying.route.id,
        Pt::new(20.0, 25.0),
        Pt::new(20.0, 28.0),
        Some(&TEST),
    )
    .unwrap_err();
    assert_eq!(why.reason, "test finder");
    let other = match laying.tracks[0].layer {
        CopperLayer::Top => CopperLayer::Bottom,
        _ => CopperLayer::Top,
    };
    let paint = LayerPaint {
        stroke: vec![Pt::new(15.0, 25.0), Pt::new(25.0, 25.0)],
        radius: 2.0,
        layer: other,
    };
    let painted = paint_layer_using(&drawing, &footprints, &paint, Some(&TEST));
    assert!(painted.relaid.is_empty());
    let failed: Vec<&str> = painted.failed.iter().map(|w| w.reason.as_str()).collect();
    assert_eq!(failed, ["test finder"]);
}

fn names(found: &[ecad_core::suggest::Candidate]) -> Vec<&str> {
    found.iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn one_engine_keeps_todays_names() {
    let (drawing, footprints) = board();
    let found = candidates_among(
        &drawing,
        &footprints,
        &wanted(),
        &[&TOPOLOGICAL],
        &mut || true,
        &mut |_| {},
    );
    assert!(!found.is_empty());
    let known: Vec<&str> = sequencers().iter().map(|s| s.name()).collect();
    for name in names(&found) {
        assert!(known.contains(&name), "{name}");
    }
}

/// [`board`] with an unconnected pad 2 mm off the straight way.
fn board_with_a_block() -> (Drawing, HashMap<String, Footprint>) {
    let (mut drawing, footprints) = board();
    let r3 = part(3, vec![pin(1, Pt::new(0.0, 200.0))]);
    let at = placement(&r3, Pt::new(20.0, 27.0));
    drawing.pages[0].parts.push(r3);
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.placements.push(at);
    (drawing, footprints)
}

/// Routes as Topological does, but with wide tracks, so it goes round
/// what Topological goes between: different copper.
#[derive(Debug)]
struct Wide;

impl RouteEngine for Wide {
    fn id(&self) -> &'static str {
        "lower"
    }
    fn name(&self) -> &'static str {
        "Wide"
    }
    fn about(&self) -> &'static str {
        "Routes with wide tracks"
    }
    fn can(&self) -> Can {
        TOPOLOGICAL.can()
    }
    fn route(
        &self,
        job: &Job,
        request: Request,
        steer: Steer<'_>,
    ) -> Result<Laying, ecad_core::suggest::Why> {
        let request = Request {
            width: Some(3.0),
            ..request
        };
        TOPOLOGICAL.route(job, request, steer)
    }
}

static WIDE: Wide = Wide;

#[test]
fn comparing_two_engines_names_each_way_by_engine() {
    let (drawing, footprints) = board_with_a_block();
    let engines: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &WIDE];
    let found = candidates_among(
        &drawing,
        &footprints,
        &wanted(),
        &engines,
        &mut || true,
        &mut |_| {},
    );
    let names = names(&found);
    assert!(names.iter().all(|n| n.contains(" \u{b7} ")), "{names:?}");
    assert!(names[0].starts_with("Topological \u{b7} "), "{names:?}");
    assert!(names.contains(&"Wide \u{b7} Shortest first"), "{names:?}");
    // Other engines run only Shortest first.
    assert!(!names.iter().any(|n| n.starts_with("Wide \u{b7} Bottom")));
    assert!(!names.iter().any(|n| n.starts_with("Wide \u{b7} Longest")));
}

#[test]
fn best_of_all_runs_every_engine_every_way_and_ranks_them() {
    let (drawing, footprints) = board_with_a_block();
    let engines: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &WIDE];
    let board = drawing.pages[drawing.board_page_index().unwrap()]
        .board
        .clone()
        .unwrap();
    let tried = ecad_core::suggest::ways_tried(&board, &engines, true);
    let mut handed = 0;
    let found = candidates_every(
        &drawing,
        &footprints,
        &wanted(),
        &engines,
        None,
        &mut || true,
        &mut |_| {
            handed += 1;
        },
    );
    // Ways laying the same copper show once, so at most as many as tried.
    assert!(handed <= tried && found.len() == handed);
    assert!(
        ecad_core::suggest::ways_tried(&board, &engines, false) < tried,
        "every way tries more"
    );
    let order = best_first(&found);
    let best = &found[order[0]];
    assert!(found.iter().all(|c| best.cost().compare(&c.cost()).is_le()));
}

#[test]
fn a_pad_under_the_end_on_the_far_face_is_not_taken_for_it() {
    let (mut drawing, footprints) = board();
    // R3 sits under R2, on the bottom, on a net of its own (wired to R4):
    // two pads centred at one spot, on different nets and faces.
    let r3 = part(3, vec![pin(1, Pt::new(0.0, 20.0))]);
    let r4 = part(4, vec![pin(1, Pt::new(50.0, 20.0))]);
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 20.0), Pt::new(50.0, 20.0)],
        )],
        None,
    );
    let under = BoardPlacement {
        side: Some(CopperLayer::Bottom),
        ..placement(&r3, PAD_B)
    };
    let apart = placement(&r4, Pt::new(30.0, 10.0));
    drawing.pages[0].parts.extend([r3, r4, wire]);
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    let r2 = board.placements[1].id;
    // Filed first, where a lookup by the point alone finds it.
    board.placements.insert(0, under);
    board.placements.push(apart);
    let mut found = Vec::new();
    suggest_steered(
        &drawing,
        &footprints,
        &wanted(),
        Steer::default(),
        &mut |s| {
            found.push(s);
            true
        },
    );
    let laying = found[0].result.as_ref().expect("routes to R2's pad");
    let route = laying.records().next().unwrap();
    assert_eq!(route.to_pad.as_ref().map(|p| p.placement), Some(r2));
    assert!(laying.tracks.iter().all(|t| t.layer == CopperLayer::Top));
}

#[test]
fn ways_that_find_nothing_are_kept_apart_and_rank_last() {
    let (drawing, footprints) = board();
    let board = drawing.pages[drawing.board_page_index().unwrap()]
        .board
        .clone()
        .unwrap();
    // The failing engine first, as if it were the one chosen.
    let engines: [&'static dyn RouteEngine; 2] = [&TEST, &TOPOLOGICAL];
    let found = candidates_every(
        &drawing,
        &footprints,
        &wanted(),
        &engines,
        None,
        &mut || true,
        &mut |_| {},
    );
    let failing: Vec<_> = found.iter().filter(|c| c.routed == 0).collect();
    assert_eq!(
        failing.len(),
        ecad_core::suggest::ways_tried(&board, &[&TEST], true)
            - ecad_core::suggest::BUS_SHARE
            - ecad_core::suggest::PATHFINDER_SHARE
            - ecad_core::suggest::MCTS_SHARE
            - ecad_core::suggest::MEND_SHARE
            - ecad_core::suggest::RE_LAY_SHARE,
        "each way that found nothing shows, with its reason"
    );
    assert!(failing.iter().all(|c| c
        .suggestions
        .iter()
        .all(|s| s.result.as_ref().is_err_and(|w| w.reason == "test finder"))));
    let best = &found[best_first(&found)[0]];
    assert!(best.name.starts_with("Topological"), "{}", best.name);
    assert!(best.routed > 0);
}

#[test]
fn the_maze_engine_runs_only_shortest_first_and_never_steers() {
    let (drawing, footprints) = board();
    let engines: [&'static dyn RouteEngine; 2] = [&WIDE, &MAZE];
    let found = candidates_among(
        &drawing,
        &footprints,
        &wanted(),
        &engines,
        &mut || true,
        &mut |_| {},
    );
    let names = names(&found);
    assert!(names.iter().all(|n| !n.starts_with("Maze \u{b7} Bottom")));
    assert!(names.iter().all(|n| !n.starts_with("Maze \u{b7} Longest")));
    // Alone, the maze engine skips the steered way instead of using another engine.
    let alone = candidates_among(
        &drawing,
        &footprints,
        &wanted(),
        &[&MAZE],
        &mut || true,
        &mut |_| {},
    );
    assert!(alone.iter().all(|c| c.name != "Bottom first"));
}

/// Routes as Topological does, under another name.
#[derive(Debug)]
struct Twin;

impl RouteEngine for Twin {
    fn id(&self) -> &'static str {
        "twin"
    }
    fn name(&self) -> &'static str {
        "Twin"
    }
    fn about(&self) -> &'static str {
        "Lays the same copper as Topological"
    }
    fn can(&self) -> Can {
        TOPOLOGICAL.can()
    }
    fn route(
        &self,
        job: &Job,
        request: Request,
        steer: Steer<'_>,
    ) -> Result<Laying, ecad_core::suggest::Why> {
        TOPOLOGICAL.route(job, request, steer)
    }
}

static TWIN: Twin = Twin;

#[test]
fn ways_laying_the_same_copper_across_engines_show_once() {
    let (drawing, footprints) = board();
    let engines: [&'static dyn RouteEngine; 2] = [&TOPOLOGICAL, &TWIN];
    let found = candidates_among(
        &drawing,
        &footprints,
        &wanted(),
        &engines,
        &mut || true,
        &mut |_| {},
    );
    let names = names(&found);
    assert!(!names.iter().any(|n| n.starts_with("Twin")), "{names:?}");
    assert!(!found.is_empty());
}
