//! Small vias: a connection with no way with the usual via has one with
//! the board's smallest, never one below its rules, unless its net keeps
//! its full size, and none unless the run is allowed them.

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use common::*;
use ecad_core::board::allowing_small_vias;
use ecad_core::engine::{default_engine, RouteEngine};
use ecad_core::model::{Drawing, Page, Part, Primitive, PrimitiveKind};
use ecad_core::net_props::NetProps;
use ecad_core::rules::{Fab, FabLimits};
use ecad_core::suggest::job::{self, improve};
use ecad_core::suggest::Effort;
use ecad_core::suggest::{put, suggest_rip_up, Suggestion};
use ecad_core::topo::Steer;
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
            small_vias: true,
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
    // Room for the usual one: that.
    let (drawing, footprints) = strip(1.2);
    assert_eq!(vias(&drawing, &footprints), [(0.6, 0.3)]);

    // The usual one is bigger where the board's least ring is.
    let (mut wide, footprints) = strip(1.2);
    board_mut(&mut wide).fab_limits.ring = 0.2;
    let got = vias(&wide, &footprints);
    assert!((got[0].0 - 0.7).abs() < 1e-9 && got[0].1 == 0.3, "{got:?}");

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
    board_mut(&mut drawing).fab_limits.plated_hole = Some(0.34);
    let got = vias(&drawing, &footprints);
    assert!((got[0].0 - 0.48).abs() < 1e-9 && (got[0].1 - 0.2).abs() < 1e-9);
    board_mut(&mut drawing).fab_limits.plated_hole = None;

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

/// JLCPCB's keeps the usual hole, so it costs no more, and Design Check is
/// happy with it.
#[test]
fn at_jlcpcb_its_hole_is_the_usual_one() {
    for (layers, height, size) in [(2, 0.95, 0.5), (4, 0.88, 0.45)] {
        let (mut drawing, footprints) = strip(height);
        let board = board_mut(&mut drawing);
        (board.fab, board.layer_count) = (Fab::Jlcpcb, layers);
        assert_eq!(vias(&drawing, &footprints), [(size, 0.3)]);
        board_mut(&mut drawing).small_vias = false;
        assert_eq!(routed(&found(&drawing, &footprints)), 0);
    }
}

/// Route's ways and Improve's and Combine's boards have small vias only when
/// the run is allowed them, and the board kept doesn't say it was.
#[test]
fn every_kind_of_run_uses_them_only_when_allowed() {
    let (drawing, footprints) = strip(0.9);
    let users = allowing_small_vias(&Arc::new(drawing), false);
    assert!(Arc::ptr_eq(&users, &allowing_small_vias(&users, false)));
    assert_eq!(board_of(&users).smaller_via(), Some((0.4, 0.2)));
    let engines: Vec<&'static dyn RouteEngine> = vec![default_engine()];
    for on in [false, true] {
        let given = allowing_small_vias(&users, on);
        let ways = job::Job::new(job::Asked {
            drawing: given.clone(),
            footprints: footprints.clone(),
            wanted: wanted(&users, &footprints),
            engines: engines.clone(),
            push: false,
        });
        ways.start().unwrap().go();
        assert_eq!(ways.found().iter().any(|way| way.routed == 1), on);
        for effort in [Effort::Quick, Effort::Routed, Effort::Thorough] {
            let job = improve::ImproveJob::new(improve::Asked {
                drawing: given.clone(),
                footprints: footprints.clone(),
                engines: engines.clone(),
                effort,
                steps: 60,
                shorten: None,
                scope: None,
                neater: false,
            });
            assert!(job.asked().still(&users));
            job.start().unwrap().go();
            let Some(found) = job.found() else {
                assert!(!on, "{effort:?} found none");
                continue;
            };
            assert!(on, "{effort:?} wasn't allowed");
            let kept = found.onto(&users);
            let board = board_of(&kept);
            assert!(!board.small_vias);
            assert!(board
                .vias
                .iter()
                .all(|v| (v.diameter, v.drill) == (0.4, 0.2)));
            assert_eq!(wanted(&kept, &footprints).len(), 0);
        }
    }
}
