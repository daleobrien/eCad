//! Each part's shape saved once (`part_store`, drawing version 3): copies
//! that look the same, turned, flipped, linked or not, share a shape in the
//! file, keep what makes each different, and come back as they were.

use std::f64::consts::{FRAC_PI_2, PI};

use ecad_core::document::{read_drawing, write_drawing, write_drawing_text};
use ecad_core::{
    gzip, Drawing, LabelField, LibraryLink, Page, Part, PartInfo, Primitive, PrimitiveKind, Pt,
    Transform, Unit,
};
use serde_json::Value;

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

/// A key switch drawn at `at`: two pins, a body, and its reference and
/// value labels.
fn switch(at: Pt, index: i32) -> Part {
    let pin = |x: f64, number: i32, angle: f64| {
        let mut p = Primitive::new(PrimitiveKind::Pin, vec![at + pt(x, 0.0)]);
        p.number = number;
        p.radius = 5.0;
        p.angle = angle;
        p.text = format!("P{number}");
        p
    };
    let one = pin(0.0, 1, PI);
    let two = pin(20.3, 2, 0.0);
    let body = Primitive::new(
        PrimitiveKind::Rectangle,
        vec![at + pt(2.54, -3.81), at + pt(17.78, 3.81)],
    );
    let mut reference = Primitive::new(PrimitiveKind::Text, vec![at + pt(10.16, -6.35)]);
    reference.field = Some(LabelField::Reference);
    let mut value = Primitive::new(PrimitiveKind::Text, vec![at + pt(10.16, 6.35)]);
    value.field = Some(LabelField::Value);
    let info = PartInfo {
        prefix: "SW".into(),
        index: Some(index),
        value: "PG1350".into(),
        footprint: "Kailh_socket".into(),
        ..PartInfo::default()
    };
    let mut part = Part::new(vec![one, two, body, reference, value], Some(info));
    part.sync_labels();
    part
}

fn drawing(parts: Vec<Part>) -> Drawing {
    let mut drawing = Drawing::new_drawing();
    drawing.pages = vec![Page {
        parts,
        ..Page::new("Sheet 1")
    }];
    drawing
}

/// The saved body.
fn body(drawing: &Drawing) -> Value {
    let saved: Value =
        serde_json::from_slice(&gzip::unwrap(&write_drawing(drawing).unwrap()).unwrap()).unwrap();
    saved["body"].clone()
}

/// Whether two JSON values agree, numbers to within 1e-9.
fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-9
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| near(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| near(v, w)))
        }
        _ => a == b,
    }
}

/// Saved and read back, the drawing is the same, points to within 1e-9.
fn comes_back(drawing: &Drawing) -> Drawing {
    let back = read_drawing(&write_drawing(drawing).unwrap()).unwrap();
    let (a, b) = (
        serde_json::to_value(drawing).unwrap(),
        serde_json::to_value(&back).unwrap(),
    );
    assert!(near(&a, &b), "came back different");
    back
}

#[test]
fn identical_copies_at_different_places_share_one_shape() {
    let d = drawing(vec![
        switch(pt(10.0, 10.0), 1),
        switch(pt(29.05, 10.0), 2),
        switch(pt(48.1, 29.05), 3),
    ]);
    let saved = body(&d);
    assert_eq!(saved["shapes"].as_object().unwrap().len(), 1);
    for part in saved["pages"][0]["parts"].as_array().unwrap() {
        assert!(part.get("items").is_none(), "{part}");
        assert!(part.get("shape").is_some());
        // Each has its own reference, worked out from its details.
        assert!(part.get("changed").is_none(), "{part}");
    }
    let back = comes_back(&d);
    let references: Vec<String> = back.pages[0]
        .parts
        .iter()
        .map(|p| p.items[3].text.clone())
        .collect();
    assert_eq!(references, ["SW1", "SW2", "SW3"]);
}

