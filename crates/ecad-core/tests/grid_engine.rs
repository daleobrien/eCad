//! The grid engine (R4) routes by the board's rules: round a keep-out, and
//! clear of other copper, so Design Check finds no spacing problems.

use std::collections::HashMap;

use ecad_core::band::Style;
use ecad_core::checks::{self, Rule};
use ecad_core::engine::GRID;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::route::Router;
use ecad_core::suggest::{put, route_along, Request, Setup};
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

/// A square keep-out 6 mm across, centred between the pads.
fn square() -> Keepout {
    let (x, y) = (20.0, 25.0);
    Keepout::new(vec![
        Pt::new(x - 3.0, y - 3.0),
        Pt::new(x + 3.0, y - 3.0),
        Pt::new(x + 3.0, y + 3.0),
        Pt::new(x - 3.0, y + 3.0),
    ])
}

/// R1 pin 1 wired to R2 pin 1, their pads 20 mm apart, `keepout` between
/// them.
fn board(keepouts: Vec<Keepout>, obstacle: bool) -> (Drawing, HashMap<String, Footprint>) {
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
    let mut placements = vec![placement(&r1, PAD_A), placement(&r2, PAD_B)];
    if obstacle {
        placements.push(placement(&r3, Pt::new(20.0, 25.0)));
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, wire, r3];
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            keepouts,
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

/// Routes the request with the grid engine and puts the laying on a copy.
fn grid_route(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
) -> (Drawing, Vec<Vec<Pt>>) {
    let router = Router::new(drawing, footprints).unwrap();
    let setup = Setup {
        outline: vec![
            Pt::new(0.0, 10.0),
            Pt::new(40.0, 10.0),
            Pt::new(40.0, 40.0),
            Pt::new(0.0, 40.0),
        ],
        stack: vec![CopperLayer::Top],
        track_width: WIDTH,
        via: (0.6, 0.3),
    };
    let steer = Steer {
        engine: Some(&GRID),
        ..Steer::default()
    };
    let request = Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    };
    let laying = route_along(&router, &setup, |_| Style::Diagonal, request, steer).unwrap();
    assert!(laying.vias.is_empty());
    let mut after = drawing.clone();
    put(&mut after, &laying);
    let tracks = laying.tracks.iter().map(|t| t.points.clone()).collect();
    (after, tracks)
}

#[test]
fn the_grid_engine_respects_keep_outs() {
    let (drawing, footprints) = board(vec![square()], false);
    let (after, tracks) = grid_route(&drawing, &footprints);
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
    let inside: Vec<_> = checks::run(&after, &footprints, None)
        .open
        .into_iter()
        .filter(|i| i.rule == Rule::InKeepout)
        .collect();
    assert!(inside.is_empty());
}

#[test]
fn the_grid_engine_leaves_no_spacing_problems() {
    // A part on no net sits right between the two pads.
    let (drawing, footprints) = board(Vec::new(), true);
    let (after, tracks) = grid_route(&drawing, &footprints);
    let swing = tracks
        .iter()
        .flatten()
        .map(|p| (p.y - 25.0).abs())
        .fold(0.0, f64::max);
    assert!(swing > 1.0, "the route didn't go round: {swing}");
    let close: Vec<_> = checks::run(&after, &footprints, None)
        .open
        .into_iter()
        .filter(|i| i.rule == Rule::TooClose)
        .map(|i| i.message)
        .collect();
    assert!(close.is_empty(), "{close:?}");
}
