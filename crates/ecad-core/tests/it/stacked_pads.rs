//! Two pads of one net overlapping on opposite faces (footprints on both
//! sides of the board, at one spot or a little apart): the connection
//! between them is still to make, and the router makes it with one via
//! lying all inside both pads, whether or not either pad is routed
//! elsewhere already. Pads that overlap too little for that are routed
//! as before.

use std::collections::HashMap;

use ecad_core::connections::Connections;
use ecad_core::engine::engines;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::keepout::Keepout;
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::suggest::{joined, plan_connection_along, put, Pours, Request};
use ecad_core::topo::Steer;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track};
use uuid::Uuid;

const SMD: &str = "SMD";
/// The top pad's spot (R1).
const A: Pt = Pt { x: 10.0, y: 20.0 };
/// A third pad of the net, on the top (R3).
const C: Pt = Pt { x: 50.0, y: 30.0 };
/// The pads' side, millimetres.
const SIDE: f64 = 1.5;
/// The router's via diameter on these boards.
const VIA: f64 = 0.6;

fn footprints() -> HashMap<String, Footprint> {
    let smd = Footprint {
        name: SMD.into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(SIDE, SIDE),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    HashMap::from([(SMD.to_string(), smd)])
}

/// A 60 × 40 mm two-layer board: R1 on the top at A, R2 on the bottom at
/// `b`, R3 on the top at C, all on one net; and `tracks`.
fn board(b: Pt, tracks: Vec<Track>) -> Drawing {
    let spots = [(A, None), (b, Some(CopperLayer::Bottom)), (C, None)];
    let parts: Vec<Part> = (0..spots.len())
        .map(|i| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(i as f64 * 50.0, 0.0)]);
            pin.number = 1;
            pin.radius = 10.0;
            let info = PartInfo {
                prefix: "R".into(),
                index: Some(i as i32 + 1),
                footprint: SMD.into(),
                ..PartInfo::default()
            };
            Part::new(vec![pin], Some(info))
        })
        .collect();
    let placements = parts
        .iter()
        .zip(spots)
        .map(|(part, (at, side))| BoardPlacement {
            id: Uuid::new_v4(),
            part: part.id,
            footprint: SMD.into(),
            offset: at,
            side,
            ..BoardPlacement::default()
        })
        .collect();
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::ORIGIN, Pt::new(100.0, 0.0)],
        )],
        None,
    );
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages[0].parts.push(wire);
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(60.0, 0.0),
                Pt::new(60.0, 40.0),
                Pt::new(0.0, 40.0),
            ],
            placements,
            tracks,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing
}

/// A top track from R1 to R3: R1 routed elsewhere.
fn routed() -> Vec<Track> {
    vec![Track::new(CopperLayer::Top, 0.25, vec![A, C])]
}

/// A keep-out for vias alone over the board's lower part, from `y` down.
fn no_vias_below(drawing: &mut Drawing, y: f64) {
    let page = drawing.board_page_index().unwrap();
    let mut keepout = Keepout::new(vec![
        Pt::new(0.0, y),
        Pt::new(60.0, y),
        Pt::new(60.0, 40.0),
        Pt::new(0.0, 40.0),
    ]);
    keepout.tracks = false;
    keepout.pours = false;
    keepout.parts = false;
    drawing.pages[page]
        .board
        .as_mut()
        .unwrap()
        .keepouts
        .push(keepout);
}

/// Whether a via `VIA` across at `p` lies all inside the square pad
/// centred at `centre`.
fn inside(p: Pt, centre: Pt) -> bool {
    let room = (SIDE - VIA) / 2.0 + 1e-9;
    (p.x - centre.x).abs() <= room && (p.y - centre.y).abs() <= room
}

/// Each engine's laying for the connection between R1 and R2, which
/// must be still to make; and that the laying joins them once put.
fn lay(drawing: &Drawing, b: Pt) -> Vec<(&'static str, Laying)> {
    let fp = footprints();
    let copper = BoardCopper::new(drawing, &fp);
    let wanted = Connections::new(&copper)
        .list
        .into_iter()
        .find(|c| [c.from.at, c.to.at] == [A, b] || [c.from.at, c.to.at] == [b, A])
        .expect("R1 to R2 is a connection still to make");
    let mut pours = Pours::default();
    assert!(
        !joined(drawing, &fp, &mut pours, wanted.from.at, wanted.to.at),
        "two pads, not one pad twice"
    );
    let netlist = Netlist::new(drawing);
    let request = Request {
        from: wanted.from.at,
        from_layers: None,
        to: wanted.to.at,
        to_layers: None,
        width: None,
    };
    engines()
        .iter()
        .map(|&engine| {
            let steer = Steer::default().with_engine(Some(engine));
            let laying = plan_connection_along(drawing, &fp, &netlist, &mut pours, request, steer)
                .unwrap_or_else(|why| panic!("{}: {}", engine.name(), why.reason));
            let mut after = drawing.clone();
            put(&mut after, &laying);
            let copper = BoardCopper::new(&after, &fp);
            let group = |at: Pt| {
                let i = copper
                    .pads
                    .iter()
                    .position(|p| p.center.distance(at) < 1e-6 && (at != A || !p.bottom))
                    .unwrap();
                copper.group[i]
            };
            let r2 = copper
                .pads
                .iter()
                .position(|p| p.bottom)
                .map(|i| copper.group[i])
                .unwrap();
            assert_eq!(group(A), r2, "{}: R1 and R2 joined", engine.name());
            (engine.name(), laying)
        })
        .collect()
}

