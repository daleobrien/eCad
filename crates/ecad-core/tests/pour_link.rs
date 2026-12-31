//! Connections on a net with a pour: Suggest, the Route buttons and
//! Re-route (all through `plan_connection`) join a pad to the pour by the
//! shortest way (a stub to a via down into it, or a via in the pad) rather
//! than a long track across, leave a connection the pour already makes,
//! and still lay a track between pads that all but touch.

use std::collections::HashMap;

use ecad_core::checks;
use ecad_core::connections::End;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::pour::fill_board;
use ecad_core::suggest::{
    for_issues, plan_connection, reroute, reroute_each, suggest, widen_where_clear, widenings,
    Pours, Request, Reroute,
};
use ecad_core::tuning::Tuning;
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
fn a_short_hop_stays_a_track_only_with_the_pads_almost_touching() {
    // 0.2 mm between them: a second via would be more bother than it's worth.
    let touching = Pt::new(11.7, 20.0);
    let drawing = board(&[(SMD, A), (SMD, touching)], true, Vec::new());
    let laying = plan(&drawing, A, touching);
    assert!(laying.vias.is_empty(), "a track straight over");
    assert!(laying.length() < 2.0);
    // With room between them, each goes to the pour itself.
    let near = Pt::new(13.0, 20.0);
    let drawing = board(&[(SMD, A), (SMD, near)], true, Vec::new());
    assert_eq!(plan(&drawing, A, near).vias.len(), 2);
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
fn a_through_hole_pad_beside_the_pour_reaches_it_on_the_pours_layer() {
    // The pour stops 2 mm short of the first pad. The pad is on the
    // bottom too, so it needs no via, but its stub has to be down there:
    // on the top it would run over the pour and join nothing.
    let (a, b) = (Pt::new(10.0, 20.0), Pt::new(50.0, 20.0));
    let mut drawing = board(&[(THT, a), (THT, b)], true, vec![]);
    board_of(&mut drawing).zones[0].outline = vec![
        Pt::new(12.0, 1.0),
        Pt::new(59.0, 1.0),
        Pt::new(59.0, 39.0),
        Pt::new(12.0, 39.0),
    ];
    let laying = plan(&drawing, a, b);
    assert!(laying.vias.is_empty() && laying.length() < 10.0);
    let (_, joined) = joins(&drawing, &laying, a, b);
    assert!(joined, "the pour joins them");
    assert!(laying.tracks.iter().all(|t| t.layer == CopperLayer::Bottom));
}

/// Pads A and B over the pour, with another net's tracks in a square round
/// A on the top, `r` out from its middle: no stub gets out.
fn boxed(r: f64) -> Drawing {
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
    board(&[(SMD, A), (SMD, B)], true, vec![ring])
}

#[test]
fn a_pad_boxed_in_takes_a_via_in_the_pad() {
    let drawing = boxed(1.6);
    let laying = plan(&drawing, A, B);
    assert!(
        laying.vias.iter().any(|v| v.at.distance(A) < 1e-6),
        "a via in pad A: {:?}",
        laying.vias.iter().map(|v| v.at).collect::<Vec<_>>()
    );
    let (_, joined) = joins(&drawing, &laying, A, B);
    assert!(joined);
    // With vias kept out of pads it goes down beside the pad, in the corner
    // of a box a little larger, where one just fits with its gap.
    let mut barred = boxed(1.8);
    board_of(&mut barred).vias_in_pads = false;
    let laying = plan(&barred, A, B);
    let copper = copper_of(&barred);
    assert!(!laying.vias.is_empty());
    for via in &laying.vias {
        let net = copper.pads[0].net;
        assert!(
            !copper.bars_via(net, via.at, via.diameter / 2.0),
            "{:?}",
            via.at
        );
    }
}

#[test]
fn a_via_with_no_room_for_its_gap_goes_nearer_the_pad_but_never_touches_it() {
    let topo = Tuning::default().topo;
    let mut drawing = boxed(1.7);
    board_of(&mut drawing).vias_in_pads = false;
    let laying = plan(&drawing, A, B);
    let copper = copper_of(&drawing);
    let gap = |v: &Via| {
        let pads = copper.pads.iter();
        let gaps = pads.map(|p| p.distance_to_segment(v.at, v.at) - v.diameter / 2.0);
        gaps.fold(f64::INFINITY, f64::min)
    };
    let least = laying.vias.iter().map(gap).fold(f64::INFINITY, f64::min);
    assert!(least >= topo.pad_gap_least - 1e-6, "{least}");
    assert!(least < topo.pad_gap, "{least}");
    let (after, joined) = joins(&drawing, &laying, A, B);
    assert!(joined);
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
    // The track joins them: with none, the pad is on its own again.
    let bare = Laying {
        tracks: Vec::new(),
        ..laying
    };
    assert!(!joins(&drawing, &bare, A, B).1);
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
        net: None,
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

// Re-route between pads: the old way stays unless the new costs less.

/// Track `id`'s route, from pad to pad, run again on `drawing`.
fn reroute_run(drawing: &Drawing, id: Uuid) -> Board {
    let b = board_of(&mut drawing.clone()).clone();
    let re = Reroute::of(&b, &copper_of(drawing), id).expect("a route to lay again");
    assert!(re.pour.is_none(), "it runs from pad to pad: {re:?}");
    board_of(&mut rerouted(drawing, &re)).clone()
}

#[test]
fn a_run_already_the_cheapest_way_is_kept() {
    let track = Track::new(CopperLayer::Top, 0.25, vec![A, B]);
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![track.clone()]);
    assert_eq!(reroute_run(&drawing, track.id).tracks, vec![track]);
}

#[test]
fn a_run_with_a_needless_detour_is_laid_again_shorter() {
    let track = Track::new(
        CopperLayer::Top,
        0.25,
        vec![A, Pt::new(10.0, 30.0), Pt::new(50.0, 30.0), B],
    );
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![track.clone()]);
    let after = reroute_run(&drawing, track.id);
    let length: f64 = after
        .tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    assert!(length < 41.0, "straight across: {length:.1} mm");
}

