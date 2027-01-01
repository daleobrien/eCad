use std::path::Path;

use super::*;
use crate::model::{Page, UnitDrawing};

const INK: (f64, RGBA) = (
    0.5,
    RGBA {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    },
);

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

/// A pin ending at `at`, its part to the right of it, or to the left.
fn pin(number: i32, name: &str, at: Pt, right: bool) -> Primitive {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = number;
    pin.text = name.into();
    pin.radius = 10.0;
    pin.angle = if right { 0.0 } else { std::f64::consts::PI };
    pin
}

/// A chip with these pins down its left side, 10 mm apart, in this order.
fn chip(prefix: &str, name: &str, pins: &[(i32, &str)]) -> Part {
    let pins = pins.iter().enumerate();
    let pins =
        pins.map(|(row, (number, name))| pin(*number, name, pt(0.0, -10.0 * row as f64), true));
    let info = PartInfo {
        prefix: prefix.into(),
        name: name.into(),
        footprint: format!("{name}-FP"),
        ..PartInfo::default()
    };
    Part::new(pins.collect(), Some(info))
}

/// `definition` placed at `at`, numbered 1.
fn placed(definition: &Part, at: Pt) -> Part {
    let link = LibraryLink::new("Old.ecadpart", at);
    let items = definition.items.iter().map(|i| link.apply(i)).collect();
    let mut part = Part::new(items, definition.info.clone());
    part.link = Some(link);
    if let Some(info) = part.info.as_mut() {
        info.index = Some(1);
    }
    part
}

fn wire(points: &[Pt]) -> Part {
    Part::new(
        vec![Primitive::new(PrimitiveKind::Wire, points.to_vec())],
        None,
    )
}

fn lone_pin(at: Pt) -> Part {
    Part::new(vec![pin(1, "", at, false)], None)
}

/// U1, with each pin of `wired` wired to a pin of its own 60 mm to the left:
/// the drawing, U1's id and those pins' parts.
fn wired(definition: &Part, wired: &[i32]) -> (Drawing, Uuid, HashMap<i32, Uuid>) {
    let u1 = placed(definition, pt(200.0, 200.0));
    let id = u1.id;
    let mut far = HashMap::new();
    let mut page = Page::new("1");
    for item in &u1.items {
        if wired.contains(&item.number) {
            let at = end(item);
            let there = lone_pin(at - pt(60.0, 0.0));
            far.insert(item.number, there.id);
            page.parts.push(wire(&[at, at - pt(60.0, 0.0)]));
            page.parts.push(there);
        }
    }
    page.parts.push(u1);
    let drawing = Drawing {
        pages: vec![page],
        ..Drawing::default()
    };
    (drawing, id, far)
}

fn part(drawing: &Drawing, id: Uuid) -> &Part {
    let mut parts = drawing.pages.iter().flat_map(|p| &p.parts);
    parts.find(|p| p.id == id).unwrap()
}

/// The name of the pin of part `id` that `other`'s pin is joined to.
fn joined_to(drawing: &Drawing, id: Uuid, other: Uuid) -> Vec<String> {
    let netlist = Netlist::new(drawing);
    let r = ItemRef {
        part: other,
        item: 0,
    };
    let net = &netlist.nets[netlist.net_of[&r]];
    let own = net.pins.iter().filter(|p| p.part == id);
    own.map(|p| part(drawing, id).items[p.item].text.clone())
        .collect()
}

fn library(name: &str) -> Part {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Library");
    crate::document::load_part(root.join(name)).unwrap()
}

#[test]
fn a_xiao_for_a_newer_one_keeps_its_swap_sets_and_wires() {
    let old = library("Boards/Seeed XIAO/XIAO-nRF54L15-SMD.ecadpart");
    let new = library("Boards/Seeed XIAO/XIAO-nRF54LM20A-SMD.ecadpart");
    // D0, D1, D11, D12 and SAMD11_RST: 17 and 18 are 15 and 16 on the new one.
    let (mut drawing, id, far) = wired(&old, &[1, 2, 17, 18]);
    let u1 = drawing.pages[0]
        .parts
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    let sets = vec![vec![1, 2, 17], vec![18, 19], vec![27]];
    u1.info.as_mut().unwrap().swaps = sets;
    u1.items
        .iter_mut()
        .find(|i| i.number == 21)
        .unwrap()
        .no_connect = Some(true);

    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!((done.moved, done.labelled), (0, false));
    assert_eq!(done.by_number, []);
    let lost: Vec<_> = done
        .lost
        .iter()
        .map(|l| (l.pin.as_str(), l.wired))
        .collect();
    assert_eq!(lost, [("27 SAMD11_RST", false)]);

    let u1 = part(&drawing, id);
    let info = u1.info.as_ref().unwrap();
    assert_eq!(info.swaps, [vec![1, 2, 15], vec![16, 17]]);
    assert_eq!(info.reference(), "U1");
    assert_eq!(info.footprint, "XIAO-nRF54LM20A-SMD");
    assert_eq!(u1.link.as_ref().unwrap().path, "New.ecadpart");
    let open: Vec<_> = u1
        .items
        .iter()
        .filter(|i| i.no_connect == Some(true))
        .collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].text, "D15");
    for (n, name) in [(1, "D0"), (2, "D1"), (17, "D11"), (18, "D12")] {
        assert_eq!(joined_to(&drawing, id, far[&n]), [name]);
    }
}

