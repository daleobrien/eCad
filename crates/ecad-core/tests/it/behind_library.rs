//! Telling where the library has moved on from a drawing (L4): footprints
//! whose library file differs from the drawing's copy, footprints only the
//! drawing has, and copies of a library part its file would redraw.

use ecad_core::document::read_drawing;
use ecad_core::footprints::{behind, kept_copy, only_in_drawing};
use ecad_core::part_library::{copies_behind, refresh_copies};
use ecad_core::{Drawing, LabelField, LibraryLink, Part, PartInfo, Primitive, PrimitiveKind, Pt};

fn fixture(name: &str) -> Drawing {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    read_drawing(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn a_footprint_is_behind_when_the_librarys_differs_from_the_drawings_copy() {
    let drawing = fixture("drawing-v2-r22.json");
    let kept = kept_copy(&drawing, "R_0805").unwrap().clone();
    assert!(
        !behind(&drawing, "R_0805", &kept),
        "the same as the library's"
    );
    let mut newer = kept.clone();
    newer.pads[0].rotation += 90.0;
    assert!(behind(&drawing, "R_0805", &newer));
    // Case and a KiCad-style name find the drawing's copy too.
    assert!(behind(&drawing, "r_0805", &newer));
    // One the drawing doesn't keep is never behind.
    assert!(!behind(&drawing, "0603", &newer));
}

#[test]
fn footprints_only_the_drawing_has_are_named() {
    let mut drawing = fixture("drawing-v2-r22.json");
    let library = ["0603".to_string(), "r_0805".to_string()];
    assert!(only_in_drawing(&drawing, &library).is_empty());
    let mut gone = kept_copy(&drawing, "R_0805").unwrap().clone();
    gone.name = "Gone".into();
    drawing.footprints.insert("Lib:Gone".into(), gone);
    assert_eq!(only_in_drawing(&drawing, &library), ["Lib:Gone"]);
    assert_eq!(only_in_drawing(&drawing, &[]).len(), 2);
}

/// A library part: two pins and a body, with its reference label.
fn definition(body_width: f64) -> Part {
    let pin = |x: f64, number: i32| {
        let mut p = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, 0.0)]);
        p.number = number;
        p.radius = 5.0;
        p
    };
    let one = pin(0.0, 1);
    let two = pin(20.0, 2);
    let body = Primitive::new(
        PrimitiveKind::Rectangle,
        vec![Pt::new(5.0, -3.0), Pt::new(5.0 + body_width, 3.0)],
    );
    let mut reference = Primitive::new(PrimitiveKind::Text, vec![Pt::new(10.0, -6.0)]);
    reference.field = Some(LabelField::Reference);
    let info = PartInfo {
        prefix: "SW".into(),
        ..PartInfo::default()
    };
    Part::new(vec![one, two, body, reference], Some(info))
}

/// A copy of `definition` placed at `at` from library part `path`.
fn placed(definition: &Part, path: &str, at: Pt, index: i32) -> Part {
    let link = LibraryLink::new(path, at);
    let mut copy = Part::new(
        definition.items.iter().map(|i| link.apply(i)).collect(),
        definition.info.clone(),
    );
    copy.info.as_mut().unwrap().index = Some(index);
    copy.link = Some(link);
    copy.sync_labels();
    copy
}

#[test]
fn copies_the_library_part_would_redraw_are_behind() {
    let old = definition(10.0);
    let path = "Switches/SW.ecadpart";
    let mut moved_label = placed(&old, path, Pt::new(100.0, 50.0), 2);
    moved_label.items[3].points[0] += Pt::new(2.54, 0.0);
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![
        placed(&old, path, Pt::new(50.0, 50.0), 1),
        moved_label,
        placed(&old, "Other.ecadpart", Pt::ORIGIN, 3),
    ];
    // Drawn from the library as it is: none behind, a moved label or not.
    assert_eq!(copies_behind(&drawing, path, &old), 0);
    // The library part's body grew: both its copies are behind.
    let newer = definition(12.0);
    assert_eq!(copies_behind(&drawing, path, &newer), 2);
    assert_eq!(copies_behind(&drawing, "Other.ecadpart", &newer), 1);
    // Updated, they're caught up.
    refresh_copies(&mut drawing, path, &newer, uuid::Uuid::nil());
    assert_eq!(copies_behind(&drawing, path, &newer), 0);
}

#[test]
fn copies_linked_to_a_part_the_library_lacks_are_named_once() {
    let part = definition(10.0);
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![
        placed(&part, "Gone.ecadpart", Pt::ORIGIN, 1),
        placed(&part, "Gone.ecadpart", Pt::new(40.0, 0.0), 2),
        placed(&part, "Here.ecadpart", Pt::new(80.0, 0.0), 3),
    ];
    let missing = ecad_core::part_library::links_missing(&drawing, &["Here.ecadpart"]);
    assert_eq!(missing, ["Gone.ecadpart"]);
}
