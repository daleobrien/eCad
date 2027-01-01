//! Pin swaps on the sheet: the two pins trade nets and the part stays as
//! it's drawn, whatever each pin was joined by (a label of its own, a wire
//! to other pins, nothing).

use std::collections::{BTreeMap, BTreeSet};

use ecad_core::board::Zone;
use ecad_core::model::{Drawing, NetStyle, Page, Part, PartInfo, Primitive, PrimitiveKind};
use ecad_core::netlist::Netlist;
use ecad_core::swaps::{self, Swap};
use ecad_core::{Board, CopperLayer, Extent, Pt};
use uuid::Uuid;

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

/// A pin ending at `at`, its part to the right of it, or to the left.
fn pin(number: i32, at: Pt, right: bool) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.text = format!("D{number}");
    pin.radius = 10.0;
    pin.angle = if right { 0.0 } else { std::f64::consts::PI };
    pin
}

fn part(prefix: &str, index: i32, pins: Vec<Primitive>) -> Part {
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        ..PartInfo::default()
    };
    Part::new(pins, Some(info))
}

/// U1, its pins 1 to 4 down its left side at x 200, 40 apart.
fn chip() -> Part {
    let at = |n: i32| pt(200.0, f64::from(n - 1) * 40.0);
    part("U", 1, (1..=4).map(|n| pin(n, at(n), true)).collect())
}

/// A part of one pin, ending at `at` from the left.
fn one(index: i32, at: Pt) -> Part {
    part("J", index, vec![pin(1, at, false)])
}

fn wire(points: &[Pt]) -> Part {
    let wire = Primitive::new(PrimitiveKind::Wire, points.to_vec());
    Part::new(vec![wire], None)
}

fn label(at: Pt, name: &str, style: Option<NetStyle>) -> Part {
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![at]);
    label.text = name.into();
    label.net_style = style;
    Part::new(vec![label], None)
}

fn drawing(parts: Vec<Part>) -> Drawing {
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = parts;
    drawing
}

type Pin = (String, i32);

/// The pins each pin is on a net with, itself among them.
fn joined(drawing: &Drawing) -> BTreeMap<Pin, BTreeSet<Pin>> {
    let netlist = Netlist::new(drawing);
    let mut nets: BTreeMap<usize, BTreeSet<Pin>> = BTreeMap::new();
    let mut out = BTreeMap::new();
    let mut on = Vec::new();
    for part in drawing.pages.iter().flat_map(|p| &p.parts) {
        let Some(info) = &part.info else { continue };
        for (item, pin) in part.items.iter().enumerate() {
            let me = (info.reference(), pin.number);
            let r = ecad_core::netlist::ItemRef {
                part: part.id,
                item,
            };
            match netlist.net_of.get(&r) {
                Some(&net) => {
                    nets.entry(net).or_default().insert(me.clone());
                    on.push((me, net));
                }
                None => {
                    out.insert(me.clone(), BTreeSet::from([me]));
                }
            }
        }
    }
    out.extend(on.into_iter().map(|(pin, net)| (pin, nets[&net].clone())));
    out
}

/// Swap U1's pins `a` and `b`: they trade nets, every other pin stays on
/// its own, and U1 is as it was drawn.
fn swapped(drawing: &mut Drawing, a: i32, b: i32) {
    let u1 = drawing.pages[0].parts[0].clone();
    let trade = |(part, n): &Pin| match n {
        n if part == "U1" && *n == a => (part.clone(), b),
        n if part == "U1" && *n == b => (part.clone(), a),
        n => (part.clone(), *n),
    };
    let wanted: BTreeMap<Pin, BTreeSet<Pin>> = joined(drawing)
        .iter()
        .map(|(pin, with)| (trade(pin), with.iter().map(trade).collect()))
        .collect();
    let swap = Swap::Pins { group: u1.id, a, b };
    assert!(swaps::apply(drawing, &swap));
    assert_eq!(joined(drawing), wanted);
    assert_eq!(drawing.pages[0].parts[0].items, u1.items);
    let note = drawing.swapped.last().unwrap();
    assert_eq!((&note.parts, &note.pins), (&vec![u1.id], &vec![a, b]));
}

fn labels(drawing: &Drawing) -> Vec<(String, Pt)> {
    let items = drawing.pages[0].parts.iter().flat_map(|p| &p.items);
    let labels = items.filter(|i| i.kind == PrimitiveKind::NetLabel);
    labels.map(|l| (l.text.clone(), l.points[0])).collect()
}

