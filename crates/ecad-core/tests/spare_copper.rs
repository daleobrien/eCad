//! What Improve hands over has no copper the board can do without
//! (`Improved::tidy`): a track between things a pour joins goes, with the
//! vias it leaves going nowhere; one that's needed, or changed by hand, stays,
//! as does one to a via that only just meets its pad.

use std::collections::HashMap;

use ecad_core::connections::Connections;
use ecad_core::document::{read_drawing, write_drawing};
use ecad_core::engine::engines;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::pour::fill_board;
use ecad_core::suggest::{improve, lay, suggest, Improve, Improved};
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Netlist, Pt, Zone};
use uuid::Uuid;

fn footprints() -> HashMap<String, Footprint> {
    let smd = Footprint {
        name: "SMD".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.5, 1.5),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    HashMap::from([("SMD".to_string(), smd)])
}

/// Two pads of one net, 10 mm apart, the first on the top and the second on
/// `side`, the connection between them routed with no pour there.
fn routed(side: CopperLayer) -> Drawing {
    let part = |i: i32| {
        let at = Pt::new(f64::from(i) * 50.0, 0.0);
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
        pin.number = 1;
        pin.radius = 10.0;
        let info = PartInfo {
            prefix: "R".into(),
            index: Some(i),
            footprint: "SMD".into(),
            ..PartInfo::default()
        };
        Part::new(vec![pin], Some(info))
    };
    let parts = [part(0), part(1)];
    let place = |part: &Part, x: f64, side| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "SMD".into(),
        offset: Pt::new(x, 10.0),
        side: Some(side),
        ..BoardPlacement::default()
    };
    let placements = vec![
        place(&parts[0], 10.0, CopperLayer::Top),
        place(&parts[1], 20.0, side),
    ];
    let wire = vec![Pt::ORIGIN, Pt::new(50.0, 0.0)];
    let wire = Part::new(vec![Primitive::new(PrimitiveKind::Wire, wire)], None);
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts.into_iter().chain([wire]).collect();
    drawing.pages.push(Page {
        board: Some(Board {
            outline: vec![
                Pt::new(0.0, 0.0),
                Pt::new(30.0, 0.0),
                Pt::new(30.0, 20.0),
                Pt::new(0.0, 20.0),
            ],
            placements,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let footprints = footprints();
    let open = Connections::new(&BoardCopper::new(&drawing, &footprints));
    let wanted = Connections::pairs(&open.list);
    assert_eq!(wanted.len(), 1);
    let found = suggest(&drawing, &footprints, &wanted);
    lay(&mut drawing, &found);
    assert_eq!(open_on(&drawing), 0);
    drawing
}

fn board(drawing: &mut Drawing) -> &mut Board {
    let page = drawing.board_page_index().unwrap();
    drawing.pages[page].board.as_mut().unwrap()
}

/// Pour the pads' net on the top.
fn pour(drawing: &mut Drawing) {
    let net = Netlist::new(drawing).nets[0].name.clone();
    let zone = Zone::new(&net, CopperLayer::Top);
    board(drawing).zones.push(zone);
}

fn open_on(drawing: &Drawing) -> usize {
    let footprints = footprints();
    let fills = fill_board(drawing, &footprints);
    BoardCopper::with_fills(drawing, &footprints, Some(&fills))
        .unrouted()
        .len()
}

/// `drawing` as Improve hands it over when it has no steps to change it.
fn handed_over(drawing: &Drawing) -> Improved {
    let footprints = footprints();
    let ask = Improve {
        drawing,
        footprints: &footprints,
        engines: engines(),
        budget: 0,
        finish: false,
        from: None,
        shorten: None,
        clear: false,
        scope: None,
    };
    let found = improve(ask, &mut || true, &mut |_| {}).expect("a board");
    found.tidy(drawing, &footprints, None, None)
}

/// The pads on opposite faces, and the route between them a track on each
/// layer that meet at a via at `mid`.
fn through(mid: Pt) -> Drawing {
    let mut drawing = routed(CopperLayer::Bottom);
    let given = board(&mut drawing);
    let (from, to) = (Pt::new(10.0, 10.0), Pt::new(20.0, 10.0));
    given.tracks.clear();
    given.vias.truncate(1);
    given.vias[0].at = mid;
    let track = |layer, points| ecad_core::Track::new(layer, 0.25, points);
    given.tracks = vec![
        track(CopperLayer::Top, vec![from, mid]),
        track(CopperLayer::Bottom, vec![mid, to]),
    ];
    let route = &mut given.routes[0];
    let leg = |layer| ecad_core::laid::LaidLeg {
        layer,
        wraps: Vec::new(),
    };
    route.legs = vec![leg(CopperLayer::Top), leg(CopperLayer::Bottom)];
    if route.from.distance(from) > 1e-6 {
        std::mem::swap(&mut route.from, &mut route.to);
        std::mem::swap(&mut route.from_pad, &mut route.to_pad);
    }
    route.tracks = given.tracks.iter().map(|t| t.id).collect();
    route.vias = vec![given.vias[0].id];
    route.fingerprint = ecad_core::laid::fingerprint(&given.tracks, &given.vias);
    drawing
}

#[test]
fn a_track_between_pads_a_pour_joins_goes() {
    let mut drawing = routed(CopperLayer::Top);
    let mut same = handed_over(&drawing);
    assert_eq!(board(&mut same.drawing).tracks.len(), 1, "it's needed");

    pour(&mut drawing);
    let mut tidy = handed_over(&drawing);
    assert!(tidy.better());
    assert_eq!(open_on(&tidy.drawing), 0);
    let after = board(&mut tidy.drawing);
    assert!(after.tracks.is_empty() && after.vias.is_empty() && after.routes.is_empty());
}

#[test]
fn the_part_of_a_route_a_pour_joins_goes_and_the_rest_still_follows_its_part() {
    let (mid, to) = (Pt::new(15.0, 10.0), Pt::new(20.0, 10.0));
    let mut drawing = through(mid);
    let route = &board(&mut drawing).routes[0];
    let to_pad = route.to_pad;
    assert!(to_pad.is_some());
    pour(&mut drawing);

    let mut tidy = handed_over(&drawing);
    assert_eq!(open_on(&tidy.drawing), 0);
    let after = board(&mut tidy.drawing);
    let layers: Vec<_> = after.tracks.iter().map(|t| t.layer).collect();
    assert_eq!(layers, [CopperLayer::Bottom]);
    assert_eq!(after.vias.len(), 1);
    let [route] = &after.routes[..] else {
        panic!("one route: {:?}", after.routes);
    };
    assert!(route.intact(after));
    assert_eq!((route.from, route.from_pad), (mid, None));
    assert_eq!((route.to, route.to_pad), (to, to_pad));
}

#[test]
fn a_track_changed_by_hand_stays() {
    let mut drawing = routed(CopperLayer::Top);
    pour(&mut drawing);
    board(&mut drawing).tracks[0].width += 0.05;
    let mut tidy = handed_over(&drawing);
    assert!(!tidy.better());
    assert_eq!(board(&mut tidy.drawing).tracks, board(&mut drawing).tracks);
}

#[test]
fn a_via_left_alone_goes_and_one_that_stitches_two_pours_stays() {
    let mut drawing = routed(CopperLayer::Top);
    pour(&mut drawing);
    let via = ecad_core::Via {
        id: Uuid::new_v4(),
        at: Pt::new(5.0, 5.0),
        diameter: 0.6,
        drill: 0.3,
        span: None,
        net: None,
    };
    board(&mut drawing).vias.push(via);
    let mut tidy = handed_over(&drawing);
    assert!(board(&mut tidy.drawing).vias.is_empty());

    let mut below = board(&mut drawing).zones[0].clone();
    below.id = Uuid::new_v4();
    below.layer = CopperLayer::Bottom;
    board(&mut drawing).zones.push(below);
    let mut tidy = handed_over(&drawing);
    assert_eq!(board(&mut tidy.drawing).vias.len(), 1);
}

#[test]
fn a_track_to_a_via_that_only_just_meets_its_pad_stays() {
    // The pad's edge is at 10.75 and the via is 0.3 in radius: edge to edge,
    // and overlapping by 0.03 and by 0.2.
    for (x, tracks) in [(11.05, 2), (11.02, 2), (10.85, 1)] {
        let drawing = through(Pt::new(x, 10.0));
        assert_eq!(open_on(&drawing), 0);
        let mut tidy = handed_over(&drawing).drawing;
        assert_eq!(board(&mut tidy).tracks.len(), tracks, "via at {x}");
        // The last digit of the via's place is what a loaded file can change.
        for nudge in [-1e-9, 0.0, 1e-9] {
            let bytes = write_drawing(&tidy).unwrap();
            let mut again = read_drawing(&bytes).unwrap();
            board(&mut again).vias[0].at.x += nudge;
            assert_eq!(open_on(&again), 0, "via at {x}, moved {nudge}");
        }
    }
}

#[test]
fn a_track_to_a_via_that_only_just_meets_both_its_pads_stays() {
    // The second pad moved so the via overlaps each by 0.03, and a track from
    // the via to the first pad only.
    let mut drawing = through(Pt::new(11.02, 10.0));
    let far = Pt::new(12.04, 10.0);
    let given = board(&mut drawing);
    given.placements[1].offset = far;
    given.tracks.truncate(1);
    let print = ecad_core::laid::fingerprint(&given.tracks, &given.vias);
    let route = &mut given.routes[0];
    route.tracks.truncate(1);
    route.legs.truncate(1);
    (route.to, route.fingerprint) = (far, print);
    assert_eq!(open_on(&drawing), 0);
    let mut tidy = handed_over(&drawing).drawing;
    assert_eq!(board(&mut tidy).tracks.len(), 1);
}