#[test]
fn turned_and_flipped_copies_share_the_shape_too() {
    let mut turned = switch(pt(60.0, 60.0), 2);
    turned.rotate(FRAC_PI_2, pt(60.0, 60.0));
    let mut flipped = switch(pt(120.0, 40.0), 3);
    flipped.mirror(130.0);
    let mut both = switch(pt(10.0, 90.0), 4);
    both.rotate(-FRAC_PI_2, pt(0.0, 0.0));
    both.mirror(0.0);
    let d = drawing(vec![switch(pt(10.0, 10.0), 1), turned, flipped, both]);
    let saved = body(&d);
    assert_eq!(saved["shapes"].as_object().unwrap().len(), 1);
    let parts = saved["pages"][0]["parts"].as_array().unwrap();
    assert!(parts.iter().all(|p| p.get("items").is_none()));
    let turns: Vec<(f64, bool)> = parts.iter().map(turn_of).collect();
    // Each has its own turn, in whole quarter turns, and flip against the
    // shared shape.
    assert_eq!(turns.len(), 4);
    for (degrees, _) in &turns {
        assert_eq!(degrees % 90.0, 0.0, "{turns:?}");
    }
    let mut distinct: Vec<String> = turns.iter().map(|t| format!("{t:?}")).collect();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 4, "{turns:?}");
    comes_back(&d);
}

/// A saved copy's turn in degrees, and whether it's flipped.
fn turn_of(part: &Value) -> (f64, bool) {
    let shape = &part["shape"];
    (
        shape.get("rotation").and_then(Value::as_f64).unwrap_or(0.0),
        shape
            .get("mirrored")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    )
}

#[test]
fn copies_turned_to_any_angle_share_the_shape_with_their_turn_in_degrees() {
    let mut thirty = switch(pt(60.0, 60.0), 2);
    thirty.rotate(30f64.to_radians(), pt(60.0, 60.0));
    let mut odd = switch(pt(120.0, 40.0), 3);
    odd.rotate(-47.5f64.to_radians(), pt(100.0, 10.0));
    odd.mirror(90.0);
    let d = drawing(vec![switch(pt(10.0, 10.0), 1), thirty, odd]);
    let saved = body(&d);
    assert_eq!(saved["shapes"].as_object().unwrap().len(), 1);
    let parts = saved["pages"][0]["parts"].as_array().unwrap();
    assert!(parts.iter().all(|p| p.get("items").is_none()), "{parts:?}");
    let (a, _) = turn_of(&parts[0]);
    let (b, _) = turn_of(&parts[1]);
    let (c, _) = turn_of(&parts[2]);
    // The second is turned 30 degrees from the first. The third was
    // flipped and turned 47.5 degrees; a switch is the same flipped, so it
    // may be saved as only turned.
    let apart = (b - a).rem_euclid(360.0);
    assert!((apart - 30.0).abs() < 1e-9, "{a} {b}");
    assert!((c - a).rem_euclid(90.0) != 0.0, "{c}");
    comes_back(&d);
}