#[test]
fn a_run_that_breaks_a_rule_is_laid_again_though_longer() {
    // Straight across, through copper of no net.
    let track = Track::new(CopperLayer::Top, 0.25, vec![A, B]);
    let wall = Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(30.0, 15.0), Pt::new(30.0, 25.0)],
    );
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![track.clone(), wall]);
    let re = Reroute {
        from: A,
        to: B,
        width: 0.25,
        tracks: vec![track.id],
        vias: Vec::new(),
        pour: None,
        route: None,
    };
    let after = rerouted(&drawing, &re);
    let laid = board_of(&mut after.clone()).clone();
    assert!(laid.tracks.iter().all(|t| t.id != track.id), "it stayed");
    assert!(pads_joined(&after, A, B));
    assert!(too_close(&after).is_empty(), "{:?}", too_close(&after));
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

// Route all: tracks Design Check finds fault with, laid again.

#[test]
fn a_faulty_hand_drawn_track_is_laid_again() {
    // Drawn by hand from A to B round the outside of the board.
    let detour = Track::new(
        CopperLayer::Top,
        0.25,
        vec![A, Pt::new(10.0, -5.0), Pt::new(50.0, -5.0), B],
    );
    let id = detour.id;
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![detour]);
    let faulty: Vec<_> = checks::run(&drawing, &footprints(), None)
        .open
        .into_iter()
        .filter(|i| !i.tracks.is_empty())
        .collect();
    assert!(faulty.iter().any(|i| i.tracks == vec![id]), "{faulty:?}");
    let b = board_of(&mut drawing.clone()).clone();
    let list = for_issues(&b, &copper_of(&drawing), &faulty);
    assert_eq!(list.len(), 1, "{list:?}");
    let (after, kept) = reroute_each(&drawing, &footprints(), &list, None, &mut || true).unwrap();
    assert!(kept.is_empty(), "{kept:?}");
    assert!(pads_joined(&after, A, B));
    let left: Vec<String> = checks::run(&after, &footprints(), None)
        .open
        .into_iter()
        .filter(|i| !i.tracks.is_empty())
        .map(|i| i.message)
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_route_that_cant_be_laid_again_keeps_its_copper() {
    let track = Track::new(CopperLayer::Top, 0.25, vec![A, B]);
    let id = track.id;
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![track]);
    // Its far end off the board: there's no way there.
    let re = Reroute {
        from: A,
        to: Pt::new(200.0, 200.0),
        width: 0.25,
        tracks: vec![id],
        vias: Vec::new(),
        pour: None,
        route: None,
    };
    let (mut after, kept) =
        reroute_each(&drawing, &footprints(), &[re], None, &mut || true).unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(board_of(&mut after).tracks.iter().any(|t| t.id == id));
}

#[test]
fn narrow_tracks_not_laid_again_are_widened_once_each() {
    use ecad_core::checks::{Fix, Issue, Place, Rule};
    use ecad_core::Severity;
    let (laid, narrow) = (Uuid::new_v4(), Uuid::new_v4());
    let issue = |track: Uuid, width: f64| Issue {
        severity: Severity::Warning,
        rule: Rule::NarrowForNet,
        message: String::new(),
        place: Place::Board {
            page: 1,
            at: Pt::ORIGIN,
        },
        fix: Some(Fix::WidenTrack { track, width }),
        key: String::new(),
        tracks: vec![track],
    };
    let issues = [issue(laid, 0.5), issue(narrow, 0.4), issue(narrow, 0.5)];
    let relaying = Reroute {
        from: A,
        to: B,
        width: 0.5,
        tracks: vec![laid],
        vias: Vec::new(),
        pour: None,
        route: None,
    };
    let fixes = widenings(&issues, &[relaying]);
    assert!(
        matches!(fixes.as_slice(), [Fix::WidenTrack { track, width }] if *track == narrow && *width == 0.5),
        "{fixes:?}"
    );
}

