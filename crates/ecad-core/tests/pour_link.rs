//! Connections on a net with a pour: Suggest, the Route buttons and
//! Re-route (all through `plan_connection`) join a pad to the pour by the
//! shortest way (a stub to a via down into it, or a via in the pad) rather
//! than a long track across, leave a connection the pour already makes,
//! and still lay a short hop as a track.

use std::collections::HashMap;

use ecad_core::checks;
use ecad_core::connections::End;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::pour::fill_board;
use ecad_core::suggest::{plan_connection, reroute, suggest, Pours, Request, Reroute};
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track, Via, Zone};
use uuid::Uuid;

/// An SMD pad's footprint, on the top.
const SMD: &str = "SMD";
/// A through-hole pad's footprint.
const THT: &str = "THT";

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(index: i32, footprint: &str, at: Pt) -> Part {
    let info = PartInfo {
        prefix: "R".into(),
        index: Some(index),
        footprint: footprint.into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin(1, at)], Some(info))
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
    let tht = Footprint {
        name: THT.into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.7, 1.7),
            drill: Some(1.0),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    HashMap::from([(SMD.to_string(), smd), (THT.to_string(), tht)])
}

/// A 60 × 40 mm two-layer board with one pad of each footprint given at
/// each point, all wired to one net, and a pour of that net on the
/// bottom (when `pour`). Also the tracks given, on the top, of no net.
fn board(pads: &[(&str, Pt)], pour: bool, tracks: Vec<Track>) -> Drawing {
    let parts: Vec<Part> = pads
        .iter()
        .enumerate()
        .map(|(i, (footprint, _))| part(i as i32 + 1, footprint, Pt::new(i as f64 * 50.0, 0.0)))
        .collect();
    let placements = parts
        .iter()
        .zip(pads)
        .map(|(part, (footprint, at))| placement(part, footprint, *at))
        .collect();
    let wire = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::ORIGIN, Pt::new((pads.len() - 1) as f64 * 50.0, 0.0)],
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
    if pour {
        let net = Netlist::new(&drawing).nets[0].name.clone();
        board_of(&mut drawing)
            .zones
            .push(Zone::new(&net, CopperLayer::Bottom));
    }
    drawing
}