#[test]
fn labels_trade_names_and_nothing_moves() {
    let mut d = drawing(vec![
        chip(),
        wire(&[pt(200.0, 0.0), pt(180.0, 0.0)]),
        label(pt(180.0, 0.0), "SDA", None),
        label(pt(200.0, 40.0), "GND", Some(NetStyle::Ground)),
        one(1, pt(0.0, 0.0)),
        label(pt(0.0, 0.0), "SDA", None),
        one(2, pt(0.0, 80.0)),
        label(pt(0.0, 80.0), "GND", Some(NetStyle::Ground)),
    ]);
    let before = d.pages[0].parts.len();
    swapped(&mut d, 1, 2);
    assert_eq!(d.pages[0].parts.len(), before);
    let now = labels(&d);
    assert_eq!(now[0], ("GND".into(), pt(180.0, 0.0)));
    assert_eq!(now[1], ("SDA".into(), pt(200.0, 40.0)));
    // Each looks as its net's labels do.
    let style = |k: usize| d.pages[0].parts[k].items[0].net_style;
    assert_eq!(style(2), Some(NetStyle::Ground));
    assert_eq!(style(3), Some(NetStyle::Label));
    // And back again is where it was.
    swapped(&mut d, 1, 2);
    assert_eq!(labels(&d)[0], ("SDA".into(), pt(180.0, 0.0)));
}

#[test]
fn pins_wired_to_other_parts_are_cut_and_labelled() {
    let mut d = drawing(vec![
        chip(),
        one(1, pt(0.0, 0.0)),
        wire(&[pt(0.0, 0.0), pt(200.0, 0.0)]),
        one(2, pt(0.0, 40.0)),
        wire(&[pt(200.0, 40.0), pt(0.0, 40.0)]),
    ]);
    swapped(&mut d, 1, 2);
    // Unnamed nets get names: a label at the pin and one on the wire each.
    let names: Vec<String> = labels(&d).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["NET2", "NET1", "NET1", "NET2"]);
    // Swapped again there are labels to trade, and nothing's added.
    let before = d.pages[0].parts.len();
    swapped(&mut d, 1, 2);
    assert_eq!(d.pages[0].parts.len(), before);
}

#[test]
fn whatever_joins_a_pin_goes_to_the_other() {
    // Each way for a pin at `y` to be joined, to J`n` across the sheet.
    type Way = fn(f64, i32) -> Vec<Part>;
    let ways: [(&str, Way); 9] = [
        ("open", |_, _| vec![]),
        ("a loose wire", |y, _| {
            vec![wire(&[pt(200.0, y), pt(180.0, y)])]
        }),
        ("a label on it", |y, n| {
            let name = format!("L{n}");
            let there = pt(0.0, y);
            vec![
                label(pt(200.0, y), &name, None),
                one(n, there),
                label(there, &name, None),
            ]
        }),
        ("a label on a wire", |y, n| {
            let name = format!("L{n}");
            let there = pt(0.0, y);
            vec![
                wire(&[pt(200.0, y), pt(170.0, y)]),
                label(pt(170.0, y), &name, None),
                one(n, there),
                label(there, &name, None),
            ]
        }),
        ("a wire", |y, n| {
            vec![one(n, pt(0.0, y)), wire(&[pt(0.0, y), pt(200.0, y)])]
        }),
        ("a short wire", |y, n| {
            vec![one(n, pt(180.0, y)), wire(&[pt(180.0, y), pt(200.0, y)])]
        }),
        ("a wire with its label at the pin", |y, n| {
            vec![
                one(n, pt(0.0, y)),
                wire(&[pt(0.0, y), pt(200.0, y)]),
                label(pt(200.0, y), &format!("L{n}"), None),
            ]
        }),
        ("a wire through it", |y, n| {
            vec![
                one(n, pt(100.0, y)),
                wire(&[
                    pt(100.0, y),
                    pt(200.0, y),
                    pt(200.0, y + 20.0),
                    pt(0.0, y + 20.0),
                ]),
                one(n + 10, pt(0.0, y + 20.0)),
            ]
        }),
        ("two names the wire joins", |y, n| {
            let (a, b) = (format!("A{n}"), format!("B{n}"));
            vec![
                wire(&[pt(200.0, y), pt(100.0, y)]),
                label(pt(100.0, y), &a, None),
                label(pt(150.0, y), &b, None),
                one(n, pt(0.0, y)),
                label(pt(0.0, y), &a, None),
                one(n + 10, pt(0.0, y + 20.0)),
                label(pt(0.0, y + 20.0), &b, None),
            ]
        }),
    ];
    for (i, (first, one)) in ways.iter().enumerate() {
        for (j, (second, two)) in ways.iter().enumerate() {
            let mut parts = vec![chip()];
            parts.extend(one(0.0, 1));
            parts.extend(two(40.0, 2));
            let mut d = drawing(parts);
            // Nothing to trade between two open pins.
            if i < 2 && j < 2 {
                let group = d.pages[0].parts[0].id;
                assert!(!swaps::apply(&mut d, &Swap::Pins { group, a: 1, b: 2 }));
                assert!(d.swapped.is_empty());
                continue;
            }
            println!("{first}, and {second}");
            swapped(&mut d, 1, 2);
            swapped(&mut d, 2, 1);
        }
    }
}

