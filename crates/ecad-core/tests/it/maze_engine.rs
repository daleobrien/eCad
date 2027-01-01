//! The maze engine (R10) routes by the board's rules: round an obstacle,
//! clear of keep-outs and other copper, through a via to change layer, and
//! over the whole board when the box round the two ends is blocked.

use std::collections::HashMap;

use ecad_core::band::Style;
use ecad_core::checks::{self, Rule};
use ecad_core::engine::MAZE;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::route::Router;
use ecad_core::suggest::{put, route_along, Request, Setup, Why};
use ecad_core::topo::Steer;
use ecad_core::{Board, BoardPlacement, CopperLayer, Keepout, Pt};
use uuid::Uuid;

const WIDTH: f64 = 0.25;
const PAD_A: Pt = Pt { x: 10.0, y: 25.0 };
const PAD_B: Pt = Pt { x: 30.0, y: 25.0 };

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

/// A keep-out over `lo`–`hi`.
fn keepout(lo: Pt, hi: Pt) -> Keepout {
    Keepout::new(vec![
        Pt::new(lo.x, lo.y),
        Pt::new(hi.x, lo.y),
        Pt::new(hi.x, hi.y),
        Pt::new(lo.x, hi.y),
    ])
}

/// A square keep-out 6 mm across, centred between the pads.
fn square() -> Keepout {
    keepout(Pt::new(17.0, 22.0), Pt::new(23.0, 28.0))
}

/// What's on the board besides R1 and R2.
#[derive(Default)]
struct Extras {
    keepouts: Vec<Keepout>,
    /// R3, on no net, right between the pads.
    obstacle: bool,
    /// R2 on the bottom.
    r2_below: bool,
}

/// R1 pin 1 wired to R2 pin 1, their pads 20 mm apart.
fn board(extras: Extras) -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part(1, vec![pin(1, Pt::new(0.0, 0.0))]);
    let r2 = part(2, vec![pin(1, Pt::new(50.0, 0.0))]);
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let r3 = part(3, vec![pin(1, Pt::new(100.0, 0.0))]);
    let mut second = placement(&r2, PAD_B);
    if extras.r2_below {
        second.side = Some(CopperLayer::Bottom);
    }
    let mut placements = vec![placement(&r1, PAD_A), second];
    if extras.obstacle {
        placements.push(placement(&r3, Pt::new(20.0, 25.0)));
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, wire, r3];
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            keepouts: extras.keepouts,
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

/// Routes R1 to R2 with the maze engine on copper layers `stack`.
fn maze_route(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    stack: Vec<CopperLayer>,
) -> Result<Laying, Why> {
    let router = Router::new(drawing, footprints).unwrap();
    let setup = Setup {
        outline: vec![
            Pt::new(0.0, 10.0),
            Pt::new(40.0, 10.0),
            Pt::new(40.0, 40.0),
            Pt::new(0.0, 40.0),
        ]
        .into(),
        stack,
        track_width: WIDTH,
        via: (0.6, 0.3),
    };
    let steer = Steer {
        engine: Some(&MAZE),
        ..Steer::default()
    };
    let request = Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    };
    route_along(&router, &setup, |_| Style::Diagonal, request, steer)
}

/// The laying put on a copy of `drawing`, and its tracks' points.
fn laid(drawing: &Drawing, laying: &Laying) -> (Drawing, Vec<Vec<Pt>>) {
    let mut after = drawing.clone();
    put(&mut after, laying);
    let tracks = laying.tracks.iter().map(|t| t.points.clone()).collect();
    (after, tracks)
}

/// The Design Check problems of `rule` on `drawing`.
fn problems(drawing: &Drawing, footprints: &HashMap<String, Footprint>, rule: Rule) -> Vec<String> {
    checks::run(drawing, footprints, None)
        .open
        .into_iter()
        .filter(|i| i.rule == rule)
        .map(|i| i.message)
        .collect()
}

#[test]
fn maze_routes_a_clear_board() {
    let (drawing, footprints) = board(Extras::default());
    let laying = maze_route(&drawing, &footprints, vec![CopperLayer::Top]).unwrap();
    assert!(laying.vias.is_empty());
    assert!(!laying.tracks.is_empty());
    let length: f64 = laying
        .tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    assert!(length < 1.2 * PAD_A.distance(PAD_B), "{length}");
}

#[test]
fn maze_goes_round_an_obstacle_with_no_spacing_problems() {
    let extras = Extras {
        obstacle: true,
        ..Extras::default()
    };
    let (drawing, footprints) = board(extras);
    let laying = maze_route(&drawing, &footprints, vec![CopperLayer::Top]).unwrap();
    let (after, tracks) = laid(&drawing, &laying);
    let swing = tracks
        .iter()
        .flatten()
        .map(|p| (p.y - 25.0).abs())
        .fold(0.0, f64::max);
    assert!(swing > 1.0, "the route didn't go round: {swing}");
    let close = problems(&after, &footprints, Rule::TooClose);
    assert!(close.is_empty(), "{close:?}");
}

#[test]
fn maze_respects_keep_outs() {
    let extras = Extras {
        keepouts: vec![square()],
        ..Extras::default()
    };
    let (drawing, footprints) = board(extras);
    let laying = maze_route(&drawing, &footprints, vec![CopperLayer::Top]).unwrap();
    let (after, tracks) = laid(&drawing, &laying);
    let k = square();
    assert!(!tracks.is_empty());
    for points in &tracks {
        for w in points.windows(2) {
            let d = k.distance_to_segment(w[0], w[1]);
            assert!(
                d >= WIDTH / 2.0 - 1e-3,
                "{d:.2} mm from the keep-out: {points:?}"
            );
        }
    }
    let inside = problems(&after, &footprints, Rule::InKeepout);
    assert!(inside.is_empty(), "{inside:?}");
}

#[test]
fn maze_takes_a_via_to_change_layer() {
    let extras = Extras {
        r2_below: true,
        ..Extras::default()
    };
    let (drawing, footprints) = board(extras);
    let stack = vec![CopperLayer::Top, CopperLayer::Bottom];
    let laying = maze_route(&drawing, &footprints, stack).unwrap();
    assert_eq!(laying.vias.len(), 1, "{:?}", laying.vias);
    let on = |layer| laying.tracks.iter().any(|t| t.layer == layer);
    assert!(on(CopperLayer::Top) && on(CopperLayer::Bottom));
    let (after, _) = laid(&drawing, &laying);
    let close = problems(&after, &footprints, Rule::TooClose);
    assert!(close.is_empty(), "{close:?}");
}

#[test]
fn maze_says_why_when_there_is_no_way() {
    let extras = Extras {
        keepouts: vec![keepout(Pt::new(19.0, 10.0), Pt::new(21.0, 40.0))],
        ..Extras::default()
    };
    let (drawing, footprints) = board(extras);
    assert!(maze_route(&drawing, &footprints, vec![CopperLayer::Top]).is_err());
}

#[test]
fn maze_grows_its_search_to_the_whole_board() {
    let extras = Extras {
        keepouts: vec![keepout(Pt::new(19.0, 10.0), Pt::new(21.0, 35.0))],
        ..Extras::default()
    };
    let (drawing, footprints) = board(extras);
    let laying = maze_route(&drawing, &footprints, vec![CopperLayer::Top]).unwrap();
    let top = laying
        .tracks
        .iter()
        .flat_map(|t| t.points.iter())
        .map(|p| p.y)
        .fold(f64::MIN, f64::max);
    assert!(top > 30.0, "the route stayed in the box: {top}");
}
