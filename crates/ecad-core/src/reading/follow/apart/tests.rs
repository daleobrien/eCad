use std::collections::HashSet;

use super::*;
use crate::follow::Follow;
use crate::model::{Drawing, RGBA};

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

/// A part with pins ending at `ends`, facing right.
fn part(ends: &[Pt]) -> Part {
    let pin = |p: &Pt| {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![*p]);
        pin.radius = 10.0;
        pin.angle = std::f64::consts::PI;
        pin
    };
    Part::new(ends.iter().map(pin).collect(), None)
}

fn wire(points: Vec<Pt>) -> Part {
    Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
}

fn label(name: &str, at: Pt) -> Part {
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![at]);
    label.text = name.into();
    Part::new(vec![label], None)
}

/// J1 of the sample drawing (first), its pins wired to +3V and GND, with
/// `more` on the page.
fn j1(more: Vec<Part>) -> Page {
    let mut page = Page::new("1");
    page.parts = vec![
        part(&[pt(70.0, 150.0), pt(70.0, 140.0)]),
        wire(vec![pt(70.0, 150.0), pt(80.0, 150.0), pt(80.0, 155.0)]),
        label("+3V", pt(80.0, 155.0)),
        wire(vec![pt(70.0, 140.0), pt(80.0, 140.0), pt(80.0, 135.0)]),
        label("GND", pt(80.0, 135.0)),
    ];
    page.parts.extend(more);
    page
}

/// Drag the page's first part by `d` and drop it.
fn drag(page: &mut Page, d: Pt) {
    let selection = HashSet::from([page.parts[0].id]);
    let mut follow = Follow::begin(page, &selection);
    follow.move_by(page, &selection, d, 0.5, RGBA::INK);
    follow.finish(page, &selection, 2.0, 0.5, RGBA::INK);
}

/// The nets' names, each with how many pins it has.
fn nets(page: &Page) -> Vec<(String, usize)> {
    let drawing = Drawing {
        pages: vec![page.clone()],
        ..Drawing::default()
    };
    let mut nets: Vec<(String, usize)> = Netlist::new(&drawing)
        .nets
        .into_iter()
        .map(|net| (net.name, net.pins.len()))
        .collect();
    nets.sort();
    nets
}

fn both() -> Vec<(String, usize)> {
    vec![("+3V".into(), 1), ("GND".into(), 1)]
}

fn square(page: &Page) -> bool {
    page.parts
        .iter()
        .flat_map(|p| &p.items)
        .filter(|i| i.kind == PrimitiveKind::Wire)
        .flat_map(|i| i.points.windows(2))
        .all(|w| (w[0].x - w[1].x).abs() < TOLERANCE || (w[0].y - w[1].y).abs() < TOLERANCE)
}

#[test]
fn two_wires_following_j1_stay_apart() {
    let mut page = j1(Vec::new());
    drag(&mut page, pt(-30.0, -50.0));
    assert_eq!(nets(&page), both());
    assert_eq!(page.parts[0].items[0].points[0], pt(40.0, 100.0));
    assert!(square(&page), "{page:?}");
}

#[test]
fn j1_dropped_anywhere_keeps_its_nets() {
    // Fine steps too, which put the pins off the grid.
    for x in (-60..=60).step_by(6).chain((-50..=50).step_by(10)) {
        for y in (-60..=60).step_by(5) {
            let mut page = j1(Vec::new());
            let d = pt(f64::from(x), f64::from(y));
            drag(&mut page, d);
            let pins: Vec<Pt> = page.parts[0].items.iter().map(|i| i.points[0]).collect();
            // A pin dropped on the other net's label, or snapped to one, joins it.
            let on = |q: Pt| pins.iter().any(|p| p.distance(q) < TOLERANCE);
            if !on(pt(80.0, 155.0)) && !on(pt(80.0, 135.0)) {
                assert_eq!(nets(&page), both(), "{d:?}");
                assert!(square(&page), "{d:?} {page:?}");
            }
        }
    }
}

#[test]
fn a_following_wire_keeps_off_a_wire_that_stays() {
    // Its column, moved with J1, would run along this one.
    let other = wire(vec![pt(80.0, 60.0), pt(80.0, 120.0)]);
    let mut page = j1(vec![other, label("X", pt(80.0, 60.0))]);
    drag(&mut page, pt(0.0, -60.0));
    let mut expected = both();
    expected.push(("X".into(), 0));
    assert_eq!(nets(&page), expected);
}

#[test]
fn a_pin_dropped_on_a_connection_still_joins() {
    let other = wire(vec![pt(20.0, 155.0), pt(20.0, 250.0)]);
    let mut page = j1(vec![other, label("X", pt(20.0, 250.0))]);
    // Pin 1 lands part-way along the wire, and pin 2 clear of it.
    drag(&mut page, pt(-50.0, 10.0));
    assert_eq!(nets(&page), vec![("+3V".into(), 1), ("GND".into(), 1)]);
}

#[test]
fn a_new_wire_to_a_pulled_pin_keeps_off_other_nets() {
    // Two pins touching; the wire laid between them, once apart, would turn
    // on another net's pin.
    let mut page = Page::new("1");
    page.parts = vec![
        part(&[pt(0.0, 0.0)]),
        part(&[pt(0.0, 0.0)]),
        part(&[pt(50.0, 0.0)]),
        label("X", pt(50.0, 0.0)),
    ];
    drag(&mut page, pt(50.0, 40.0));
    assert_eq!(nets(&page), vec![("N1".into(), 2), ("X".into(), 1)]);
}

#[test]
fn a_wire_laid_another_way_keeps_what_taps_into_it() {
    // +3V's wire runs on past a tap before its label.
    let mut page = j1(Vec::new());
    page.parts[1] = wire(vec![
        pt(70.0, 150.0),
        pt(80.0, 150.0),
        pt(80.0, 180.0),
        pt(160.0, 180.0),
    ]);
    page.parts[2] = label("+3V", pt(160.0, 180.0));
    page.parts
        .push(wire(vec![pt(120.0, 180.0), pt(120.0, 220.0)]));
    page.parts.push(part(&[pt(120.0, 220.0)]));
    drag(&mut page, pt(-30.0, -50.0));
    assert_eq!(nets(&page), vec![("+3V".into(), 2), ("GND".into(), 1)]);
}

#[test]
fn with_no_way_round_the_drag_goes_back() {
    // Other pins all round where pin 1 lands, too close to pass between.
    let mut page = j1(Vec::new());
    let before = page.clone();
    let near: Vec<Part> = (0..2000)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::PI / 1000.0;
            part(&[pt(40.0 + 3.0 * a.cos(), 100.0 + 3.0 * a.sin())])
        })
        .collect();
    page.parts.extend(near);
    drag(&mut page, pt(-30.0, -50.0));
    assert_eq!(page.parts[0], before.parts[0]);
}
