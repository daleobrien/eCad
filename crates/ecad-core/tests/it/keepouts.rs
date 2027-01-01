//! Keep-out areas: Design Check reports what's inside one, the router goes
//! round them, and pours fill round them.

use std::collections::HashMap;

use ecad_core::checks::{self, Rule};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::geometry::Geometry;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::suggest::{plan_route, put, Request};
use ecad_core::{Board, BoardPlacement, CopperLayer, Keepout, Netlist, Pt, Track, Via, Zone};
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
fn board(keepout: Keepout) -> (Drawing, HashMap<String, Footprint>) {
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
            keepouts: vec![keepout],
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

fn board_of(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// Design Check's keep-out errors.
fn in_keepout(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    checks::run(drawing, footprints, None)
        .open
        .into_iter()
        .filter(|i| i.rule == Rule::InKeepout)
        .inspect(|i| assert!(i.is_error()))
        .map(|i| i.message)
        .collect()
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

#[test]
fn design_check_finds_tracks_vias_and_parts_inside() {
    let mut antenna = square();
    antenna.name = "Antenna".into();
    let (mut drawing, footprints) = board(antenna);
    let board = board_of(&mut drawing);
    board
        .tracks
        .push(Track::new(CopperLayer::Top, WIDTH, vec![PAD_A, PAD_B]));
    board.vias.push(Via {
        id: Uuid::new_v4(),
        at: Pt::new(20.0, 27.0),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    });
    board.placements[1].offset = Pt::new(22.0, 25.0);
    let mut found = in_keepout(&drawing, &footprints);
    found.sort();
    assert_eq!(
        found,
        [
            "A top track runs into the keep-out “Antenna”",
            "A via is inside the keep-out “Antenna”",
            "R2 is inside the keep-out “Antenna”",
        ]
    );
}

#[test]
fn what_it_keeps_out_and_where_counts() {
    // Only the bottom layer, keeping vias and parts out: a top track and
    // a top part are fine there, a through via is not.
    let mut k = square();
    k.layer = Some(CopperLayer::Bottom);
    k.tracks = false;
    k.pours = false;
    let (mut drawing, footprints) = board(k);
    let board = board_of(&mut drawing);
    board
        .tracks
        .push(Track::new(CopperLayer::Top, WIDTH, vec![PAD_A, PAD_B]));
    board.placements[1].offset = Pt::new(22.0, 25.0);
    board.vias.push(Via {
        id: Uuid::new_v4(),
        at: Pt::new(20.0, 27.0),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    });
    assert_eq!(
        in_keepout(&drawing, &footprints),
        ["A via is inside a keep-out"]
    );
    assert_eq!(
        board_of(&mut drawing).keepouts[0].keeps_out(),
        "vias and parts"
    );
}

#[test]
fn routing_goes_round_a_keep_out() {
    let (drawing, footprints) = board(square());
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request()).unwrap();
    let k = square();
    for track in &laying.tracks {
        for w in track.points.windows(2) {
            let d = k.distance_to_segment(w[0], w[1]);
            assert!(
                d >= track.width / 2.0 - 1e-3,
                "a track {d:.2} mm from the keep-out: {:?}",
                track.points
            );
        }
    }
    for via in &laying.vias {
        assert!(!k.contains(via.at), "a via inside at {:?}", via.at);
    }
    let mut after = drawing.clone();
    put(&mut after, &laying);
    assert!(in_keepout(&after, &footprints).is_empty());
}

#[test]
fn a_keep_out_for_vias_alone_lets_tracks_through() {
    let mut k = square();
    k.tracks = false;
    let (drawing, footprints) = board(k);
    let netlist = Netlist::new(&drawing);
    let laying = plan_route(&drawing, &footprints, &netlist, request()).unwrap();
    // Straight across, on one layer.
    assert!(laying.vias.is_empty());
    let mid = Pt::new(20.0, 25.0);
    assert!(laying.tracks.iter().any(|t| t
        .points
        .windows(2)
        .any(|w| Geometry::distance_to_segment(mid, w[0], w[1]) < 0.5)));
}

#[test]
fn pours_fill_round_a_keep_out_that_keeps_them_out() {
    let centre = Pt::new(20.0, 25.0);
    let fill_at_centre = |k: Keepout| {
        let (mut drawing, footprints) = board(k);
        board_of(&mut drawing)
            .zones
            .push(Zone::new("GND", CopperLayer::Top));
        let fills = ecad_core::pour::fill_board(&drawing, &footprints);
        assert!(!fills.is_empty());
        fills.iter().any(|f| f.contains(centre))
    };
    assert!(!fill_at_centre(square()));
    let mut lets_pours_in = square();
    lets_pours_in.pours = false;
    assert!(fill_at_centre(lets_pours_in));
    let mut other_layer = square();
    other_layer.layer = Some(CopperLayer::Bottom);
    assert!(fill_at_centre(other_layer));
}
