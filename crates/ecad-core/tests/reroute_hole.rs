//! A track run straight between two pads through a bare hole between them
//! (a key switch's locating hole, say), laid again the ways the app does:
//! **Re-route** (`plan_route` between the track's pads, its old copper
//! taken away) and **Suggest** with the track selected (the connection
//! left once its copper is taken away, through `suggest`). Either way the
//! new route must still join the pads and go round the hole.

use std::collections::HashMap;

use ecad_core::checks;
use ecad_core::connections::{Connections, End};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::geometry::Geometry;
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::suggest::{plan_route, put, suggest, Request};
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track};
use uuid::Uuid;

/// The track's width.
const WIDTH: f64 = 0.25;
/// The hole's diameter.
const DRILL: f64 = 3.0;
/// Where the two pads and the hole between them are, board millimetres.
const PAD_A: Pt = Pt { x: 10.0, y: 25.0 };
const PAD_B: Pt = Pt { x: 30.0, y: 25.0 };
const HOLE: Pt = Pt { x: 20.0, y: 25.0 };

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(prefix: &str, footprint: &str, pins: Vec<Primitive>) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

fn placement(part: &Part, footprint: &str, at: Pt) -> BoardPlacement {
    BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: footprint.into(),
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    }
}

/// R1 pin 1 wired to R2 pin 1, a mounting hole H1 between their pads on
/// the board, and a top track straight from pad to pad through the hole.
/// Also the track's id.
fn board() -> (Drawing, HashMap<String, Footprint>, Uuid) {
    let r1 = part("R", "PAD", vec![pin(1, Pt::new(0.0, 0.0))]);
    let r2 = part("R", "PAD", vec![pin(1, Pt::new(50.0, 0.0))]);
    let mut r2 = r2;
    if let Some(info) = r2.info.as_mut() {
        info.index = Some(2);
    }
    let h1 = part("H", "HOLE", Vec::new());
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        )],
        None,
    );
    let placements = vec![
        placement(&r1, "PAD", PAD_A),
        placement(&r2, "PAD", PAD_B),
        placement(&h1, "HOLE", HOLE),
    ];
    let track = Track::new(CopperLayer::Top, WIDTH, vec![PAD_A, PAD_B]);
    let track_id = track.id;
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, h1, wire];
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            tracks: vec![track],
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
    let hole = Footprint {
        name: "HOLE".into(),
        pads: vec![Pad {
            number: 0,
            center: Pt::ORIGIN,
            size: Size::new(DRILL, DRILL),
            drill: Some(DRILL),
            unplated: true,
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    let footprints = HashMap::from([("PAD".to_string(), pad), ("HOLE".to_string(), hole)]);
    (drawing, footprints, track_id)
}

fn board_of(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// `drawing` with track `id` taken away, as Re-route and Suggest do first.
fn without(drawing: &Drawing, id: Uuid) -> Drawing {
    let mut out = drawing.clone();
    board_of(&mut out).tracks.retain(|t| t.id != id);
    out
}

/// The "Too close" problems Design Check finds.
fn too_close(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    checks::run(drawing, footprints, None)
        .open
        .into_iter()
        .map(|i| i.message)
        .filter(|m| m.contains("Too close"))
        .collect()
}

/// That `laying`, put on `drawing`, joins the pads and keeps clear of the
/// hole on every layer.
fn assert_round_the_hole(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    laying: &Laying,
) {
    let mut after = drawing.clone();
    put(&mut after, laying);
    // The pads are joined: nothing left to route.
    let left = Connections::new(&BoardCopper::new(&after, footprints)).list;
    assert!(left.is_empty(), "still to route: {left:?}");
    // It doesn't run straight through.
    assert!(
        laying.tracks.iter().any(|t| t.points.len() > 2) || laying.tracks.len() > 1,
        "{:?}",
        laying.tracks
    );
    // Clear of the hole's edge, on every layer (it's drilled through).
    for track in &laying.tracks {
        for w in track.points.windows(2) {
            let edge = Geometry::distance_to_segment(HOLE, w[0], w[1]) - track.width / 2.0;
            assert!(
                edge > DRILL / 2.0,
                "a track {edge:.2} mm from the hole's centre: {:?}",
                track.points
            );
        }
    }
    for via in &laying.vias {
        assert!(via.at.distance(HOLE) - via.diameter / 2.0 > DRILL / 2.0);
    }
    // And Design Check agrees.
    assert_eq!(too_close(&after, footprints), Vec::<String>::new());
}

#[test]
fn the_straight_track_runs_through_the_hole() {
    let (drawing, footprints, _) = board();
    let copper = BoardCopper::new(&drawing, &footprints);
    assert!(Connections::new(&copper).list.is_empty());
    let clashes = too_close(&drawing, &footprints);
    assert!(
        clashes
            .iter()
            .any(|m| m.contains("a top track and a hole in")),
        "{clashes:?}"
    );
}

#[test]
fn rerouting_the_track_goes_round_the_hole() {
    let (drawing, footprints, track) = board();
    let without = without(&drawing, track);
    let netlist = Netlist::new(&without);
    let request = Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    };
    let laying = plan_route(&without, &footprints, &netlist, request).unwrap();
    assert!(laying.route.from_pad.is_some() && laying.route.to_pad.is_some());
    assert_round_the_hole(&without, &footprints, &laying);
}

#[test]
fn suggesting_with_the_track_selected_goes_round_the_hole() {
    let (drawing, footprints, track) = board();
    let without = without(&drawing, track);
    // Taken away, its connection is the one to route.
    let wanted: Vec<(End, End)> = Connections::new(&BoardCopper::new(&without, &footprints))
        .list
        .into_iter()
        .map(|c| (c.from, c.to))
        .collect();
    assert_eq!(wanted.len(), 1);
    let ends = [wanted[0].0.at, wanted[0].1.at];
    assert!(ends.contains(&PAD_A) && ends.contains(&PAD_B), "{ends:?}");
    let got = suggest(&without, &footprints, &wanted);
    assert_eq!(got.len(), 1);
    let laying = got[0].result.as_ref().unwrap();
    assert_round_the_hole(&without, &footprints, laying);
}

#[test]
fn a_hole_with_a_pad_tight_either_side_is_still_gone_round() {
    // The pads just clear of the hole's edge, as on a key switch socket.
    let (mut drawing, footprints, track) = board();
    let board = board_of(&mut drawing);
    board.placements[0].offset = Pt::new(HOLE.x - 3.0, HOLE.y);
    board.placements[1].offset = Pt::new(HOLE.x + 3.0, HOLE.y);
    let (a, b) = (board.placements[0].offset, board.placements[1].offset);
    board.tracks[0].points = vec![a, b];
    let without = without(&drawing, track);
    let netlist = Netlist::new(&without);
    let request = Request {
        from: a,
        from_layers: None,
        to: b,
        to_layers: None,
        width: Some(WIDTH),
    };
    let laying = plan_route(&without, &footprints, &netlist, request).unwrap();
    assert_round_the_hole(&without, &footprints, &laying);
}

/// Where the pad on another net sits: between the two, where the hole was.
const MIDDLE: Pt = HOLE;
/// Where the pad it's wired to sits, off to the side.
const OTHER: Pt = Pt { x: 20.0, y: 40.0 };

/// [`board`] with, in place of the hole, R3's pad (2.5 mm square) on
/// another net, wired to R4's pad off to the side; the track runs straight
/// over R3's pad.
fn board_with_a_pad_between() -> (Drawing, HashMap<String, Footprint>, Uuid) {
    let (mut drawing, mut footprints, track) = board();
    // Out with the hole.
    let page = drawing.board_page_index().unwrap();
    let hole_part = drawing.pages[page].board.as_ref().unwrap().placements[2].part;
    drawing.pages[0].parts.retain(|p| p.id != hole_part);
    board_of(&mut drawing).placements.truncate(2);
    // R3 and R4 on a net of their own.
    let mut r3 = part("R", "BIG", vec![pin(1, Pt::new(0.0, 100.0))]);
    let mut r4 = part("R", "PAD", vec![pin(1, Pt::new(50.0, 100.0))]);
    r3.info.as_mut().unwrap().index = Some(3);
    r4.info.as_mut().unwrap().index = Some(4);
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 100.0), Pt::new(50.0, 100.0)],
        )],
        None,
    );
    let placed = [placement(&r3, "BIG", MIDDLE), placement(&r4, "PAD", OTHER)];
    drawing.pages[0].parts.extend([r3, r4, wire]);
    board_of(&mut drawing).placements.extend(placed);
    footprints.insert(
        "BIG".into(),
        Footprint {
            name: "BIG".into(),
            pads: vec![Pad {
                number: 1,
                center: Pt::ORIGIN,
                size: Size::new(2.5, 2.5),
                ..Pad::default()
            }],
            ..Footprint::default()
        },
    );
    (drawing, footprints, track)
}

