//! Pads on a net with a pour each go straight to it rather than share a via
//! and a track (`suggest::sharing`, `tuning.cost.shared_pour`): on any poured
//! net, but for a capacitor and its pin off the grounds, and a chip's pins and
//! the pad under it. Counted on a board,
//! routed that way, and put right by Improve.

use std::collections::HashMap;

use ecad_core::connections::Connections;
use ecad_core::engine::engines;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::laid::Laying;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::pour::fill_board;
use ecad_core::suggest::{
    improve, lay, plan_connection, reroute, sharing, suggest, Improve, Pours, Request, Reroute, Why,
};
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Track, Via, Zone};
use uuid::Uuid;

const A: Pt = Pt { x: 10.0, y: 10.0 };
const B: Pt = Pt { x: 13.0, y: 10.0 };

fn footprints() -> HashMap<String, Footprint> {
    let smd = Footprint {
        name: "SMD".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.0, 1.0),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    HashMap::from([("SMD".to_string(), smd)])
}

/// Pads at `A` and `B`, of parts with these prefixes, on one net called
/// `net`, on the top of a 30 × 20 mm board; with `pour`, that net poured on
/// the bottom.
fn board(prefixes: [&str; 2], net: &str, pour: bool) -> Drawing {
    let part = |i: usize| {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(i as f64 * 50.0, 0.0)]);
        pin.number = 1;
        pin.radius = 10.0;
        let info = PartInfo {
            prefix: prefixes[i].into(),
            index: Some(i as i32 + 1),
            footprint: "SMD".into(),
            ..PartInfo::default()
        };
        Part::new(vec![pin], Some(info))
    };
    let parts = [part(0), part(1)];
    let place = |part: &Part, at| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "SMD".into(),
        offset: at,
        ..BoardPlacement::default()
    };
    let placements = vec![place(&parts[0], A), place(&parts[1], B)];
    let wire = Primitive::new(PrimitiveKind::Wire, vec![Pt::ORIGIN, Pt::new(50.0, 0.0)]);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
    label.text = net.into();
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts.into_iter().collect();
    for item in [wire, label] {
        drawing.pages[0].parts.push(Part::new(vec![item], None));
    }
    assert_eq!(Netlist::new(&drawing).nets[0].name, net);
    let zones = if pour {
        vec![Zone::new(net, CopperLayer::Bottom)]
    } else {
        Vec::new()
    };
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(30.0, 0.0),
                Pt::new(30.0, 20.0),
                Pt::new(0.0, 20.0),
            ],
            placements,
            zones,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    drawing
}