#[test]
fn wires_follow_pins_in_another_order() {
    let old = chip("U", "OLD", &[(1, "A"), (2, "B"), (3, "C"), (4, "D")]);
    let new = chip(
        "U",
        "NEW",
        &[(1, "D"), (2, "X"), (3, "B"), (4, "A"), (5, "C")],
    );
    let (mut drawing, id, far) = wired(&old, &[1, 2, 3, 4]);
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!((done.pins, done.matched, done.lost.len()), (4, 4, 0));
    assert!(done.moved >= 2);
    for (n, name) in [(1, "A"), (2, "B"), (3, "C"), (4, "D")] {
        assert_eq!(joined_to(&drawing, id, far[&n]), [name]);
    }
}

#[test]
fn the_symbol_goes_where_the_fewest_wires_move() {
    let old = chip("U", "OLD", &[(1, "A"), (2, "B"), (3, "C")]);
    let new = chip(
        "U",
        "NEW",
        &[(1, "X"), (2, "Y"), (3, "A"), (4, "B"), (5, "C")],
    );
    let (mut drawing, id, _) = wired(&old, &[1, 2, 3]);
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!(done.moved, 0);
    let link = part(&drawing, id).link.clone().unwrap();
    assert_eq!(link.offset, pt(200.0, 220.0));
}

#[test]
fn a_pins_own_label_goes_along() {
    let old = chip("U", "OLD", &[(1, "A"), (2, "GND")]);
    // GND on the other side of the new one.
    let mut new = chip("U", "NEW", &[(1, "A"), (2, "B")]);
    new.items.push(pin(3, "GND", pt(80.0, -10.0), false));
    let (mut drawing, id, far) = wired(&old, &[1]);
    let page = &mut drawing.pages[0];
    let item = part_item(page, id, 2);
    crate::pin_net::connect_pin(page, id, item, "GND", NetStyle::Ground);
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert!(!done.labelled);
    let netlist = Netlist::new(&drawing);
    let net = |n| {
        let item = part_item(&drawing.pages[0], id, n);
        let r = ItemRef { part: id, item };
        netlist
            .net_of
            .get(&r)
            .map(|&i| netlist.nets[i].name.clone())
    };
    assert_eq!(net(3).as_deref(), Some("GND"));
    assert_eq!(net(2), None);
    assert_eq!(joined_to(&drawing, id, far[&1]), ["A"]);
}

fn part_item(page: &Page, id: Uuid, number: i32) -> usize {
    let part = page.parts.iter().find(|p| p.id == id).unwrap();
    part.items
        .iter()
        .position(|i| i.number == number && is_pin(i))
        .unwrap()
}

#[test]
fn a_pin_with_no_match_is_told_of_and_let_go() {
    let old = chip("U", "OLD", &[(1, "A"), (2, "B"), (3, "C")]);
    // D is where B was, and has another number.
    let new = chip("U", "NEW", &[(1, "A"), (7, "D"), (3, "C")]);
    let (mut drawing, id, far) = wired(&old, &[1, 2, 3]);
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!(done.lost.len(), 1);
    assert!(done.lost[0].wired && done.lost[0].pin == "2 B");
    assert_eq!(joined_to(&drawing, id, far[&2]), [""; 0]);
    assert_eq!(joined_to(&drawing, id, far[&1]), ["A"]);
}

#[test]
fn a_wire_to_nothing_isnt_in_the_way() {
    let old = chip("U", "OLD", &[(1, "A"), (2, "B")]);
    let new = chip("U", "NEW", &[(1, "A"), (7, "D")]);
    let (mut drawing, id, far) = wired(&old, &[1, 2]);
    drawing.pages[0].parts.retain(|p| p.id != far[&2]);
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!(done.lost, []);
    assert_eq!(joined_to(&drawing, id, far[&1]), ["A"]);
}

#[test]
fn with_no_room_nothing_changes() {
    let old = chip("U", "OLD", &[(1, "A"), (2, "B")]);
    let new = chip("U", "NEW", &[(1, "A"), (2, "B"), (3, "C")]);
    let (mut drawing, id, _) = wired(&old, &[1, 2]);
    // Another part's pin, where C would be.
    drawing.pages[0].parts.push(lone_pin(pt(200.0, 180.0)));
    let before = drawing.clone();
    let refused = change(&mut drawing, id, "New.ecadpart", &new, INK);
    assert_eq!(refused, Err(Refused::Nets));
    assert_eq!(drawing, before);
}