#[test]
fn what_makes_a_copy_different_is_kept_with_it() {
    let link = LibraryLink::new("Switches/PG1350.ecadpart", pt(10.0, 10.0));
    let unit = |number| Unit {
        group: uuid::Uuid::nil(),
        number,
        count: 1,
        name: String::new(),
    };
    let mut plain = switch(pt(10.0, 10.0), 1);
    plain.link = Some(link.clone());
    plain.unit = Some(unit(1));
    let mut edited = switch(pt(40.0, 10.0), 2);
    edited.link = Some(link);
    // Its reference label moved, pin 2 marked not connected, and its pins
    // traded (a swap): pin 1's place now holds number 2.
    edited.items[3].points[0] += pt(1.27, -2.54);
    edited.items[1].no_connect = Some(true);
    edited.items[0].number = 2;
    edited.items[1].number = 1;
    edited.rotate(FRAC_PI_2, pt(40.0, 10.0));
    edited.mirror(40.0);
    let d = drawing(vec![plain, edited]);
    let saved = body(&d);
    let parts = saved["pages"][0]["parts"].as_array().unwrap();
    let changed: Vec<u64> = parts[1]["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c[0].as_u64().unwrap())
        .collect();
    // The pins (swapped, one marked) and the moved label are its own; its
    // body comes from the shape. (A label whose angle comes out a whole
    // turn apart is kept as it was, too.)
    assert!(changed.starts_with(&[0, 1, 3]), "{changed:?}");
    assert!(!changed.contains(&2), "{changed:?}");
    // The link and unit stay on the part; the shape names where it's from.
    assert!(parts[0].get("link").is_some() && parts[0].get("unit").is_some());
    let shape = saved["shapes"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap();
    assert_eq!(shape["from"], "Switches/PG1350.ecadpart");
    let back = comes_back(&d);
    assert_eq!(back.pages[0].parts[1].items[1].no_connect, Some(true));
}

#[test]
fn a_copy_edited_past_its_shape_and_a_lone_part_are_saved_whole() {
    let mut edited = switch(pt(40.0, 10.0), 2);
    edited.items.push(Primitive::new(
        PrimitiveKind::Line,
        vec![pt(40.0, 0.0), pt(50.0, 0.0)],
    ));
    let d = drawing(vec![switch(pt(10.0, 10.0), 1), edited]);
    let saved = body(&d);
    assert!(
        saved.get("shapes").is_none(),
        "only one copy left to share it"
    );
    let parts = saved["pages"][0]["parts"].as_array().unwrap();
    assert!(parts
        .iter()
        .all(|p| p.get("items").is_some() && p.get("shape").is_none()));
    comes_back(&d);
}

#[test]
fn parts_of_groups_and_blocks_share_shapes_as_well() {
    let mut group = Part::new(Vec::new(), None);
    group.grouped_from = vec![switch(pt(10.0, 10.0), 1), switch(pt(30.0, 10.0), 2)];
    let mut d = drawing(vec![group]);
    d.blocks = vec![ecad_core::model::Block {
        id: uuid::Uuid::new_v4(),
        name: "Keys".into(),
        parts: vec![switch(pt(0.0, 50.0), 3)],
        layout: None,
        settings: Vec::new(),
        chosen: Default::default(),
        folded: Default::default(),
        extra: Default::default(),
    }];
    let saved = body(&d);
    assert_eq!(saved["shapes"].as_object().unwrap().len(), 1);
    assert!(saved["pages"][0]["parts"][0]["grouped_from"][1]
        .get("shape")
        .is_some());
    assert!(saved["blocks"][0]["parts"][0].get("shape").is_some());
    comes_back(&d);
}

#[test]
fn saving_again_gives_the_same_bytes() {
    let mut turned = switch(pt(60.3, 60.7), 2);
    turned.rotate(FRAC_PI_2, pt(60.3, 60.7));
    let d = drawing(vec![
        switch(pt(10.1, 10.2), 1),
        turned,
        switch(pt(0.3, 0.7), 3),
    ]);
    let once = write_drawing_text(&d).unwrap();
    assert_eq!(write_drawing_text(&d).unwrap(), once);
    // Read back and saved, then again: the same text each time.
    let again = write_drawing_text(&read_drawing(&once).unwrap()).unwrap();
    let thrice = write_drawing_text(&read_drawing(&again).unwrap()).unwrap();
    assert_eq!(again, thrice);
}

#[test]
fn a_copy_whose_shape_is_missing_is_refused_by_name() {
    let d = drawing(vec![switch(pt(10.0, 10.0), 1), switch(pt(30.0, 10.0), 2)]);
    let mut saved: Value =
        serde_json::from_slice(&gzip::unwrap(&write_drawing(&d).unwrap()).unwrap()).unwrap();
    saved["body"].as_object_mut().unwrap().remove("shapes");
    let error = read_drawing(&serde_json::to_vec(&saved).unwrap())
        .unwrap_err()
        .to_string();
    let id = d.pages[0].parts[0].id.to_string();
    assert!(error.contains(&id), "{error}");
}