fn board_of(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

fn via(at: Pt) -> Via {
    Via {
        id: Uuid::new_v4(),
        at,
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    }
}

fn track(points: Vec<Pt>) -> Track {
    Track::new(CopperLayer::Top, 0.25, points)
}

/// The pads sharing on `drawing`'s board, and the connections open.
fn shared(drawing: &Drawing) -> (usize, usize) {
    let footprints = footprints();
    let fills = fill_board(drawing, &footprints);
    let copper = BoardCopper::with_fills(drawing, &footprints, Some(&fills));
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_ref().unwrap();
    let found = sharing(drawing, &Netlist::new(drawing), board, &copper, &fills);
    assert_eq!(found.pads == 0, found.copper.is_empty());
    (found.pads, copper.unrouted().len())
}

/// `drawing` with a via by the first pad, and a track from it to the second.
fn sharing_a_via(mut drawing: Drawing) -> Drawing {
    let at = Pt::new(8.8, 10.0);
    let board = board_of(&mut drawing);
    board.tracks = vec![track(vec![A, at]), track(vec![A, B])];
    board.vias = vec![via(at)];
    drawing
}

fn plan(drawing: &Drawing) -> Laying {
    plan_to(drawing, B).unwrap()
}

fn plan_to(drawing: &Drawing, to: Pt) -> Result<Laying, Why> {
    let ask = Request {
        from: A,
        from_layers: None,
        to,
        to_layers: None,
        width: None,
    };
    let netlist = Netlist::new(drawing);
    let mut pours = Pours::default();
    plan_connection(drawing, &footprints(), &netlist, &mut pours, ask)
}

#[test]
fn a_via_and_a_track_between_two_pads_is_one_sharing() {
    let drawing = sharing_a_via(board(["U", "R"], "GND", true));
    assert_eq!(shared(&drawing), (1, 0));
}

#[test]
fn a_track_to_the_others_via_shares_it_too() {
    let mut drawing = board(["U", "R"], "GND", true);
    let middle = Pt::new(11.5, 10.0);
    let on = board_of(&mut drawing);
    on.tracks = vec![track(vec![A, middle]), track(vec![B, middle])];
    on.vias = vec![via(middle)];
    assert_eq!(shared(&drawing), (1, 0));
}

#[test]
fn a_via_each_shares_nothing_even_with_a_track_between() {
    let mut drawing = board(["U", "R"], "GND", true);
    let (a, b) = (Pt::new(8.8, 10.0), Pt::new(14.2, 10.0));
    let on = board_of(&mut drawing);
    on.tracks = vec![track(vec![A, a]), track(vec![B, b])];
    on.vias = vec![via(a), via(b)];
    assert_eq!(shared(&drawing), (0, 0));
    board_of(&mut drawing).tracks.push(track(vec![A, B]));
    assert_eq!(shared(&drawing), (0, 0));
}

#[test]
fn two_vias_in_one_pad_are_one_way_in() {
    let mut drawing = board(["U", "R"], "GND", true);
    let on = board_of(&mut drawing);
    on.tracks = vec![track(vec![A, B])];
    on.vias = vec![via(Pt::new(9.9, 9.8)), via(Pt::new(9.9, 10.4))];
    assert_eq!(shared(&drawing), (1, 0));
}

#[test]
fn a_capacitor_may_share_with_its_pin_but_not_on_a_ground() {
    let on = |parts, net| shared(&sharing_a_via(board(parts, net, true))).0;
    assert_eq!(on(["U", "C"], "VCC"), 0);
    assert_eq!(on(["U", "C"], "GND"), 1);
    assert_eq!(on(["U", "R"], "VCC"), 1);
    assert_eq!(on(["C", "C"], "VCC"), 1);
}

#[test]
fn with_no_pour_over_the_pads_nothing_is_shared() {
    let mut drawing = board(["U", "R"], "GND", false);
    board_of(&mut drawing).tracks = vec![track(vec![A, B])];
    assert_eq!(shared(&drawing), (0, 0));
    let mut zone = Zone::new("GND", CopperLayer::Bottom);
    zone.outline = vec![
        Pt::new(20.0, 1.0),
        Pt::new(29.0, 1.0),
        Pt::new(29.0, 19.0),
        Pt::new(20.0, 19.0),
    ];
    board_of(&mut drawing).zones.push(zone);
    assert_eq!(shared(&drawing), (0, 0));
}

#[test]
fn two_near_pads_are_routed_each_to_the_pour() {
    for (parts, net, vias) in [
        (["U", "R"], "GND", 2),
        (["U", "R"], "VCC", 2),
        (["U", "C"], "GND", 2),
        (["U", "C"], "VCC", 0),
    ] {
        let mut drawing = board(parts, net, true);
        let laying = plan(&drawing);
        assert_eq!(laying.vias.len(), vias, "{parts:?} on {net}");
        Pours::default().put(&mut drawing, &laying);
        assert_eq!(shared(&drawing), (0, 0), "{parts:?} on {net}");
    }
}

#[test]
fn pads_on_two_pieces_of_a_pour_may_be_joined_by_a_track() {
    // Each has its via, but a track cuts the pour between them.
    let mut drawing = board(["U", "R"], "GND", true);
    let (a, b) = (Pt::new(8.8, 10.0), Pt::new(14.2, 10.0));
    let on = board_of(&mut drawing);
    let cut = vec![Pt::new(11.5, 0.4), Pt::new(11.5, 19.6)];
    on.tracks = vec![
        track(vec![A, a]),
        track(vec![B, b]),
        Track::new(CopperLayer::Bottom, 0.25, cut),
    ];
    on.vias = vec![via(a), via(b)];
    assert_eq!(shared(&drawing), (0, 1));
    let laying = plan(&drawing);
    assert!(laying.vias.is_empty(), "neither would share a way in");
    Pours::default().put(&mut drawing, &laying);
    assert_eq!(shared(&drawing), (0, 0));
}

#[test]
fn pads_beside_a_pour_may_be_joined_by_a_track() {
    let mut drawing = board(["U", "R"], "GND", true);
    board_of(&mut drawing).zones[0].outline = vec![
        Pt::new(1.0, 11.0),
        Pt::new(29.0, 11.0),
        Pt::new(29.0, 19.0),
        Pt::new(1.0, 19.0),
    ];
    assert!(plan(&drawing).vias.is_empty());
}

#[test]
fn near_pads_vias_keep_their_distance() {
    // Tracks above, below and outside the pads leave the room between them
    // as the best place for both vias, at one spot.
    for gap in [1.6, 2.0, 2.4, 2.6, 3.0] {
        let b = Pt::new(A.x + gap, A.y);
        let mut drawing = board(["U", "R"], "GND", true);
        let on = board_of(&mut drawing);
        on.placements[1].offset = b;
        let wall = |x: f64| track(vec![Pt::new(x, 5.0), Pt::new(x, 15.0)]);
        on.tracks = vec![wall(A.x - 1.0), wall(b.x + 1.0)];
        let Ok(laying) = plan_to(&drawing, b) else {
            continue;
        };
        let at: Vec<Pt> = laying.vias.iter().map(|v| v.at).collect();
        if let [p, q] = at[..] {
            assert!(p.distance(q) > 0.5, "{gap} mm apart: vias at {p:?}, {q:?}");
        }
        Pours::default().put(&mut drawing, &laying);
        let found = ecad_core::checks::run(&drawing, &footprints(), None).open;
        let close: Vec<_> = found
            .iter()
            .filter(|i| i.message.contains("Too close"))
            .map(|i| &i.message)
            .collect();
        assert!(close.is_empty(), "{gap} mm apart: {close:?}");
    }
}

#[test]
fn a_pad_joins_the_pour_itself_when_the_other_has() {
    let mut drawing = board(["U", "R"], "GND", true);
    let at = Pt::new(8.8, 10.0);
    let on = board_of(&mut drawing);
    on.tracks = vec![track(vec![A, at])];
    on.vias = vec![via(at)];
    let laying = plan(&drawing);
    assert_eq!(laying.vias.len(), 1);
    assert!(laying.length() < 2.0, "{:.1} mm", laying.length());
}

/// A chip at (15, 10), one net poured on the bottom under all of it: a row of
/// three pins either side, 3 mm out, and pad 7, `size` square, `x` from its
/// middle. The pins and pad named are on GND, the rest on no net.
fn chip(size: f64, x: f64, ground: &[i32]) -> (Drawing, HashMap<String, Footprint>) {
    let mut drawing = board(["U", "R"], "GND", true);
    let mut pads: Vec<Pad> = (0..6)
        .map(|i| Pad {
            number: i + 1,
            center: Pt::new(if i < 3 { -3.0 } else { 3.0 }, f64::from(i % 3 - 1) * 1.27),
            size: Size::new(1.0, 0.5),
            ..Pad::default()
        })
        .collect();
    pads.push(Pad {
        number: 7,
        center: Pt::new(x, 0.0),
        size: Size::new(size, size),
        ..Pad::default()
    });
    let mut footprints = footprints();
    let name = "CHIP".to_string();
    let footprint = Footprint {
        name: name.clone(),
        pads,
        ..Footprint::default()
    };
    footprints.insert(name.clone(), footprint);
    // The first part's pins: those on GND all where its wire starts.
    let part = &mut drawing.pages[0].parts[0];
    part.info.as_mut().unwrap().footprint = name.clone();
    part.items = (1..=7)
        .map(|number| {
            let off = Pt::new(-100.0, f64::from(number) * 50.0);
            let at = if ground.contains(&number) {
                Pt::ORIGIN
            } else {
                off
            };
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
            pin.number = number;
            pin.radius = 10.0;
            pin
        })
        .collect();
    let on = board_of(&mut drawing);
    on.placements[0].footprint = name;
    on.placements[0].offset = Pt::new(15.0, 10.0);
    on.placements[1].offset = Pt::new(27.0, 17.0);
    (drawing, footprints)
}

/// The pads sharing with pad 7 joined to the pins at `pins` by tracks, and a
/// via in it (`x` as in [`chip`]).
fn shared_on_chip(size: f64, x: f64, ground: &[i32], pins: &[Pt]) -> usize {
    let (mut drawing, footprints) = chip(size, x, ground);
    let middle = Pt::new(15.0 + x, 10.0);
    let on = board_of(&mut drawing);
    on.vias = vec![via(middle)];
    on.tracks = pins.iter().map(|&p| track(vec![p, middle])).collect();
    let fills = fill_board(&drawing, &footprints);
    let copper = BoardCopper::with_fills(&drawing, &footprints, Some(&fills));
    let page = drawing.board_page_index().unwrap();
    let board = drawing.pages[page].board.as_ref().unwrap();
    sharing(&drawing, &Netlist::new(&drawing), board, &copper, &fills).pads
}

#[test]
fn a_chips_pins_may_share_with_the_pad_under_it() {
    let (left, right) = (Pt::new(12.0, 10.0), Pt::new(18.0, 10.0));
    assert_eq!(shared_on_chip(3.0, 0.0, &[2, 5, 7], &[left, right]), 0);
    // A small pad among the pins is one like them, and one beside them all is
    // a tab.
    assert_eq!(shared_on_chip(1.0, 0.0, &[2, 5, 7], &[left, right]), 2);
    assert_eq!(shared_on_chip(3.0, 7.0, &[5, 7], &[right]), 1);
}

#[test]
fn a_pin_by_the_pad_under_its_chip_is_routed_to_it() {
    let vias = |size| {
        let (drawing, footprints) = chip(size, 0.0, &[2, 7]);
        let ask = Request {
            from: Pt::new(12.0, 10.0),
            from_layers: None,
            to: Pt::new(15.0, 10.0),
            to_layers: None,
            width: None,
        };
        let netlist = Netlist::new(&drawing);
        let mut pours = Pours::default();
        let laying = plan_connection(&drawing, &footprints, &netlist, &mut pours, ask);
        laying.unwrap().vias.len()
    };
    assert_eq!(vias(3.0), 0, "a track to the pad under it");
    assert_eq!(vias(1.0), 2, "a way each");
}

/// Pads the router joined before there was a pour, then the pour and a via
/// by the first put in.
fn routed_then_poured(parts: [&str; 2], net: &str) -> Drawing {
    let mut drawing = board(parts, net, false);
    let footprints = footprints();
    let open = Connections::new(&BoardCopper::new(&drawing, &footprints));
    let found = suggest(&drawing, &footprints, &Connections::pairs(&open.list));
    lay(&mut drawing, &found);
    let on = board_of(&mut drawing);
    assert_eq!(on.tracks.len(), 1);
    on.zones.push(Zone::new(net, CopperLayer::Bottom));
    let at = Pt::new(8.8, 10.0);
    on.tracks.push(track(vec![A, at]));
    on.vias.push(via(at));
    drawing
}

#[test]
fn re_route_gives_a_pad_its_own_way() {
    for (parts, net, after) in [(["U", "R"], "GND", 2), (["U", "C"], "VCC", 1)] {
        let mut drawing = routed_then_poured(parts, net);
        let footprints = footprints();
        let copper = BoardCopper::new(&drawing, &footprints);
        let id = board_of(&mut drawing).tracks[0].id;
        let re = Reroute::of(board_of(&mut drawing), &copper, id).expect("a route");
        let mut drawing = reroute(&drawing, &footprints, &[re], &mut || true).unwrap();
        assert_eq!(
            board_of(&mut drawing).vias.len(),
            after,
            "{parts:?} on {net}"
        );
        assert_eq!(shared(&drawing), (0, 0));
    }
}

#[test]
fn improve_gives_pads_that_share_a_way_each() {
    let drawing = routed_then_poured(["U", "R"], "GND");
    let footprints = footprints();
    assert_eq!(shared(&drawing), (1, 0));

    let ask = Improve {
        drawing: &drawing,
        footprints: &footprints,
        engines: engines(),
        budget: 20,
        finish: false,
        from: None,
        shorten: None,
        clear: false,
        scope: None,
    };
    let found = improve(ask, &mut || true, &mut |_| {}).expect("a board");
    assert!(found.better());
    assert_eq!((found.before.shared, found.after.shared), (1, 0));
    assert_eq!(shared(&found.drawing), (0, 0));
    assert_eq!(found.after.vias, 2);
}
