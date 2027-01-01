//! Variants on a real drawing: R1 (10k), R2 (10k) and C1, each placed on
//! the board. A "Lite" variant leaves C1 off and gives R2 4k7: the BOM and
//! the assembly files follow it while it's chosen, and the design as drawn
//! when none is.

use std::collections::HashMap;

use ecad_core::bom::Bom;
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::gerber::manufacturing;
use ecad_core::model::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Size};
use ecad_core::variants;
use ecad_core::{Board, BoardPlacement, Pt};
use uuid::Uuid;

fn part(prefix: &str, index: i32, value: &str, at: Pt) -> Part {
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
    pin.number = 1;
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        value: value.into(),
        footprint: "ONE".into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin], Some(info))
}

/// The drawing and its footprints, and C1's and R2's ids.
fn drawing() -> (Drawing, HashMap<String, Footprint>, Uuid, Uuid) {
    let r1 = part("R", 1, "10k", Pt::new(0.0, 0.0));
    let r2 = part("R", 2, "10k", Pt::new(20.0, 0.0));
    let c1 = part("C", 1, "100n", Pt::new(40.0, 0.0));
    let (c1_id, r2_id) = (c1.id, r2.id);
    let placement = |part: &Part, x: f64| BoardPlacement {
        id: Uuid::new_v4(),
        part: part.id,
        footprint: "ONE".into(),
        offset: Pt::new(x, 10.0),
        ..BoardPlacement::default()
    };
    let placements = vec![
        placement(&r1, 5.0),
        placement(&r2, 10.0),
        placement(&c1, 15.0),
    ];
    let mut drawing = Drawing::new_drawing();
    drawing.pages[0].parts = vec![r1, r2, c1];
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
    let one = Footprint {
        name: "ONE".into(),
        pads: vec![Pad {
            number: 1,
            center: Pt::ORIGIN,
            size: Size::new(1.0, 1.0),
            ..Pad::default()
        }],
        ..Footprint::default()
    };
    (drawing, HashMap::from([("ONE".into(), one)]), c1_id, r2_id)
}

fn bom(drawing: &Drawing) -> Vec<(String, String)> {
    Bom::rows(drawing)
        .into_iter()
        .map(|r| (r.references.join(" "), r.value))
        .collect()
}

fn file(drawing: &Drawing, footprints: &HashMap<String, Footprint>, end: &str) -> String {
    manufacturing(drawing, footprints, "t")
        .unwrap()
        .files
        .into_iter()
        .find(|(n, _)| n.ends_with(end))
        .map(|(_, text)| text)
        .unwrap()
}

/// With "Lite" made and chosen: C1 off, R2 4k7.
fn lite() -> (Drawing, HashMap<String, Footprint>, Uuid, Uuid) {
    let (mut drawing, footprints, c1, r2) = drawing();
    let name = variants::add(&mut drawing);
    assert!(variants::rename(&mut drawing, &name, "Lite"));
    assert_eq!(drawing.variant.as_deref(), Some("Lite"));
    assert!(variants::set_fitted(&mut drawing, c1, false));
    assert!(variants::set_value(&mut drawing, r2, "4k7"));
    (drawing, footprints, c1, r2)
}

#[test]
fn the_bom_follows_the_variant_chosen() {
    let (mut drawing, _, c1, _) = lite();
    assert_eq!(
        bom(&drawing),
        [("R1".into(), "10k".into()), ("R2".into(), "4k7".into())]
    );
    assert_eq!(
        variants::unfitted(&drawing),
        std::collections::HashSet::from([c1])
    );
    // The design as drawn.
    assert!(variants::choose(&mut drawing, None));
    assert_eq!(
        bom(&drawing),
        [("C1".into(), "100n".into()), ("R1 R2".into(), "10k".into())]
    );
    assert!(variants::unfitted(&drawing).is_empty());
    assert!(variants::values(&drawing).is_empty());
}

#[test]
fn the_assembly_files_leave_out_what_isnt_fitted() {
    let (mut drawing, footprints, _, _) = lite();
    let positions = file(&drawing, &footprints, "positions.csv");
    assert!(!positions.contains("C1"), "{positions}");
    assert!(positions.contains("R1") && positions.contains("R2"));
    let assembly_bom = file(&drawing, &footprints, "bom.csv");
    assert!(!assembly_bom.contains("C1"), "{assembly_bom}");
    assert!(assembly_bom.contains("4k7"), "{assembly_bom}");
    variants::choose(&mut drawing, None);
    let positions = file(&drawing, &footprints, "positions.csv");
    assert!(positions.contains("C1"));
}

#[test]
fn a_variant_only_keeps_what_it_changes() {
    let (mut drawing, _, c1, r2) = lite();
    // Its own value again, or fitted again, is no change.
    assert!(variants::set_value(&mut drawing, r2, "10k"));
    assert!(variants::set_fitted(&mut drawing, c1, true));
    assert!(drawing.variants[0].parts.is_empty());
    assert!(!variants::set_fitted(&mut drawing, c1, true));
    // Nothing to change with no variant chosen.
    variants::choose(&mut drawing, None);
    assert!(!variants::set_fitted(&mut drawing, c1, false));
    // Gone, and not chosen.
    variants::choose(&mut drawing, Some("Lite"));
    assert!(variants::remove(&mut drawing, "Lite"));
    assert!(drawing.variant.is_none() && drawing.variants.is_empty());
}
