use std::collections::HashSet;

use super::*;
use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::rules::{FabLimits, NetLimits};
use crate::suggest::route_along;
use crate::test_copper::{copper, pad};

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