#[test]
fn a_resistor_keeps_its_value_and_which_end_is_which() {
    let ends = [(1, ""), (2, "")];
    let mut old = chip("R", "R", &ends);
    old.info.as_mut().unwrap().value = "10k".into();
    let mut new = chip("R", "R", &ends);
    new.info.as_mut().unwrap().value = "1k".into();
    let (mut drawing, id, far) = wired(&old, &[1, 2]);
    // Its ends swapped on the sheet.
    let r1 = drawing.pages[0]
        .parts
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    r1.items[0].number = 2;
    r1.items[1].number = 1;
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!(done.moved, 0);
    let r1 = part(&drawing, id);
    assert_eq!(r1.info.as_ref().unwrap().value, "10k");
    assert_eq!((r1.items[0].number, r1.items[1].number), (2, 1));
    assert_eq!(joined_to(&drawing, id, far[&1]).len(), 1);
}

#[test]
fn another_kind_of_part_is_numbered_as_one() {
    let old = chip("R", "R", &[(1, ""), (2, "")]);
    let new = chip("C", "C", &[(1, ""), (2, "")]);
    let (mut drawing, id, _) = wired(&old, &[1]);
    let mut c1 = placed(&new, pt(500.0, 500.0));
    c1.info.as_mut().unwrap().index = Some(1);
    drawing.pages[0].parts.push(c1);
    let done = change(&mut drawing, id, "New.ecadpart", &new, INK).unwrap();
    assert_eq!(done.renamed.as_deref(), Some("C2"));
}

#[test]
fn names_come_first_and_supplies_arent_guessed() {
    let mut old = chip(
        "U",
        "OLD",
        &[(1, "D4/SDA"), (2, "GND"), (3, "GND"), (4, "")],
    )
    .items;
    let mut new = chip("U", "NEW", &[(1, "GND"), (2, "D4"), (3, "GND"), (4, "OUT")]).items;
    assert_eq!(
        matches(&old, &new),
        [(0, Some(1)), (1, Some(0)), (2, Some(2)), (3, Some(3))]
    );
    // No name in common: by number, but never a signal to a supply.
    for (item, name) in old.iter_mut().zip(["PA1", "PA2", "PA3", "PA4"]) {
        item.text = name.into();
        item.pin_type = Some(PinType::Bidirectional);
    }
    new[0].pin_type = Some(PinType::Ground);
    let found = matches(&old, &new);
    assert_eq!(found, [(0, None), (1, Some(1)), (2, Some(2)), (3, Some(3))]);
}

#[test]
fn units_change_together_and_need_as_many() {
    let gate = |n: i32| {
        vec![
            pin(n, "IN", pt(0.0, 0.0), true),
            pin(n + 1, "OUT", pt(60.0, 0.0), false),
        ]
    };
    let dual = |name: &str, first: i32| {
        let mut part = chip("U", name, &[]);
        part.items = gate(first);
        part.units = [first, first + 2]
            .map(|n| UnitDrawing {
                name: String::new(),
                items: gate(n),
            })
            .to_vec();
        part
    };
    let old = dual("OLD", 1);
    let group = Uuid::new_v4();
    let mut units = Vec::new();
    for number in 1..=2u8 {
        let link = LibraryLink::new("Old.ecadpart", pt(200.0 * f64::from(number), 100.0));
        let items = old.unit_items(number.into()).iter();
        let mut part = Part::new(items.map(|i| link.apply(i)).collect(), old.info.clone());
        part.link = Some(link);
        part.unit = Some(Unit {
            group,
            number,
            count: 2,
            name: String::new(),
        });
        part.info.as_mut().unwrap().swaps = vec![vec![1, 3]];
        units.push(part);
    }
    let (a, b) = (units[0].id, units[1].id);
    let mut drawing = Drawing {
        pages: vec![Page {
            parts: units,
            ..Page::new("1")
        }],
        ..Drawing::default()
    };
    let one = chip("U", "ONE", &[(1, "IN")]);
    let refused = change(&mut drawing, a, "One.ecadpart", &one, INK);
    assert_eq!(refused, Err(Refused::Units { has: 1 }));

    change(&mut drawing, a, "New.ecadpart", &dual("NEW", 5), INK).unwrap();
    for id in [a, b] {
        let unit = part(&drawing, id);
        assert_eq!(group_id(unit), group);
        let info = unit.info.as_ref().unwrap();
        assert_eq!(
            (info.name.as_str(), &info.swaps),
            ("NEW", &vec![vec![5, 7]])
        );
    }
    assert_eq!(part(&drawing, b).items[0].number, 7);
}