/// The problems Design Check finds with copper: too close, or shorted.
fn copper_problems(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<String> {
    checks::run(drawing, footprints, None)
        .open
        .into_iter()
        .map(|i| i.message)
        .filter(|m| m.contains("Too close") || m.to_lowercase().contains("short"))
        .collect()
}

/// That `laying`, put on `drawing`, joins R1's and R2's pads, keeps clear
/// of R3's pad on the other net, and leaves R3–R4 still to route.
fn assert_round_the_pad(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    laying: &Laying,
) {
    let mut after = drawing.clone();
    put(&mut after, laying);
    // R1–R2 joined; only the other net's connection left, untouched.
    let left = Connections::new(&BoardCopper::new(&after, footprints)).list;
    assert_eq!(left.len(), 1, "{left:?}");
    let ends = [left[0].from.at, left[0].to.at];
    assert!(ends.contains(&MIDDLE) && ends.contains(&OTHER), "{ends:?}");
    // Nowhere over R3's pad: on its layer, every track stays off its square.
    for track in laying.tracks.iter().filter(|t| t.layer == CopperLayer::Top) {
        for w in track.points.windows(2) {
            let d = Geometry::distance_to_segment(MIDDLE, w[0], w[1]) - track.width / 2.0;
            assert!(
                d > 1.25,
                "a track {d:.2} mm from R3's centre: {:?}",
                track.points
            );
        }
    }
    // No short, nothing too close.
    assert_eq!(copper_problems(&after, footprints), Vec::<String>::new());
}

#[test]
fn the_straight_track_runs_over_the_other_nets_pad() {
    let (drawing, footprints, _) = board_with_a_pad_between();
    let problems = copper_problems(&drawing, &footprints);
    assert!(!problems.is_empty(), "the track should short R3's net");
}

#[test]
fn rerouting_the_track_goes_round_the_other_nets_pad() {
    let (drawing, footprints, track) = board_with_a_pad_between();
    let without = without(&drawing, track);
    let netlist = Netlist::new(&without);
    let request = Request {
        from: PAD_A,
        from_layers: None,
        to: PAD_B,
        to_layers: None,
        width: Some(WIDTH),
    };
    let laying = plan_route(&without, &footprints, &netlist, request).unwrap();
    assert_round_the_pad(&without, &footprints, &laying);
}

#[test]
fn suggesting_with_the_track_selected_goes_round_the_other_nets_pad() {
    let (drawing, footprints, track) = board_with_a_pad_between();
    let without = without(&drawing, track);
    // Its net's connection, as Suggest picks with the track selected.
    let wanted: Vec<(End, End)> = Connections::new(&BoardCopper::new(&without, &footprints))
        .list
        .into_iter()
        .filter(|c| [c.from.at, c.to.at].contains(&PAD_A))
        .map(|c| (c.from, c.to))
        .collect();
    assert_eq!(wanted.len(), 1);
    let got = suggest(&without, &footprints, &wanted);
    let laying = got[0].result.as_ref().unwrap();
    assert_round_the_pad(&without, &footprints, laying);
}

#[test]
fn suggesting_hands_each_over_as_it_goes_and_stops_when_told() {
    use ecad_core::suggest::suggest_each;
    let (drawing, footprints, track) = board_with_a_pad_between();
    let without = without(&drawing, track);
    let wanted: Vec<(End, End)> = Connections::new(&BoardCopper::new(&without, &footprints))
        .list
        .into_iter()
        .map(|c| (c.from, c.to))
        .collect();
    assert_eq!(wanted.len(), 2);
    // Told to stop after the first: only it is worked out.
    let mut seen = Vec::new();
    suggest_each(&without, &footprints, &wanted, &mut |s| {
        seen.push(s);
        false
    });
    assert_eq!(seen.len(), 1);
    // Going on: one each, the same as suggest gives.
    let mut all = Vec::new();
    suggest_each(&without, &footprints, &wanted, &mut |s| {
        all.push(s);
        true
    });
    // The same ways as suggest finds (the new copper's ids aside).
    let shape = |list: &[ecad_core::suggest::Suggestion]| -> Vec<Vec<Vec<Pt>>> {
        list.iter()
            .map(|s| {
                let laying = s.result.as_ref().unwrap();
                laying.tracks.iter().map(|t| t.points.clone()).collect()
            })
            .collect()
    };
    assert_eq!(shape(&all), shape(&suggest(&without, &footprints, &wanted)));
}
