//! Tracks drawn by [`ecad_core::draw_track::draw_track`]: on a net, joining
//! its pads, and refused where they'd break a rule.

mod common;

use std::collections::HashMap;
use std::path::Path;

use common::{board_mut, board_of};
use ecad_core::connections::Connections;
use ecad_core::draw_track::{draw_track, DrawRefused, Drawn};
use ecad_core::footprint::Footprint;
use ecad_core::model::Drawing;
use ecad_core::{kicad, BoardCopper, CopperLayer, Pt};

const TOP: CopperLayer = CopperLayer::Top;

/// Two parts, two connections that cross: GND from (5, 5.8) to (15, 4.2),
/// /A from (5, 4.2) to (15, 5.8).
fn crossed() -> (Drawing, HashMap<String, Footprint>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kicad/crossed.kicad_pcb");
    let imported = kicad::import_board_file(&path).unwrap();
    (imported.drawing, imported.footprints.into_iter().collect())
}

fn points(list: &[(f64, f64)]) -> Vec<Pt> {
    list.iter().map(|&(x, y)| Pt::new(x, y)).collect()
}

/// GND round the outside.
fn gnd() -> Vec<Pt> {
    points(&[
        (5.0, 5.8),
        (5.0, 8.0),
        (18.0, 8.0),
        (18.0, 4.2),
        (15.0, 4.2),
    ])
}

#[test]
fn a_track_joins_its_net_at_the_nets_width() {
    let (mut drawing, footprints) = crossed();
    let mut backwards = drawing.clone();
    let Drawn { track, net, width } =
        draw_track(&mut drawing, &footprints, TOP, &gnd(), None).unwrap();
    assert_eq!(net.as_deref(), Some("GND"));
    let board = board_of(&drawing);
    assert!(width > board.track_width);
    assert_eq!(board.tracks.len(), 1);
    let drawn = &board.tracks[0];
    assert_eq!((drawn.id, drawn.width), (track, width));
    assert_eq!(drawn.points, gnd());
    assert!(board.routes[0].intact(board));
    let copper = BoardCopper::new(&drawing, &footprints);
    assert_eq!(Connections::new(&copper).list.len(), 1);

    // From the open to a pad: the pad's net all the same.
    let mut way = gnd();
    way.remove(0);
    let drawn = draw_track(&mut backwards, &footprints, TOP, &way, Some(0.3)).unwrap();
    assert_eq!((drawn.net.as_deref(), drawn.width), (Some("GND"), 0.3));
}

#[test]
fn a_track_that_breaks_a_rule_is_refused_and_leaves_the_board() {
    let (mut drawing, footprints) = crossed();
    let before = drawing.clone();
    let mut refused = |layer, list: &[(f64, f64)], width| {
        let refused = draw_track(&mut drawing, &footprints, layer, &points(list), width);
        assert_eq!(drawing, before);
        refused.unwrap_err()
    };
    // Straight to the other net's pad.
    let why = refused(TOP, &[(5.0, 5.8), (15.0, 5.8)], None);
    let DrawRefused::Blocked { at, reason } = &why else {
        panic!("{why:?}");
    };
    assert!(at.distance(Pt::new(15.0, 5.8)) < 1e-9, "{at:?}");
    assert!(reason.contains("R2 pad 2 on /A"), "{reason}");
    assert!(why.to_string().ends_with("at (15.00, 5.80)"), "{why}");

    let line = [(5.0, 5.8), (5.0, 8.0)];
    let inner = CopperLayer::Inner(1);
    assert_eq!(refused(inner, &line, None), DrawRefused::NoLayer(inner));
    let off = refused(TOP, &[(5.0, 5.8), (5.0, 12.0)], None);
    assert_eq!(off, DrawRefused::OffBoard(Pt::new(5.0, 12.0)));
    let narrow = refused(TOP, &line, Some(0.01));
    assert!(matches!(narrow, DrawRefused::Narrow { .. }));
    let short = refused(TOP, &[(5.0, 5.8), (5.0, 5.8)], None);
    assert_eq!(short, DrawRefused::Short);
}

#[test]
fn a_track_across_a_keepout_is_refused_and_no_board_has_none() {
    let (mut drawing, footprints) = crossed();
    let area = points(&[(4.0, 7.0), (6.0, 7.0), (6.0, 9.0), (4.0, 9.0)]);
    let keepout = ecad_core::Keepout::new(area);
    board_mut(&mut drawing).keepouts.push(keepout);
    let refused = draw_track(&mut drawing, &footprints, TOP, &gnd(), None);
    assert!(matches!(refused, Err(DrawRefused::Blocked { .. })));
    let mut empty = Drawing::new_drawing();
    let refused = draw_track(&mut empty, &footprints, TOP, &gnd(), None);
    assert_eq!(refused, Err(DrawRefused::NoBoard));
}
