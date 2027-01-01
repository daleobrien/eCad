//! Manufacturing checks (P9): acid traps, slivers, silkscreen on pads,
//! copper near the board's edge.

use std::collections::HashMap;

use ecad_core::checks::Rule;
use ecad_core::footprint::{Footprint, FootprintGraphic, FootprintLayer, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::pour::Fill;
use ecad_core::{Board, BoardCopper, BoardPlacement, CopperLayer, Pt, Track, Via};
use uuid::Uuid;

/// A board with R1's footprint (one 1.2 mm pad, and `silk` as its
/// silkscreen) at `at`, and `tracks` and `vias`.
fn drawing(
    at: Pt,
    silk: Vec<Pt>,
    tracks: Vec<Track>,
    vias: Vec<Via>,
) -> (Drawing, HashMap<String, Footprint>) {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::ORIGIN]);
    pin.number = 1;
    let r1 = Part::new(
        vec![pin],
        Some(PartInfo {
            prefix: "R".into(),
            index: Some(1),
            footprint: "ONE".into(),
            ..PartInfo::default()
        }),
    );
    let placement = BoardPlacement {
        id: Uuid::new_v4(),
        part: r1.id,
        footprint: "ONE".into(),
        offset: at,
        ..BoardPlacement::default()
    };
    let mut d = Drawing::new_drawing();
    d.pages[0].parts = vec![r1];
    d.pages.push(Page {
        board: Some(Board {
            placements: vec![placement],
            tracks,
            vias,
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let mut graphics = Vec::new();
    if !silk.is_empty() {
        let mut line = Primitive::new(PrimitiveKind::Line, silk);
        line.line_width = 0.15;
        graphics.push(FootprintGraphic {
            layer: FootprintLayer::Silk,
            back: false,
            item: line,
        });
    }
    let one = Footprint {
        name: "ONE".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.2, 1.2),
            ..Pad::default()
        }],
        graphics,
        ..Footprint::default()
    };
    (d, HashMap::from([("ONE".to_string(), one)]))
}

fn board(d: &Drawing) -> &Board {
    d.pages[d.board_page_index().unwrap()]
        .board
        .as_ref()
        .unwrap()
}

/// The board's corner nearest the origin, and its far corner.
fn corners(d: &Drawing) -> (Pt, Pt) {
    let o = &board(d).outline;
    let min = Pt::new(
        o.iter().map(|p| p.x).fold(f64::MAX, f64::min),
        o.iter().map(|p| p.y).fold(f64::MAX, f64::min),
    );
    let max = Pt::new(
        o.iter().map(|p| p.x).fold(f64::MIN, f64::max),
        o.iter().map(|p| p.y).fold(f64::MIN, f64::max),
    );
    (min, max)
}

fn found(
    d: &Drawing,
    f: &HashMap<String, Footprint>,
    fills: Option<&[Fill]>,
) -> Vec<(Rule, String)> {
    let copper = BoardCopper::new(d, f);
    ecad_core::dfm::problems(board(d), &copper, f, &[], fills)
        .into_iter()
        .map(|p| (p.rule, p.message))
        .collect()
}

fn of(rule: Rule, all: &[(Rule, String)]) -> Vec<String> {
    all.iter()
        .filter(|p| p.0 == rule)
        .map(|p| p.1.clone())
        .collect()
}