fn board_of(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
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

/// The way `plan_connection` joins `from` and `to`.
fn plan(drawing: &Drawing, from: Pt, to: Pt) -> Laying {
    let netlist = Netlist::new(drawing);
    let mut pours = Pours::default();
    plan_connection(
        drawing,
        &footprints(),
        &netlist,
        &mut pours,
        request(from, to),
    )
    .unwrap()
}

/// `drawing` with `laying` put on it, and whether its pads at `a` and `b`
/// are then joined, the pour filled again.
fn joins(drawing: &Drawing, laying: &Laying, a: Pt, b: Pt) -> (Drawing, bool) {
    let mut out = drawing.clone();
    let mut pours = Pours::default();
    pours.put(&mut out, laying);
    let fp = footprints();
    let fills = fill_board(&out, &fp);
    let copper = BoardCopper::with_fills(&out, &fp, Some(&fills));
    let group = |at: Pt| {
        let i = copper
            .pads
            .iter()
            .position(|p| p.center.distance(at) < 1e-6)
            .unwrap();
        copper.group[i]
    };
    let joined = group(a) == group(b);
    (out, joined)
}

/// The "Too close" problems Design Check finds.
fn too_close(drawing: &Drawing) -> Vec<String> {
    checks::run(drawing, &footprints(), None)
        .open
        .into_iter()
        .map(|i| i.message)
        .filter(|m| m.contains("Too close"))
        .collect()
}

const A: Pt = Pt { x: 10.0, y: 20.0 };
const B: Pt = Pt { x: 50.0, y: 20.0 };

#[test]
fn two_far_pads_go_down_to_the_pour_by_short_stubs() {
    let drawing = board(&[(SMD, A), (SMD, B)], true, Vec::new());
    let laying = plan(&drawing, A, B);
    assert_eq!(laying.vias.len(), 2, "a via beside each pad");
    assert!(
        laying.length() < 4.0,
        "short stubs, not a track across: {:.1} mm",
        laying.length()
    );
    assert_eq!(laying.records().count(), 2, "a route record for each stub");
    let (after, joined) = joins(&drawing, &laying, A, B);
    assert!(joined, "the pour joins the pads");
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
}

#[test]
fn without_a_pour_it_is_a_track_across() {
    let drawing = board(&[(SMD, A), (SMD, B)], false, Vec::new());
    let laying = plan(&drawing, A, B);
    assert!(laying.vias.is_empty());
    assert!(laying.length() > 39.0);
}

#[test]
fn a_short_hop_stays_a_track() {
    let near = Pt::new(13.0, 20.0);
    let drawing = board(&[(SMD, A), (SMD, near)], true, Vec::new());
    let laying = plan(&drawing, A, near);
    assert!(laying.vias.is_empty(), "two vias cost more than 3 mm");
    assert!(laying.length() < 3.5);
}

#[test]
fn a_pad_already_on_the_pour_needs_nothing() {
    // The through-hole pad reaches the bottom pour itself.
    let drawing = board(&[(THT, A), (SMD, B)], true, Vec::new());
    let laying = plan(&drawing, A, B);
    assert_eq!(laying.vias.len(), 1, "a via by the SMD pad only");
    assert!(laying.length() < 2.0, "{:.1} mm", laying.length());
    let (after, joined) = joins(&drawing, &laying, A, B);
    assert!(joined);
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
}

#[test]
fn a_pad_boxed_in_takes_a_via_in_the_pad() {
    // Another net's tracks round pad A on the top, too close for a stub
    // to get out, with a gap the tracks don't reach for room at the pad.
    let r = 1.6;
    let corners = [
        Pt::new(A.x - r, A.y - r),
        Pt::new(A.x + r, A.y - r),
        Pt::new(A.x + r, A.y + r),
        Pt::new(A.x - r, A.y + r),
    ];
    let ring = Track::new(
        CopperLayer::Top,
        0.25,
        vec![corners[0], corners[1], corners[2], corners[3], corners[0]],
    );
    let drawing = board(&[(SMD, A), (SMD, B)], true, vec![ring]);
    let laying = plan(&drawing, A, B);
    assert!(
        laying.vias.iter().any(|v| v.at.distance(A) < 1e-6),
        "a via in pad A: {:?}",
        laying.vias.iter().map(|v| v.at).collect::<Vec<_>>()
    );
    let (_, joined) = joins(&drawing, &laying, A, B);
    assert!(joined);
}

#[test]
fn suggest_leaves_out_what_the_pour_already_joins() {
    let drawing = board(&[(THT, A), (THT, B)], true, Vec::new());
    let fp = footprints();
    let copper = BoardCopper::new(&drawing, &fp);
    let end = |at: Pt| {
        let pad = copper
            .pads
            .iter()
            .find(|p| p.center.distance(at) < 1e-6)
            .unwrap();
        End {
            placement: pad.placement,
            pad: pad.index,
            at,
            reference: pad.reference.clone(),
            number: pad.number,
        }
    };
    let found = suggest(&drawing, &fp, &[(end(A), end(B))]);
    assert!(found.is_empty(), "{found:?}");
}

// Re-route.

/// The board's copper, for picking routes out of it.
fn copper_of(drawing: &Drawing) -> BoardCopper {
    BoardCopper::new(drawing, &footprints())
}

/// Turn the `n`th placement over, onto the bottom.
fn flip(drawing: &mut Drawing, n: usize) {
    board_of(drawing).placements[n].side = Some(CopperLayer::Bottom);
}

/// Pad A on the top, pad B on the bottom, joined by hand: a top track
/// from A to a via half way, and a bottom track on from it to B. A pour
/// on `pour` covers the whole board. Also the tracks' and via's ids.
fn through_a_via(pour: CopperLayer) -> (Drawing, [Uuid; 3]) {
    let middle = Pt::new(30.0, 20.0);
    let top = Track::new(CopperLayer::Top, 0.25, vec![A, middle]);
    let bottom = Track::new(CopperLayer::Bottom, 0.25, vec![middle, B]);
    let ids = [top.id, bottom.id, Uuid::new_v4()];
    let mut drawing = board(&[(SMD, A), (SMD, B)], false, vec![top, bottom]);
    flip(&mut drawing, 1);
    let net = Netlist::new(&drawing).nets[0].name.clone();
    let board = board_of(&mut drawing);
    board.vias.push(Via {
        id: ids[2],
        at: middle,
        diameter: 0.6,
        drill: 0.3,
        span: None,
    });
    board.zones.push(Zone::new(&net, pour));
    (drawing, ids)
}

fn rerouted(drawing: &Drawing, re: &Reroute) -> Drawing {
    reroute(
        drawing,
        &footprints(),
        std::slice::from_ref(re),
        &mut || true,
    )
    .unwrap()
}

/// Whether the pads at `a` and `b` are joined on `drawing`, its pours
/// filled.
fn pads_joined(drawing: &Drawing, a: Pt, b: Pt) -> bool {
    let fp = footprints();
    let fills = fill_board(drawing, &fp);
    let copper = BoardCopper::with_fills(drawing, &fp, Some(&fills));
    let group = |at: Pt| {
        let i = copper
            .pads
            .iter()
            .position(|p| p.center.distance(at) < 1e-6)
            .unwrap();
        copper.group[i]
    };
    group(a) == group(b)
}

#[test]
fn a_hand_drawn_run_through_a_via_is_re_routable_from_either_track() {
    let (drawing, [top, bottom, via]) = through_a_via(CopperLayer::Bottom);
    let b = board_of(&mut drawing.clone()).clone();
    for id in [top, bottom] {
        let re = Reroute::of(&b, &copper_of(&drawing), id).expect("re-routable");
        assert!(re.joins(A, B));
        assert_eq!(re.tracks.len(), 2);
        assert_eq!(re.vias, vec![via]);
    }
}

#[test]
fn re_routing_a_run_through_a_via_moves_the_via_to_the_pad_off_the_pour() {
    // B is on the bottom, in the pour; A is on the top. Joining A to the
    // pour by a via beside it is far shorter than the tracks across.
    let (drawing, [top, bottom, via]) = through_a_via(CopperLayer::Bottom);
    let b = board_of(&mut drawing.clone()).clone();
    let re = Reroute::of(&b, &copper_of(&drawing), top).unwrap();
    let mut after = rerouted(&drawing, &re);
    assert!(pads_joined(&after, A, B), "still joined, by the pour");
    let board = board_of(&mut after).clone();
    assert!(!board.tracks.iter().any(|t| t.id == top || t.id == bottom));
    assert!(!board.vias.iter().any(|v| v.id == via));
    assert_eq!(board.vias.len(), 1, "one via, by pad A");
    assert!(
        board.vias[0].at.distance(A) < 2.5,
        "the via is by A: {:?}",
        board.vias[0].at
    );
    let length: f64 = board
        .tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    assert!(length < 2.0, "a short stub only: {length:.1} mm");
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
}

#[test]
fn re_routing_what_the_pour_joins_anyway_just_takes_it_away() {
    // Both pads on the top, in a top pour, joined by a track as well.
    let track = Track::new(CopperLayer::Top, 0.25, vec![A, B]);
    let id = track.id;
    let mut drawing = board(&[(SMD, A), (SMD, B)], false, vec![track]);
    let net = Netlist::new(&drawing).nets[0].name.clone();
    board_of(&mut drawing)
        .zones
        .push(Zone::new(&net, CopperLayer::Top));
    let b = board_of(&mut drawing.clone()).clone();
    let re = Reroute::of(&b, &copper_of(&drawing), id).unwrap();
    let mut after = rerouted(&drawing, &re);
    let board = board_of(&mut after).clone();
    assert!(board.tracks.is_empty(), "{:?}", board.tracks);
    assert!(board.vias.is_empty());
    assert!(pads_joined(&after, A, B));
}

#[test]
fn without_a_pour_a_run_through_a_via_is_laid_again_across() {
    let (mut drawing, [top, ..]) = through_a_via(CopperLayer::Bottom);
    board_of(&mut drawing).zones.clear();
    let b = board_of(&mut drawing.clone()).clone();
    let re = Reroute::of(&b, &copper_of(&drawing), top).unwrap();
    let after = rerouted(&drawing, &re);
    assert!(pads_joined(&after, A, B));
}

// Vias on pads.

#[test]
fn a_via_the_router_puts_on_a_pad_goes_in_its_middle_with_no_track_to_it() {
    // Pad A boxed in on the top, no pour: the way out is a via down from
    // the pad. It goes in the pad's middle, with no stub on the top.
    let r = 1.6;
    let corners = [
        Pt::new(A.x - r, A.y - r),
        Pt::new(A.x + r, A.y - r),
        Pt::new(A.x + r, A.y + r),
        Pt::new(A.x - r, A.y + r),
    ];
    let ring = Track::new(
        CopperLayer::Top,
        0.25,
        vec![corners[0], corners[1], corners[2], corners[3], corners[0]],
    );
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![ring]);
    let laying = plan(&drawing, A, B);
    let on_a: Vec<Pt> = laying
        .vias
        .iter()
        .map(|v| v.at)
        .filter(|at| at.distance(A) < 1.5)
        .collect();
    assert_eq!(on_a, vec![A], "one via, in pad A's middle");
    let stub = laying
        .tracks
        .iter()
        .any(|t| t.layer == CopperLayer::Top && t.points.iter().any(|p| p.distance(A) < 1.0));
    assert!(!stub, "no top track to it: {:?}", laying.tracks);
    let (after, joined) = joins(&drawing, &laying, A, B);
    assert!(joined);
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
}
