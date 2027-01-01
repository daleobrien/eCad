//! Rounded corners on a real drawing: U1 pin 1 joined to J1 pin 1 by DP, a
//! track with three square bends, and a GND pour round it. The Gerbers have
//! true arcs, the pour keeps its gap from the copper as it's made, Design
//! Check finds nothing new, and a net's length and tuning go by the arcs.

use std::collections::HashMap;

use ecad_core::derived::Derived;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::geometry::{path_length, segment_distance};
use ecad_core::gerber::manufacturing;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::{Board, BoardPlacement, CopperLayer, Pt, Track, Zone};
use uuid::Uuid;

fn pin(number: i32, at: Pt) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.radius = 10.0;
    pin
}

fn part(prefix: &str, at: Pt) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(1),
        footprint: "ONE".into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin(1, at)], Some(info))
}

fn named(name: &str, a: Pt, b: Pt) -> Vec<Part> {
    let wire = Primitive::new(PrimitiveKind::Wire, vec![a, b]);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![a]);
    label.text = name.into();
    vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
}

fn board(round_corners: bool) -> (Drawing, HashMap<String, Footprint>) {
    let u1 = part("U", Pt::new(0.0, 0.0));
    let j1 = part("J", Pt::new(100.0, 0.0));
    let placement = |part: &Part, at: Pt| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "ONE".into(),
        offset: at,
        rotation: 0.0,
        side: None,
        ..BoardPlacement::default()
    };
    let placements = vec![
        placement(&u1, Pt::new(20.0, 25.0)),
        placement(&j1, Pt::new(50.0, 25.0)),
    ];
    let mut parts = vec![u1, j1];
    parts.extend(named("DP", Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)));
    parts.extend(named("GND", Pt::new(0.0, -50.0), Pt::new(20.0, -50.0)));
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing.pages.push(Page {
        board: Some(Board {
            placements,
            tracks: vec![Track::new(
                CopperLayer::Top,
                0.25,
                vec![
                    Pt::new(20.0, 25.0),
                    Pt::new(35.0, 25.0),
                    Pt::new(35.0, 35.0),
                    Pt::new(50.0, 35.0),
                    Pt::new(50.0, 25.0),
                ],
            )],
            // Kept though no GND pad joins it.
            zones: vec![Zone {
                keep_islands: true,
                ..Zone::new("GND", CopperLayer::Top)
            }],
            round_corners,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let one = Footprint {
        name: "ONE".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.2, 1.2),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("ONE".to_string(), one)]))
}

fn derived(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Derived {
    let fills = ecad_core::pour::fill_board(drawing, footprints);
    Derived::work_out(drawing, footprints.clone(), Some(&fills))
}

#[test]
fn the_gerbers_have_an_arc_for_each_bend() {
    let arcs = |round| {
        let (drawing, footprints) = board(round);
        let files = manufacturing(&drawing, &footprints, "t").unwrap().files;
        let copper = files.iter().find(|(n, _)| n == "t-F_Cu.gbr").unwrap();
        let arc = |l: &&str| l.contains('I') && l.ends_with("D01*");
        copper.1.lines().filter(arc).count()
    };
    assert_eq!(arcs(false), 0);
    assert_eq!(arcs(true), 3);
}

#[test]
fn a_net_drawn_with_arcs_has_them_in_the_gerbers_and_the_pour_goes_round() {
    let (mut drawing, footprints) = board(false);
    ecad_core::rules::set_board_style(&mut drawing, ecad_core::band::Style::Arcs);
    let files = manufacturing(&drawing, &footprints, "t").unwrap().files;
    let copper = files.iter().find(|(n, _)| n == "t-F_Cu.gbr").unwrap();
    let arc = |l: &&str| l.contains('I') && l.ends_with("D01*");
    assert_eq!(copper.1.lines().filter(arc).count(), 3);
    // Wider than rounded corners', so the net is shorter.
    let long = |drawing: &Drawing| {
        let derived = derived(drawing, &footprints);
        path_length(&derived.made().unwrap().tracks[0].points)
    };
    assert!(long(&drawing) < long(&board(true).0) - 1.0);
    let fills = ecad_core::pour::fill_board(&drawing, &footprints);
    let report = ecad_core::checks::run(&drawing, &footprints, Some(&fills));
    let too_near = report.open.iter().filter(|i| i.message.contains("mm from"));
    assert_eq!(too_near.count(), 0);
}

#[test]
fn a_pour_keeps_its_gap_from_the_arcs() {
    let (drawing, footprints) = board(true);
    let derived = derived(&drawing, &footprints);
    let track = &derived.made().unwrap().tracks[0];
    assert!(track.points.len() > 20);
    let fills = ecad_core::pour::fill_board(&drawing, &footprints);
    assert!(!fills[0].shapes.is_empty());
    let mut nearest = f64::MAX;
    for contour in fills[0].shapes.iter().flatten() {
        for i in 0..contour.len() {
            let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
            for (c, d) in track.segments() {
                nearest = nearest.min(segment_distance(a, b, c, d) - track.width / 2.0);
            }
        }
    }
    let gap = Board::default().clearance;
    assert!((nearest - gap).abs() < 0.01, "{nearest}");
}

#[test]
fn nothing_else_changes() {
    let (sharp, footprints) = board(false);
    let (round, _) = board(true);
    let kinds = |drawing: &Drawing| {
        let fills = ecad_core::pour::fill_board(drawing, &footprints);
        let report = ecad_core::checks::run(drawing, &footprints, Some(&fills));
        let mut found: Vec<String> = report.open.iter().map(|i| i.message.clone()).collect();
        found.sort();
        found
    };
    assert_eq!(kinds(&round), kinds(&sharp));
    // What's edited is as it was; what's made is shorter.
    let derived = derived(&round, &footprints);
    let points = |copper: Option<&ecad_core::BoardCopper>| copper.unwrap().tracks[0].points.clone();
    assert_eq!(points(derived.copper.as_ref()).len(), 5);
    let made = path_length(&points(derived.made()));
    assert!(made < 50.0 && made > 49.0, "{made}");
}

#[test]
fn lengthening_makes_up_what_the_arcs_cut_off() {
    let (mut drawing, footprints) = board(true);
    let net = |drawing: &Drawing| {
        let list = ecad_core::Netlist::new(drawing);
        list.nets.iter().position(|n| n.name == "DP").unwrap()
    };
    let mut props = drawing.net_props("DP");
    props.min_length = Some(60.0);
    drawing.nets.insert("DP".into(), props);
    let dp = net(&drawing);
    let tuning = ecad_core::tune::tune_net(&drawing, &footprints, dp).unwrap();
    assert!(ecad_core::tune::apply(&mut drawing, &tuning.tuned));
    let copper = derived(&drawing, &footprints);
    let made = path_length(&copper.made().unwrap().tracks[0].points);
    assert!((made - 60.0).abs() < 0.02, "{made}");
}
