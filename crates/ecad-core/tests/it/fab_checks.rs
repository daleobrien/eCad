//! Design Check's rules for what a fab can drill, print and join: holes, vias
//! and rings, pads by bare holes, solder mask between pads, and parts hanging
//! on one spoke of a pour.

use std::collections::HashMap;

use ecad_core::board::Zone;
use ecad_core::checks::{run, Rule};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::pour::fill_board;
use ecad_core::rules::Fab;
use ecad_core::{Board, BoardPlacement, CopperLayer, Pt, Track, Via};
use uuid::Uuid;

type Parts = HashMap<String, Footprint>;

fn pad(number: i32, x: f64, y: f64, w: f64, h: f64) -> Pad {
    Pad {
        number,
        center: Pt::new(x, y),
        size: Size::new(w, h),
        ..Pad::default()
    }
}

/// A plated hole `drill` across in a round pad `across`, as pad `number`.
fn plated(number: i32, x: f64, across: f64, drill: f64) -> Pad {
    Pad {
        drill: Some(drill),
        shape: ecad_core::footprint::PadShape::Circle,
        ..pad(number, x, 0.0, across, across)
    }
}

/// A board with a part, U1, of `pads` in its middle.
fn board_of(pads: Vec<Pad>) -> (Drawing, Parts) {
    let pin = |number: i32| {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(f64::from(number), 0.0)]);
        pin.number = number;
        pin
    };
    let u1 = Part::new(
        (1..=4).map(pin).collect(),
        Some(PartInfo {
            prefix: "U".into(),
            index: Some(1),
            footprint: "IT".into(),
            ..PartInfo::default()
        }),
    );
    let outline = Board::default().outline;
    let middle = (outline[0] + outline[2]) * 0.5;
    let placement = BoardPlacement {
        id: Uuid::new_v4(),
        part: u1.id,
        footprint: "IT".into(),
        offset: middle,
        ..BoardPlacement::default()
    };
    let mut d = Drawing::new_drawing();
    d.pages[0].parts = vec![u1];
    d.pages.push(Page {
        board: Some(Board {
            placements: vec![placement],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    let it = Footprint {
        name: "IT".into(),
        pads,
        ..Footprint::default()
    };
    (d, HashMap::from([("IT".to_string(), it)]))
}

fn board(d: &mut Drawing) -> &mut Board {
    let page = d.board_page_index().unwrap();
    d.pages[page].board.as_mut().unwrap()
}

fn middle(d: &mut Drawing) -> Pt {
    board(d).placements[0].offset
}

/// What breaks `rule`, and whether each is an error.
fn found(d: &Drawing, parts: &Parts, rule: Rule) -> Vec<(bool, String)> {
    let fills = fill_board(d, parts);
    let report = run(d, parts, Some(&fills));
    let of = report.open.iter().filter(|issue| issue.rule == rule);
    of.map(|i| (i.is_error(), i.message.clone())).collect()
}

fn add_via(d: &mut Drawing, off: f64, diameter: f64, drill: f64) {
    let at = middle(d) + Pt::new(off, 10.0);
    board(d).vias.push(Via {
        id: Uuid::new_v4(),
        at,
        diameter,
        drill,
        span: None,
        net: None,
    });
}

#[test]
fn vias_the_fab_cant_make_are_errors_one_for_each_size() {
    let (mut d, parts) = board_of(Vec::new());
    // As JLCPCB makes them, its smallest too.
    add_via(&mut d, 0.0, 0.6, 0.3);
    add_via(&mut d, 2.0, 0.25, 0.15);
    for rule in [Rule::SmallHole, Rule::SmallVia, Rule::ThinRing] {
        assert!(found(&d, &parts, rule).is_empty(), "{rule:?}");
    }
    for off in [4.0, 6.0, 8.0] {
        add_via(&mut d, off, 0.2, 0.1);
    }
    add_via(&mut d, 10.0, 0.36, 0.3);
    let error = |text: &str| vec![(true, text.to_string())];
    assert_eq!(
        found(&d, &parts, Rule::SmallHole),
        error("3 vias have a 0.10 mm hole (the fab's smallest is 0.15 mm)")
    );
    assert_eq!(
        found(&d, &parts, Rule::SmallVia),
        error("3 vias are 0.20 mm across (the fab's smallest is 0.25 mm)")
    );
    assert_eq!(
        found(&d, &parts, Rule::ThinRing),
        error("A via has 0.03 mm of copper round the hole (the fab needs 0.05 mm)")
    );
    // A custom fab's own ring is for vias too.
    let b = board(&mut d);
    b.fab_limits = b.limits();
    b.fab = Fab::Custom;
    b.fab_limits.ring = 0.12;
    assert_eq!(found(&d, &parts, Rule::ThinRing).len(), 3);
}

#[test]
fn a_parts_thin_rings_are_one_error() {
    let thin = vec![
        plated(1, 0.0, 1.2, 0.8),
        plated(2, 3.0, 1.1, 0.8),
        plated(3, 6.0, 1.0, 0.8),
    ];
    let (d, parts) = board_of(thin);
    let rings = found(&d, &parts, Rule::ThinRing);
    assert_eq!(rings.len(), 1);
    assert_eq!(
        rings[0].1,
        "U1 pad 3 has 0.10 mm of copper round its hole (the fab needs 0.18 mm), \
         and 1 more of its pads is under"
    );
    assert!(rings[0].0);
    let (d, parts) = board_of(vec![plated(1, 0.0, 1.0, 0.1)]);
    assert_eq!(found(&d, &parts, Rule::SmallHole).len(), 1);

    // Under a chip, a hole in its big pad is a via.
    let under = vec![pad(1, 0.0, 0.0, 3.0, 3.0), plated(1, 0.5, 0.5, 0.2)];
    let (d, parts) = board_of(under);
    assert!(found(&d, &parts, Rule::ThinRing).is_empty());
}

#[test]
fn a_pad_by_its_own_parts_bare_hole_is_a_warning() {
    let with = |gap: f64| {
        let peg = Pad {
            unplated: true,
            ..plated(0, 0.0, 1.0, 1.0)
        };
        let side = |number, way: f64| pad(number, way * (0.5 + gap + 0.3), 0.0, 0.6, 1.0);
        let (d, parts) = board_of(vec![peg, side(1, 1.0), side(2, -1.0)]);
        found(&d, &parts, Rule::PadByHole)
    };
    assert!(with(0.2).is_empty());
    let near = with(0.15);
    assert_eq!(near.len(), 1, "{near:?}");
    let (error, text) = &near[0];
    assert!(!error);
    assert!(
        text.ends_with(
            "is 0.15 mm from its own bare hole (the fab needs 0.20 mm), and 1 more pad as near"
        ),
        "{text}"
    );
}

#[test]
fn a_fault_in_a_footprint_is_said_once_for_all_its_parts() {
    let peg = Pad {
        unplated: true,
        ..plated(0, 0.0, 1.0, 1.0)
    };
    let (mut d, parts) = board_of(vec![peg, pad(1, 0.7, 0.0, 0.6, 1.0)]);
    for number in 2..=3 {
        let mut part = d.pages[0].parts[0].clone();
        part.id = Uuid::new_v4();
        part.info.as_mut().unwrap().index = Some(number);
        let mut placement = board(&mut d).placements[0].clone();
        placement.id = Uuid::new_v4();
        placement.part = part.id;
        placement.offset += Pt::new(0.0, 5.0 * f64::from(number));
        d.pages[0].parts.push(part);
        board(&mut d).placements.push(placement);
    }
    let cut = found(&d, &parts, Rule::PadByHole);
    assert_eq!(cut.len(), 1, "{cut:?}");
    assert!(
        cut[0].1.contains("is cut by its own bare hole")
            && cut[0]
                .1
                .ends_with("and 2 more parts have the same footprint"),
        "{cut:?}"
    );
}

/// Pads 1 to 4 in a row, `gap` apart, each opening 0.05 mm past its copper.
fn row(gap: f64) -> (Drawing, Parts) {
    let pads = (0..4).map(|i| pad(i + 1, f64::from(i) * (0.3 + gap), 0.0, 0.3, 1.0));
    board_of(pads.collect())
}

/// Put pins `pins` of U1 on net `name`, each by a label on it.
fn name_pins(d: &mut Drawing, pins: &[i32], name: &str) {
    for pin in pins {
        let mut label =
            Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(f64::from(*pin), 0.0)]);
        label.text = name.into();
        d.pages[0].parts.push(Part::new(vec![label], None));
    }
}

#[test]
fn a_thin_strip_of_mask_between_pads_is_a_warning() {
    let (mut d, parts) = row(0.2);
    assert!(found(&d, &parts, Rule::ThinMask).is_empty());
    // Black needs more.
    board(&mut d).mask_colour = "Matte black".into();
    assert_eq!(found(&d, &parts, Rule::ThinMask).len(), 1);

    let (mut d, parts) = row(0.16);
    let thin = found(&d, &parts, Rule::ThinMask);
    assert_eq!(thin.len(), 1, "{thin:?}");
    assert!(!thin[0].0);
    assert!(
        thin[0]
            .1
            .starts_with("Only 0.06 mm of solder mask between U1 pads")
            && thin[0]
                .1
                .ends_with("(the fab needs 0.10 mm), and 2 more pairs"),
        "{thin:?}"
    );
    // Solder between two pads of one net shorts nothing.
    name_pins(&mut d, &[1, 2], "A");
    let thin = found(&d, &parts, Rule::ThinMask);
    assert!(thin[0].1.ends_with("and 1 more pair"), "{thin:?}");
    // A custom fab gives nothing to go by.
    board(&mut d).fab = Fab::Custom;
    assert!(found(&d, &parts, Rule::ThinMask).is_empty());
    // None at all.
    let (d, parts) = row(0.1);
    let none = found(&d, &parts, Rule::ThinMask);
    assert!(none[0].1.starts_with("No solder mask between"), "{none:?}");
}

#[test]
fn a_part_on_one_spoke_of_its_ground_is_a_warning() {
    // Pad 1 is walled in on three sides, so a spoke can only go left.
    let walled = || {
        vec![
            pad(1, 0.0, 0.0, 1.0, 1.0),
            pad(2, 1.2, 0.0, 0.8, 3.0),
            pad(3, 0.3, 1.2, 1.4, 0.8),
            pad(4, 0.3, -1.2, 1.4, 0.8),
        ]
    };
    let poured = |net: &str, pins: &[i32]| {
        let (mut d, parts) = board_of(walled());
        name_pins(&mut d, pins, net);
        board(&mut d).zones = vec![Zone::new(net, CopperLayer::Top)];
        (d, parts)
    };
    let (mut d, parts) = poured("GND", &[1]);
    let weak = found(&d, &parts, Rule::WeakJoin);
    assert_eq!(weak.len(), 1, "{weak:?}");
    assert!(!weak[0].0);
    assert!(
        weak[0].1.starts_with("One 0.3") && weak[0].1.ends_with("joins U1 to the GND pour"),
        "{weak:?}"
    );

    // Not for a signal, nor where another pin has spokes too.
    let (signal, parts_too) = poured("DATA", &[1]);
    assert!(found(&signal, &parts_too, Rule::WeakJoin).is_empty());
    let (two, parts_too) = poured("GND", &[1, 2]);
    assert!(found(&two, &parts_too, Rule::WeakJoin).is_empty());

    // A track helps.
    let at = middle(&mut d);
    board(&mut d).tracks.push(Track::new(
        CopperLayer::Top,
        0.3,
        vec![at, at + Pt::new(-4.0, 0.0)],
    ));
    assert!(found(&d, &parts, Rule::WeakJoin).is_empty());
}
