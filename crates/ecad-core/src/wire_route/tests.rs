use super::*;
use crate::geometry::Geometry;
use crate::model::{Part, Primitive};

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

fn page(parts: Vec<Part>) -> Page {
    Page {
        name: "1".into(),
        parts,
        ..Page::default()
    }
}

/// A part with a rectangular body from `a` to `b`.
fn body(a: Pt, b: Pt) -> Part {
    Part::new(
        vec![Primitive::new(PrimitiveKind::Rectangle, vec![a, b])],
        None,
    )
}

/// A part with a pin ending at `end` running up 20 to a body above it.
fn pin_up(end: Pt) -> Part {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![end]);
    pin.radius = 20.0;
    pin.angle = std::f64::consts::FRAC_PI_2;
    let top = end + pt(0.0, 20.0);
    let rect = Primitive::new(
        PrimitiveKind::Rectangle,
        vec![top + pt(-10.0, 0.0), top + pt(10.0, 20.0)],
    );
    Part::new(vec![pin, rect], None)
}

fn wire(points: Vec<Pt>) -> Part {
    Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
}

/// Whether the wire through `corners` comes within a hair of `p`.
fn touches(corners: &[Pt], p: Pt) -> bool {
    corners
        .windows(2)
        .any(|w| Geometry::distance_to_segment(p, w[0], w[1]) < 0.01)
}

#[test]
fn a_clear_run_is_straight() {
    let way = lay(&page(Vec::new()), pt(0.0, 0.0), pt(50.0, 0.0), &[]);
    assert_eq!(way, Some(vec![pt(0.0, 0.0), pt(50.0, 0.0)]));
}

#[test]
fn across_and_up_takes_one_corner() {
    let way = lay(&page(Vec::new()), pt(0.0, 0.0), pt(50.0, 30.0), &[]).unwrap();
    assert_eq!(way.len(), 3, "{way:?}");
    assert_eq!((way[0], way[2]), (pt(0.0, 0.0), pt(50.0, 30.0)));
}

#[test]
fn it_goes_round_a_part() {
    let p = page(vec![body(pt(20.0, -10.0), pt(30.0, 10.0))]);
    let way = lay(&p, pt(0.0, 0.0), pt(50.0, 0.0), &[]).unwrap();
    // Nothing of it inside the body (or on its edge).
    let mut a = way[0];
    for &b in &way[1..] {
        for i in 0..=100 {
            let q = a + (b - a) * (i as f64 / 100.0);
            let inside = q.x >= 20.0 && q.x <= 30.0 && q.y >= -10.0 && q.y <= 10.0;
            assert!(!inside, "{way:?}");
        }
        a = b;
    }
    // ...and ignoring the part, straight through.
    let id = p.parts[0].id;
    assert_eq!(
        lay(&p, pt(0.0, 0.0), pt(50.0, 0.0), &[id]).unwrap().len(),
        2
    );
}

#[test]
fn it_never_touches_another_pin() {
    let p = page(vec![pin_up(pt(30.0, 0.0))]);
    let way = lay(&p, pt(0.0, 0.0), pt(60.0, 0.0), &[]).unwrap();
    assert!(!touches(&way, pt(30.0, 0.0)), "{way:?}");
}

#[test]
fn it_crosses_a_long_wire_rather_than_go_round() {
    let p = page(vec![wire(vec![pt(30.0, -200.0), pt(30.0, 200.0)])]);
    let way = lay(&p, pt(0.0, 0.0), pt(60.0, 0.0), &[]).unwrap();
    assert_eq!(way, vec![pt(0.0, 0.0), pt(60.0, 0.0)]);
}

#[test]
fn it_never_runs_along_or_turns_on_another_wire() {
    // A wire along the straight way: the new one must leave it.
    let p = page(vec![wire(vec![pt(-50.0, 0.0), pt(100.0, 0.0)])]);
    let way = lay(&p, pt(0.0, 20.0), pt(60.0, -20.0), &[]).unwrap();
    for w in way.windows(2) {
        let mid = (w[0] + w[1]) * 0.5;
        let along = w[0].y == 0.0 && w[1].y == 0.0;
        assert!(!along, "{way:?} {mid:?}");
    }
    for corner in &way[1..way.len() - 1] {
        assert!(corner.y != 0.0, "{way:?}");
    }
}

#[test]
fn no_way_into_a_closed_box() {
    let p = page(vec![body(pt(40.0, -20.0), pt(80.0, 20.0))]);
    assert!(lay(&p, pt(0.0, 0.0), pt(60.0, 0.0), &[]).is_none());
}