/// A board with its part in the middle and nothing else, to place things on.
fn middle() -> Pt {
    let (d, _) = drawing(Pt::ORIGIN, vec![], vec![], vec![]);
    let (a, b) = corners(&d);
    Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

#[test]
fn tracks_meeting_sharply_are_an_acid_trap() {
    let m = middle();
    let p = |x: f64, y: f64| Pt::new(m.x + x, m.y + y);
    let sharp = vec![
        Track::new(CopperLayer::Top, 0.25, vec![p(5.0, 5.0), p(15.0, 5.0)]),
        Track::new(CopperLayer::Top, 0.25, vec![p(15.0, 5.0), p(7.0, 9.0)]),
    ];
    let (d, f) = drawing(m, vec![], sharp, vec![]);
    let traps = of(Rule::AcidTrap, &found(&d, &f, None));
    assert_eq!(traps, ["Tracks on the top layer meet at 27°, an acid trap"]);

    // A right angle, a 135° bend and tracks on different layers pass.
    let fine = vec![
        Track::new(
            CopperLayer::Top,
            0.25,
            vec![p(5.0, 5.0), p(15.0, 5.0), p(15.0, 12.0)],
        ),
        Track::new(
            CopperLayer::Top,
            0.25,
            vec![p(5.0, -5.0), p(10.0, -5.0), p(14.0, -1.0)],
        ),
        Track::new(CopperLayer::Bottom, 0.25, vec![p(15.0, 5.0), p(7.0, 9.0)]),
    ];
    let (d, f) = drawing(m, vec![], fine, vec![]);
    assert!(of(Rule::AcidTrap, &found(&d, &f, None)).is_empty());
}

#[test]
fn a_bend_doubling_sharply_in_one_track_is_a_trap() {
    let m = middle();
    let p = |x: f64, y: f64| Pt::new(m.x + x, m.y + y);
    let track = Track::new(
        CopperLayer::Top,
        0.25,
        vec![p(5.0, 5.0), p(15.0, 5.0), p(5.0, 8.0)],
    );
    let (d, f) = drawing(m, vec![], vec![track], vec![]);
    assert_eq!(of(Rule::AcidTrap, &found(&d, &f, None)).len(), 1);
}

#[test]
fn a_branch_part_way_along_a_track_is_a_trap() {
    let m = middle();
    let p = |x: f64, y: f64| Pt::new(m.x + x, m.y + y);
    let tracks = vec![
        Track::new(CopperLayer::Top, 0.25, vec![p(5.0, 5.0), p(15.0, 5.0)]),
        Track::new(CopperLayer::Top, 0.25, vec![p(10.0, 5.0), p(13.0, 8.0)]),
    ];
    let (d, f) = drawing(m, vec![], tracks, vec![]);
    let traps = of(Rule::AcidTrap, &found(&d, &f, None));
    assert_eq!(traps, ["Tracks on the top layer meet at 45°, an acid trap"]);
}

#[test]
fn a_wedge_under_a_pad_or_via_or_filled_is_no_trap() {
    let m = middle();
    let p = |x: f64, y: f64| Pt::new(m.x + x, m.y + y);
    let fork = |x: f64, y: f64| {
        vec![
            Track::new(CopperLayer::Top, 0.25, vec![p(x, y), p(x + 9.0, y)]),
            Track::new(CopperLayer::Top, 0.25, vec![p(x, y), p(x + 5.0, y + 5.0)]),
        ]
    };
    // Out of the part's 1.2 mm pad, then out of a via.
    let (d, f) = drawing(m, vec![], fork(0.0, 0.0), vec![]);
    assert!(of(Rule::AcidTrap, &found(&d, &f, None)).is_empty());
    let via = Via {
        id: Uuid::new_v4(),
        at: p(5.0, 5.0),
        diameter: 0.8,
        drill: 0.3,
        span: None,
        net: None,
    };
    let (d, f) = drawing(m, vec![], fork(5.0, 5.0), vec![via]);
    assert!(of(Rule::AcidTrap, &found(&d, &f, None)).is_empty());
    // In the open it's filled, with the board's teardrops on or off.
    let (mut d, f) = drawing(m, vec![], fork(5.0, 5.0), vec![]);
    assert_eq!(of(Rule::AcidTrap, &found(&d, &f, None)).len(), 1);
    let traps = |d: &Drawing| {
        let report = ecad_core::checks::run(d, &f, None);
        let all = report.open.iter();
        all.filter(|i| i.rule == Rule::AcidTrap).count()
    };
    let page = d.board_page_index().unwrap();
    assert!(!d.pages[page].board.as_ref().unwrap().teardrops);
    assert_eq!(traps(&d), 0);
    d.pages[page].board.as_mut().unwrap().teardrops = true;
    assert_eq!(traps(&d), 0);
}

#[test]
fn a_track_past_a_pads_or_vias_edge_is_a_trap() {
    let m = middle();
    let p = |x: f64, y: f64| Pt::new(m.x + x, m.y + y);
    let past = |x: f64, y: f64| {
        let points = vec![p(x - 3.0, y - 3.0), p(x, y), p(x + 3.0, y - 3.0)];
        vec![Track::new(CopperLayer::Top, 0.25, points)]
    };
    // Into the corner of the part's 1.2 mm pad: one warning for the pad.
    let (d, f) = drawing(m, vec![], past(0.0, -0.5), vec![]);
    let traps = of(Rule::AcidTrap, &found(&d, &f, None));
    assert_eq!(traps.len(), 1, "{traps:?}");
    assert!(traps[0].starts_with("A track on the top layer meets R1 pad 1 at 45°"));
    // Straight into it, there's none.
    let straight = Track::new(CopperLayer::Top, 0.25, vec![p(0.0, 0.0), p(5.0, 0.0)]);
    let (d, f) = drawing(m, vec![], vec![straight], vec![]);
    assert!(of(Rule::AcidTrap, &found(&d, &f, None)).is_empty());

    let via = Via {
        id: Uuid::new_v4(),
        at: p(8.0, 8.0),
        diameter: 0.8,
        drill: 0.3,
        span: None,
        net: None,
    };
    let track = Track::new(CopperLayer::Top, 0.25, vec![p(5.0, 8.4), p(11.0, 8.4)]);
    let (d, f) = drawing(m, vec![], vec![track], vec![via]);
    let traps = of(Rule::AcidTrap, &found(&d, &f, None));
    assert_eq!(traps.len(), 1, "{traps:?}");
    assert!(traps[0].starts_with("A track on the top layer meets a via at"));
}

#[test]
fn copper_near_the_edge_is_found() {
    let (min, max) = {
        let (d, _) = drawing(Pt::ORIGIN, vec![], vec![], vec![]);
        corners(&d)
    };
    let m = Pt::new((min.x + max.x) / 2.0, (min.y + max.y) / 2.0);
    // A track 0.1 mm in from the left edge, a via 0.3 mm in from the
    // bottom (its copper 0.05 mm from it), and the part's pad 0.7 mm in
    // (its edge 0.1 mm from it).
    let track = Track::new(
        CopperLayer::Top,
        0.2,
        vec![
            Pt::new(min.x + 0.2, m.y - 5.0),
            Pt::new(min.x + 0.2, m.y + 5.0),
        ],
    );
    let via = Via {
        id: Uuid::new_v4(),
        at: Pt::new(m.x, min.y + 0.3),
        diameter: 0.5,
        drill: 0.25,
        span: None,
        net: None,
    };
    let (d, f) = drawing(Pt::new(max.x - 0.7, m.y), vec![], vec![track], vec![via]);
    let near = of(Rule::NearEdge, &found(&d, &f, None));
    assert_eq!(near.len(), 3, "{near:?}");
    assert!(
        near.iter().any(|m| m.starts_with("A top track is 0.10 mm")),
        "{near:?}"
    );
    assert!(
        near.iter().any(|m| m.starts_with("A via is 0.05 mm")),
        "{near:?}"
    );
    assert!(
        near.iter().any(|m| m.starts_with("R1 pad 1 is 0.10 mm")),
        "{near:?}"
    );

    // Well inside: nothing.
    let (d, f) = drawing(m, vec![], vec![], vec![]);
    assert!(of(Rule::NearEdge, &found(&d, &f, None)).is_empty());
}

/// Another of R1, as R2, `by` from it.
fn add_r2(d: &mut Drawing, by: Pt) {
    let mut r2 = d.pages[0].parts[0].clone();
    r2.id = Uuid::new_v4();
    r2.info.as_mut().unwrap().index = Some(2);
    let page = d.board_page_index().unwrap();
    let placements = &mut d.pages[page].board.as_mut().unwrap().placements;
    let mut placed = placements[0].clone();
    placed.id = Uuid::new_v4();
    placed.part = r2.id;
    placed.offset += by;
    placements.push(placed);
    d.pages[0].parts.push(r2);
}

#[test]
fn silkscreen_over_another_parts_pad_is_found() {
    let m = middle();
    // A line over its own pad and on to 4 mm right of it.
    let (mut d, f) = drawing(
        m,
        vec![Pt::new(-2.0, 0.0), Pt::new(4.0, 0.0)],
        vec![],
        vec![],
    );
    // Its own pad is cut out of it: nothing to mend.
    assert!(of(Rule::SilkOnPad, &found(&d, &f, None)).is_empty());
    add_r2(&mut d, Pt::new(4.0, 0.0));
    assert_eq!(
        of(Rule::SilkOnPad, &found(&d, &f, None)),
        ["R1's silkscreen runs over R2 pad 1"]
    );
    // Covered by the solder mask, the pad is printed on like the rest.
    let mut masked = f.clone();
    for footprint in masked.values_mut() {
        footprint.pads.iter_mut().for_each(|pad| pad.no_mask = true);
    }
    assert!(of(Rule::SilkOnPad, &found(&d, &masked, None)).is_empty());
    // Clear of the pad: nothing.
    let (mut d, f) = drawing(
        m,
        vec![Pt::new(-2.0, 1.5), Pt::new(4.0, 1.5)],
        vec![],
        vec![],
    );
    add_r2(&mut d, Pt::new(4.0, 0.0));
    assert!(of(Rule::SilkOnPad, &found(&d, &f, None)).is_empty());
}

#[test]
fn the_boards_own_text_over_a_pad_is_found() {
    let m = middle();
    let (mut d, f) = drawing(m, vec![], vec![], vec![]);
    let mut text = |change: fn(&mut ecad_core::board_text::BoardText)| {
        let mut text = ecad_core::board_text::BoardText::new("HHH", m);
        change(&mut text);
        let page = d.board_page_index().unwrap();
        d.pages[page].board.as_mut().unwrap().texts = vec![text];
        of(Rule::SilkOnPad, &found(&d, &f, None))
    };
    let over = ["The text “HHH” runs over R1 pad 1, where it isn't printed"];
    assert_eq!(text(|_| ()), over);
    // On the other face, not printed, or clear of it: nothing.
    assert!(text(|t| t.back = true).is_empty());
    assert!(text(|t| t.layer = FootprintLayer::User).is_empty());
    assert!(text(|t| t.at.y += 3.0).is_empty());
}

#[test]
fn a_thin_piece_of_pour_is_a_sliver() {
    let m = middle();
    let (d, f) = drawing(m, vec![], vec![], vec![]);
    let rect = |w: f64, h: f64| {
        vec![vec![
            Pt::new(0.0, 0.0),
            Pt::new(w, 0.0),
            Pt::new(w, h),
            Pt::new(0.0, h),
        ]]
    };
    let fill = Fill {
        zone: Uuid::new_v4(),
        layer: CopperLayer::Top,
        net: None,
        priority: 0,
        shapes: vec![rect(10.0, 0.05), rect(5.0, 5.0)],
        islands: 0,
        area: 25.5,
    };
    let slivers = of(Rule::Sliver, &found(&d, &f, Some(&[fill])));
    assert_eq!(slivers.len(), 1, "{slivers:?}");
    assert!(
        slivers[0].starts_with("A sliver of top pour about 0.05 mm wide"),
        "{slivers:?}"
    );
}

#[test]
fn design_check_lists_them() {
    let m = middle();
    let (mut d, f) = drawing(
        m,
        vec![Pt::new(-2.0, 0.0), Pt::new(4.0, 0.0)],
        vec![],
        vec![],
    );
    add_r2(&mut d, Pt::new(4.0, 0.0));
    let report = ecad_core::checks::run(&d, &f, None);
    assert!(report
        .open
        .iter()
        .any(|i| i.rule == Rule::SilkOnPad && !i.is_error()));
}