#[test]
fn a_track_is_widened_only_where_it_stays_clear() {
    use ecad_core::checks::Fix;
    let narrow = Track::new(CopperLayer::Top, 0.25, vec![A, B]);
    let id = narrow.id;
    // Copper of no net running beside it, 0.35 mm away.
    let beside = Track::new(
        CopperLayer::Top,
        0.25,
        vec![Pt::new(20.0, 20.6), Pt::new(40.0, 20.6)],
    );
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![narrow, beside]);
    let width_of = |d: &Drawing| {
        board_of(&mut d.clone())
            .tracks
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .width
    };
    let mut crowded = drawing.clone();
    let wide = Fix::WidenTrack {
        track: id,
        width: 1.0,
    };
    assert_eq!(
        widen_where_clear(&mut crowded, &footprints(), &[wide]),
        (0, 1)
    );
    assert_eq!(width_of(&crowded), 0.25);
    let mut roomy = drawing.clone();
    let little = Fix::WidenTrack {
        track: id,
        width: 0.3,
    };
    assert_eq!(
        widen_where_clear(&mut roomy, &footprints(), &[little]),
        (1, 0)
    );
    assert_eq!(width_of(&roomy), 0.3);
}

// Re-route: runs from a pad into a pour.

/// The board's copper with its pours filled, as the app sees it.
fn filled_copper(drawing: &Drawing) -> BoardCopper {
    let fp = footprints();
    let fills = fill_board(drawing, &fp);
    BoardCopper::with_fills(drawing, &fp, Some(&fills))
}

/// Run track `id`'s route again on `drawing`.
fn reroute_track(drawing: &Drawing, id: Uuid) -> Drawing {
    let b = board_of(&mut drawing.clone()).clone();
    let re = Reroute::of(&b, &filled_copper(drawing), id).expect("a route to lay again");
    assert!(re.pour.is_some(), "it runs into the pour: {re:?}");
    rerouted(drawing, &re)
}

/// The length of track on `drawing`'s board.
fn track_length(drawing: &Drawing) -> f64 {
    board_of(&mut drawing.clone())
        .tracks
        .iter()
        .flat_map(|t| t.points.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum()
}

#[test]
fn a_long_stub_into_the_pour_is_laid_again_short() {
    let stub_end = Pt::new(25.0, 20.0);
    let stub = Track::new(CopperLayer::Top, 0.25, vec![A, stub_end]);
    let id = stub.id;
    let mut drawing = board(&[(SMD, A), (THT, B)], true, vec![stub]);
    board_of(&mut drawing).vias.push(Via {
        id: Uuid::new_v4(),
        at: stub_end,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    });
    assert!(pads_joined(&drawing, A, B));
    let after = reroute_track(&drawing, id);
    let board = board_of(&mut after.clone()).clone();
    assert!(board.tracks.iter().all(|t| t.id != id), "the old stub went");
    assert!(
        track_length(&after) < 4.0,
        "a short stub: {:.1} mm",
        track_length(&after)
    );
    assert!(pads_joined(&after, A, B));
}

#[test]
fn a_stub_that_is_already_the_cheapest_way_is_kept() {
    let mut drawing = board(&[(SMD, A), (THT, B)], true, Vec::new());
    let laying = plan(&drawing, A, B);
    let board = board_of(&mut drawing);
    board.tracks.extend(laying.tracks.iter().cloned());
    board.vias.extend(laying.vias.iter().cloned());
    let ids: Vec<Uuid> = board.tracks.iter().map(|t| t.id).collect();
    let after = reroute_track(&drawing, ids[0]);
    let kept: Vec<Uuid> = board_of(&mut after.clone())
        .tracks
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(kept, ids);
    assert!(pads_joined(&after, A, B));
}

#[test]
fn a_stub_the_pour_makes_needless_is_taken_away() {
    let stub = Track::new(CopperLayer::Bottom, 0.25, vec![A, Pt::new(20.0, 20.0)]);
    let id = stub.id;
    let drawing = board(&[(THT, A), (THT, B)], true, vec![stub]);
    let after = reroute_track(&drawing, id);
    assert!(board_of(&mut after.clone()).tracks.is_empty());
    assert!(pads_joined(&after, A, B));
}

#[test]
fn a_stub_that_joins_nothing_is_not_laid_again() {
    let stub = Track::new(CopperLayer::Top, 0.25, vec![A, Pt::new(25.0, 20.0)]);
    let id = stub.id;
    let drawing = board(&[(SMD, A), (SMD, B)], false, vec![stub]);
    let b = board_of(&mut drawing.clone()).clone();
    assert_eq!(Reroute::of(&b, &filled_copper(&drawing), id), None);
}
