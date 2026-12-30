//! Small vias: a connection with no way with the usual via has one with
//! the board's smallest, never one below its rules, unless its net keeps
//! its full size. On its own, as it changes the tuning for its whole
//! process.

mod common;

use std::collections::HashMap;

use common::*;
use ecad_core::model::{Drawing, Page, Part, Primitive, PrimitiveKind};
use ecad_core::net_props::NetProps;
use ecad_core::rules::{Fab, FabLimits};
use ecad_core::suggest::{put, suggest_rip_up, Suggestion};
use ecad_core::topo::Steer;
use ecad_core::tuning::{self, Tuning};
use ecad_core::{Board, CopperLayer, Footprint, Pt, Via};

/// R1 on the top of a strip `height` across, joined to R2 on its bottom:
/// a via needs 0.2 mm to the edge either side.
fn strip(height: f64) -> (Drawing, HashMap<String, Footprint>) {
    let r1 = part("R", 1, "ONE", Pt::new(0.0, 30.0));
    let r2 = part("R", 2, "ONE", Pt::new(50.0, 30.0));
    let ends = vec![Pt::new(0.0, 30.0), Pt::new(50.0, 30.0)];
    let wire = Primitive::new(PrimitiveKind::Wire, ends);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(25.0, 30.0)]);
    label.text = "SDA".into();
    let mut placements = vec![
        placement(&r1, "ONE", Pt::new(2.0, height / 2.0)),
        placement(&r2, "ONE", Pt::new(18.0, height / 2.0)),
    ];
    placements[1].side = Some(CopperLayer::Bottom);
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![
        r1,
        r2,
        Part::new(vec![wire], None),
        Part::new(vec![label], None),
    ];
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(20.0, 0.0),
                Pt::new(20.0, height),
                Pt::new(0.0, height),
            ],
            placements,
            track_width: 0.2,
            clearance: 0.2,
            fab: Fab::Custom,
            fab_limits: FabLimits {
                via_diameter: 0.4,
                drill: 0.2,
                ring: 0.1,
                edge: 0.2,
                ..FabLimits::default()
            },
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let one = Footprint {
        name: "ONE".into(),
        pads: vec![pad(1, Pt::ORIGIN, 0.3)],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("ONE".to_string(), one)]))
}

fn found(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<Suggestion> {
    let ways = wanted(drawing, footprints);
    assert_eq!(ways.len(), 1);
    suggest_rip_up(drawing, footprints, &ways, Steer::default(), &mut || true).unwrap()
}

/// The vias of the one connection routed, its board clean.
fn vias(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(f64, f64)> {
    let mut after = drawing.clone();
    for s in &found(drawing, footprints) {
        put(&mut after, s.result.as_ref().unwrap());
    }
    assert!(wanted(&after, footprints).is_empty());
    assert_eq!(errors(&after, footprints), Vec::<String>::new());
    let size = |v: &Via| (v.diameter, v.drill);
    board_of(&after).vias.iter().map(size).collect()
}

#[test]
fn a_smaller_via_only_where_the_usual_has_no_room_and_the_rules_allow() {
    let mut tuning = Tuning::default();
    tuning.small_via.on = true;
    tuning::set(tuning).unwrap();

    // Room for the usual one: that.
    let (drawing, footprints) = strip(1.2);
    assert_eq!(vias(&drawing, &footprints), [(0.6, 0.3)]);

    // Too tight for it: the board's least.
    let (mut drawing, footprints) = strip(0.9);
    assert_eq!(vias(&drawing, &footprints), [(0.4, 0.2)]);

    // A ring that needs more copper makes it bigger, with room or without.
    board_mut(&mut drawing).fab_limits.ring = 0.14;
    let got = vias(&drawing, &footprints);
    assert!((got[0].0 - 0.48).abs() < 1e-9 && (got[0].1 - 0.2).abs() < 1e-9);
    board_mut(&mut drawing).fab_limits.ring = 0.18;
    assert_eq!(routed(&found(&drawing, &footprints)), 0);
    board_mut(&mut drawing).fab_limits.ring = 0.1;

    // The hole's own clearance widens the ring where the gap falls short.
    board_mut(&mut drawing).fab_limits.bare_hole = Some(0.34);
    let got = vias(&drawing, &footprints);
    assert!((got[0].0 - 0.48).abs() < 1e-9 && (got[0].1 - 0.2).abs() < 1e-9);
    board_mut(&mut drawing).fab_limits.bare_hole = None;

    // No minimums to go by, a net kept at its full size, or one with a
    // current: none.
    board_mut(&mut drawing).fab_limits.via_diameter = 0.0;
    assert_eq!(routed(&found(&drawing, &footprints)), 0);
    board_mut(&mut drawing).fab_limits.via_diameter = 0.4;
    let full = NetProps {
        narrow_ends: Some(false),
        ..NetProps::default()
    };
    let carries = NetProps {
        current: Some(0.1),
        ..NetProps::default()
    };
    for props in [full, carries] {
        drawing.set_net_props("SDA", props);
        assert_eq!(routed(&found(&drawing, &footprints)), 0);
    }
}
