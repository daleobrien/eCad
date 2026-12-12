//! Cheap trial routing (R12): a run grows one router with each route it
//! lays (`Router::lay`) rather than making one afresh for every
//! connection. A grown router must route the next connection exactly as a
//! router made from the board with the first route on it does.
//!
//! The boards here have two connections where the second must go round
//! the first. Layings are compared by their copper, as each has new ids.

use std::collections::HashMap;

use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::route::Router;
use ecad_core::suggest::{
    plan_connection_along, plan_connection_in, plan_route_in, plan_route_with, put, Pours, Request,
};
use ecad_core::topo::Steer;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Zone};
use uuid::Uuid;

const SMD: &str = "SMD";

fn footprints() -> HashMap<String, Footprint> {
    let smd = Footprint {
        name: SMD.into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.5, 1.5),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    HashMap::from([(SMD.to_string(), smd)])
}

/// A 60 × 40 mm board of `layers` layers with an SMD pad at each point
/// given, each list of points wired to a net of its own.
fn board(nets: &[&[Pt]], layers: u32) -> Drawing {
    let mut parts = Vec::new();
    let mut placements = Vec::new();
    let mut index = 0;
    for (k, pads) in nets.iter().enumerate() {
        let y = 20.0 * k as f64;
        for (i, at) in pads.iter().enumerate() {
            index += 1;
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(50.0 * i as f64, y)]);
            pin.number = 1;
            pin.radius = 10.0;
            let info = PartInfo {
                prefix: "R".into(),
                index: Some(index),
                footprint: SMD.into(),
                ..PartInfo::default()
            };
            let part = Part::new(vec![pin], Some(info));
            placements.push(BoardPlacement {
                id: Uuid::new_v4(),
                part: part.id,
                footprint: SMD.into(),
                offset: *at,
                ..BoardPlacement::default()
            });
            parts.push(part);
        }
        parts.push(Part::new(
            vec![Primitive::new(
                PrimitiveKind::Wire,
                vec![Pt::new(0.0, y), Pt::new(50.0 * (pads.len() - 1) as f64, y)],
            )],
            None,
        ));
    }
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(60.0, 0.0),
                Pt::new(60.0, 40.0),
                Pt::new(0.0, 40.0),
            ],
            placements,
            layer_count: layers,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing
}

/// Put a pour on the bottom of the net of the pad at `at`.
fn pour(drawing: &mut Drawing, at: Pt) {
    let copper = BoardCopper::new(drawing, &footprints());
    let net = copper
        .pads
        .iter()
        .find(|p| p.center.distance(at) < 1e-6)
        .and_then(|p| p.net)
        .unwrap();
    let name = Netlist::new(drawing).nets[net].name.clone();
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_mut().unwrap();
    board.zones.push(Zone::new(&name, CopperLayer::Bottom));
}

fn request(from: Pt, to: Pt) -> Request {
    Request {
        from,
        from_layers: None,
        to,
        to_layers: None,
        width: None,
    }
}

/// The index of the pad centred at `at` among `router`'s pads.
fn pad_at(router: &Router, at: Pt) -> usize {
    router
        .copper()
        .pads
        .iter()
        .position(|p| p.center.distance(at) < 1e-6)
        .unwrap()
}

/// A laying's copper: tracks' layer, width and points, vias' place and
/// size, to the micrometre.
fn copper_of(laying: &Laying) -> Vec<String> {
    let um = |v: f64| (v * 1000.0).round() as i64;
    let mut out: Vec<String> = laying
        .tracks
        .iter()
        .map(|t| {
            let points: Vec<(i64, i64)> = t.points.iter().map(|p| (um(p.x), um(p.y))).collect();
            format!("{:?} {} {points:?}", t.layer, um(t.width))
        })
        .chain(laying.vias.iter().map(|v| {
            format!(
                "via {} {} {} {}",
                um(v.at.x),
                um(v.at.y),
                um(v.diameter),
                um(v.drill)
            )
        }))
        .collect();
    out.sort();
    out
}

#[test]
fn a_grown_router_plans_like_a_new_one() {
    // One layer: A's track across the middle, B's from below it to above,
    // which must go round A's.
    let (a, b) = (
        (Pt::new(15.0, 20.0), Pt::new(45.0, 20.0)),
        (Pt::new(30.0, 8.0), Pt::new(30.0, 32.0)),
    );
    let drawing = board(&[&[a.0, a.1], &[b.0, b.1]], 1);
    let fp = footprints();
    let netlist = Netlist::new(&drawing);
    let steer = Steer::default();
    let first = plan_route_with(&drawing, &fp, &netlist, request(a.0, a.1), steer).unwrap();
    let mut laid = drawing.clone();
    put(&mut laid, &first);

    let mut router = Router::new(&drawing, &fp).unwrap();
    router.lay(&first, pad_at(&router, a.0));
    let grown = plan_route_in(&router, &laid, &netlist, request(b.0, b.1), steer).unwrap();
    let new = plan_route_with(&laid, &fp, &netlist, request(b.0, b.1), steer).unwrap();
    assert_eq!(copper_of(&grown), copper_of(&new));
    // It went round A's track: not the way it takes on the bare board.
    let bare = plan_route_with(&drawing, &fp, &netlist, request(b.0, b.1), steer).unwrap();
    assert_ne!(copper_of(&grown), copper_of(&bare));
}

#[test]
fn a_grown_router_joins_through_a_pour_like_a_new_one() {
    // Two layers, N's pour on the bottom: N's far pads join it by stubs to
    // vias. M's track runs past N's pad A and must go round its stub; N's
    // third pad joins A through the pour.
    let (a, b, c) = (
        Pt::new(10.0, 20.0),
        Pt::new(50.0, 20.0),
        Pt::new(30.0, 32.0),
    );
    let m = (Pt::new(11.5, 10.0), Pt::new(11.5, 30.0));
    let mut drawing = board(&[&[a, b, c], &[m.0, m.1]], 2);
    pour(&mut drawing, a);
    let fp = footprints();
    let netlist = Netlist::new(&drawing);
    let steer = Steer::default();
    let first = plan_connection_along(
        &drawing,
        &fp,
        &netlist,
        &mut Pours::default(),
        request(a, b),
        steer,
    )
    .unwrap();
    assert!(!first.vias.is_empty(), "stubs down to the pour");
    let mut laid = drawing.clone();
    Pours::default().put(&mut laid, &first);

    let mut router = Router::new(&drawing, &fp).unwrap();
    router.lay(&first, pad_at(&router, a));
    for (from, to) in [m, (c, a)] {
        let grown = plan_connection_in(
            &router,
            &laid,
            &fp,
            &netlist,
            &mut Pours::default(),
            request(from, to),
            steer,
        )
        .unwrap();
        let new = plan_connection_along(
            &laid,
            &fp,
            &netlist,
            &mut Pours::default(),
            request(from, to),
            steer,
        )
        .unwrap();
        assert_eq!(copper_of(&grown), copper_of(&new));
        // Not the way it takes on the bare board: M's goes round A's
        // stub, and N's needs no stub from A once A is on the pour.
        let bare = plan_connection_along(
            &drawing,
            &fp,
            &netlist,
            &mut Pours::default(),
            request(from, to),
            steer,
        )
        .unwrap();
        assert_ne!(copper_of(&grown), copper_of(&bare));
    }
}