#[test]
fn pins_that_touch_or_share_a_net_stay() {
    let refused = |parts: Vec<Part>| {
        let mut d = drawing(parts);
        let group = d.pages[0].parts[0].id;
        assert!(!swaps::apply(&mut d, &Swap::Pins { group, a: 1, b: 2 }));
        assert!(d.swapped.is_empty());
    };
    // Pin 1 on J1's, with no wire between to cut.
    let there = pt(200.0, 40.0);
    refused(vec![
        chip(),
        one(1, pt(200.0, 0.0)),
        label(there, "A", None),
    ]);
    refused(vec![chip(), wire(&[pt(200.0, 0.0), there])]);
}

#[test]
fn a_pin_left_open_on_purpose_trades_its_mark() {
    let mut chip = chip();
    chip.items[1].no_connect = Some(true);
    let group = chip.id;
    let mut d = drawing(vec![chip, label(pt(200.0, 0.0), "A", None)]);
    assert!(swaps::apply(&mut d, &Swap::Pins { group, a: 1, b: 2 }));
    let marks: Vec<_> = d.pages[0].parts[0]
        .items
        .iter()
        .map(|i| i.no_connect)
        .collect();
    assert_eq!(marks, [Some(true), None, None, None]);
}

#[test]
fn a_switch_showing_no_numbers_is_renumbered() {
    let mut switch = part(
        "SW",
        1,
        vec![pin(1, pt(0.0, 0.0), true), pin(2, pt(40.0, 0.0), false)],
    );
    for (pin, name) in switch.items.iter_mut().zip(["1", "2"]) {
        pin.text = name.into();
        pin.name_hidden = Some(true);
        pin.number_hidden = Some(true);
    }
    let group = switch.id;
    let mut d = drawing(vec![switch, label(pt(0.0, 0.0), "A", None)]);
    let before = labels(&d);
    assert!(swaps::apply(&mut d, &Swap::Pins { group, a: 1, b: 2 }));
    assert_eq!(labels(&d), before);
    assert_eq!(d.pages[0].parts[0].items[0].number, 2);
}

#[test]
fn a_pour_on_a_net_with_no_name_stays_on_it() {
    let mut d = drawing(vec![
        chip(),
        one(1, pt(0.0, 0.0)),
        wire(&[pt(0.0, 0.0), pt(200.0, 0.0)]),
        label(pt(200.0, 40.0), "A", None),
        one(2, pt(0.0, 200.0)),
        one(3, pt(100.0, 240.0)),
        wire(&[pt(0.0, 200.0), pt(100.0, 200.0), pt(100.0, 240.0)]),
    ]);
    let zone = |net: &str| Zone {
        id: Uuid::new_v4(),
        net: net.into(),
        layer: CopperLayer::Top,
        ..serde_json::from_str(r#"{"net": "", "layer": "top"}"#).unwrap()
    };
    d.pages.push(Page {
        board: Some(Board {
            zones: vec![zone("N1"), zone("N2")],
            ..Board::default()
        }),
        ..Page::new("Board")
    });
    swapped(&mut d, 1, 2);
    let zones = &d.pages[1].board.as_ref().unwrap().zones;
    // The first net has a name now, and the second is the first without.
    assert_eq!([&zones[0].net, &zones[1].net], ["NET1", "N1"]);
}

#[test]
fn labels_on_a_short_wire_cut_dont_cover_each_other() {
    for steps in 2..=9 {
        let from = 200.0 - f64::from(steps) * 10.0;
        let mut parts = vec![chip()];
        for (n, y) in [(1, 0.0), (2, 40.0)] {
            parts.push(one(n, pt(from, y)));
            parts.push(wire(&[pt(from, y), pt(200.0, y)]));
        }
        let mut d = drawing(parts);
        swapped(&mut d, 1, 2);
        let items = d.pages[0].parts.iter().flat_map(|p| &p.items);
        let boxes: Vec<_> = items
            .filter(|i| i.kind == PrimitiveKind::NetLabel)
            .map(|l| l.bounds())
            .collect();
        assert_eq!(boxes.len(), 4);
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                let over = a.x < b.max_x() && b.x < a.max_x() && a.y < b.max_y() && b.y < a.max_y();
                assert!(!over, "{steps} steps long: {a:?} {b:?}");
            }
        }
    }
}