/// Each engine joins R1 and R2 by one via inside both, and no track.
fn one_via_in_both(drawing: &Drawing, b: Pt) -> Vec<Pt> {
    lay(drawing, b)
        .into_iter()
        .map(|(name, laying)| {
            assert_eq!(laying.vias.len(), 1, "{name}: one via");
            assert!(laying.tracks.is_empty(), "{name}: no track");
            let at = laying.vias[0].at;
            assert!(inside(at, A) && inside(at, b), "{name}: in both: {at:?}");
            at
        })
        .collect()
}

#[test]
fn stacked_pads_at_one_spot_are_joined_by_a_via_in_them() {
    for at in one_via_in_both(&board(A, Vec::new()), A) {
        assert!(at.distance(A) < 1e-6, "in the middle: {at:?}");
    }
}

#[test]
fn stacked_pads_are_joined_when_the_top_one_is_routed_elsewhere() {
    one_via_in_both(&board(A, routed()), A);
}

#[test]
fn offset_pads_take_a_via_halfway_in_their_overlap() {
    let b = A + Pt::new(0.6, 0.0);
    for tracks in [Vec::new(), routed()] {
        for at in one_via_in_both(&board(b, tracks), b) {
            assert!(at.distance(Pt::new(10.3, 20.0)) < 0.05, "halfway: {at:?}");
        }
    }
}

#[test]
fn the_via_moves_within_the_overlap_to_where_it_fits() {
    // No vias below y = 20: the via sits as low as it can, still inside.
    let b = A + Pt::new(0.6, 0.0);
    let mut drawing = board(b, Vec::new());
    no_vias_below(&mut drawing, 20.0);
    for at in one_via_in_both(&drawing, b) {
        assert!(
            at.y + VIA / 2.0 <= 20.0 + 1e-6,
            "clear of the keep-out: {at:?}"
        );
        assert!(at.y > 19.6, "as near halfway as fits: {at:?}");
    }
}

#[test]
fn too_little_overlap_is_routed_as_before() {
    // 0.5 mm of overlap: too little for a 0.6 mm via inside both.
    let b = A + Pt::new(1.0, 0.0);
    for (name, laying) in lay(&board(b, Vec::new()), b) {
        assert_eq!(laying.vias.len(), 1, "{name}: a via to change face");
        assert!(!laying.tracks.is_empty(), "{name}: with a track");
    }
}

#[test]
fn where_no_via_fits_in_the_overlap_it_is_routed_as_before() {
    let b = A + Pt::new(0.6, 0.0);
    let mut drawing = board(b, Vec::new());
    no_vias_below(&mut drawing, 18.0);
    for (name, laying) in lay(&drawing, b) {
        assert!(!laying.tracks.is_empty(), "{name}: with a track");
        assert!(
            laying.vias.iter().all(|v| v.at.y < 18.0),
            "{name}: via clear"
        );
    }
}

#[test]
fn pads_apart_on_opposite_faces_take_the_short_way_down() {
    // R2 10 mm below R1: a via at one end and a track straight across,
    // never a detour out to a via far off the line.
    let b = A + Pt::new(0.0, -10.0);
    for tracks in [Vec::new(), routed()] {
        for (name, laying) in lay(&board(b, tracks), b) {
            assert_eq!(laying.vias.len(), 1, "{name}: one via");
            assert!(laying.length() < 11.0, "{name}: {:.1} mm", laying.length());
        }
    }
}

/// `drawing` with vias kept out of pads.
fn no_vias_in_pads(mut drawing: Drawing) -> Drawing {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap().vias_in_pads = false;
    drawing
}

/// Whether a via `VIA` across at `p` touches the square pad centred at
/// `centre`.
fn touches(p: Pt, centre: Pt) -> bool {
    let out = |d: f64| (d.abs() - SIDE / 2.0).max(0.0);
    out(p.x - centre.x).hypot(out(p.y - centre.y)) < VIA / 2.0 - 1e-6
}

#[test]
fn with_vias_kept_out_of_pads_the_via_goes_beside_them() {
    // Stacked, overlapping, and well apart: always out of both pads, by a
    // short way.
    for (by, most) in [
        (Pt::new(0.0, 0.0), 5.0),
        (Pt::new(0.6, 0.0), 5.0),
        (Pt::new(0.0, -10.0), 13.0),
    ] {
        let b = A + by;
        for tracks in [Vec::new(), routed()] {
            for (name, laying) in lay(&no_vias_in_pads(board(b, tracks)), b) {
                assert!(!laying.vias.is_empty(), "{name}: a via to change face");
                for via in &laying.vias {
                    let at = via.at;
                    assert!(!touches(at, A) && !touches(at, b), "{name}: {by:?} {at:?}");
                }
                let long = laying.length();
                assert!(long < most, "{name}: {by:?}, {long:.1} mm");
            }
        }
    }
}
