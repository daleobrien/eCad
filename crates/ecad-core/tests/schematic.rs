//! Ports of the original Swift XCTest suite for the schematic core: nets, wire
//! tidying, library links, numbering, pin tables, gzip and the file format.

use std::collections::HashSet;

use uuid::Uuid;

use ecad_core::{
    gzip, number_parts, Board, CopperLayer, Drawing, LibraryLink, Netlist, Page, Part, PartInfo,
    PinLayout, PinSide, PinTable, Primitive, PrimitiveKind, Pt, TitleBlock, Track, Transform,
};

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

fn pin(x: f64, y: f64, number: i32, angle: f64) -> Primitive {
    let mut p = Primitive::new(PrimitiveKind::Pin, vec![pt(x, y)]);
    p.number = number;
    p.radius = 10.0;
    p.angle = angle;
    p
}

/// A two-pin part like a resistor: pin 1 at (x-20, y), pin 2 at (x+20, y).
fn resistor(x: f64, y: f64, prefix: &str, index: Option<i32>, footprint: &str) -> Part {
    let info = PartInfo {
        prefix: prefix.to_string(),
        index,
        footprint: footprint.to_string(),
        ..PartInfo::default()
    };
    Part::new(
        vec![
            pin(x - 20.0, y, 1, 0.0),
            pin(x + 20.0, y, 2, std::f64::consts::PI),
        ],
        Some(info),
    )
}

fn wire(points: &[Pt]) -> Part {
    Part::new(
        vec![Primitive::new(PrimitiveKind::Wire, points.to_vec())],
        None,
    )
}

fn label(name: &str, at: Pt) -> Part {
    let mut l = Primitive::new(PrimitiveKind::NetLabel, vec![at]);
    l.text = name.to_string();
    Part::new(vec![l], None)
}

fn page(parts: Vec<Part>) -> Page {
    Page {
        name: "1".into(),
        parts,
        board: None,
    }
}

// MARK: - Nets

#[test]
fn wire_joins_two_pins() {
    let r1 = resistor(0.0, 0.0, "R", Some(1), "0603");
    let r2 = resistor(100.0, 0.0, "R", Some(2), "0603");
    let drawing = Drawing {
        pages: vec![page(vec![
            r1.clone(),
            r2.clone(),
            wire(&[pt(20.0, 0.0), pt(80.0, 0.0)]),
        ])],
        ..Drawing::default()
    };
    let netlist = Netlist::new(&drawing);
    let net = netlist
        .nets
        .iter()
        .find(|n| n.pins.len() == 2)
        .expect("a net with two pins");
    let parts: HashSet<Uuid> = net.pins.iter().map(|r| r.part).collect();
    let expected: HashSet<Uuid> = [r1.id, r2.id].into_iter().collect();
    assert_eq!(parts, expected);
}

#[test]
fn crossing_wires_do_not_connect() {
    let drawing = Drawing {
        pages: vec![page(vec![
            wire(&[pt(0.0, 0.0), pt(100.0, 0.0)]),
            wire(&[pt(50.0, -50.0), pt(50.0, 50.0)]),
        ])],
        ..Drawing::default()
    };
    assert_eq!(Netlist::new(&drawing).nets.len(), 2);
}

#[test]
fn same_labels_join_across_pages() {
    let a = resistor(0.0, 0.0, "R", Some(1), "0603");
    let b = resistor(0.0, 0.0, "R", Some(2), "0603");
    let drawing = Drawing {
        pages: vec![
            Page {
                name: "1".into(),
                parts: vec![a, label("SDA", pt(20.0, 0.0))],
                board: None,
            },
            Page {
                name: "2".into(),
                parts: vec![b, label("SDA", pt(20.0, 0.0))],
                board: None,
            },
        ],
        ..Drawing::default()
    };
    let netlist = Netlist::new(&drawing);
    let sda = netlist
        .nets
        .iter()
        .find(|n| n.name == "SDA")
        .expect("SDA net");
    assert_eq!(sda.pins.len(), 2);
    assert!(sda.is_named);
}

#[test]
fn wires_end_to_end_merge() {
    let mut p = page(vec![
        wire(&[pt(0.0, 0.0), pt(50.0, 0.0)]),
        wire(&[pt(50.0, 0.0), pt(100.0, 0.0)]),
    ]);
    let _ = p.tidy_wires();
    assert_eq!(p.parts.len(), 1);
    assert_eq!(
        p.parts[0].items[0].points,
        vec![pt(0.0, 0.0), pt(100.0, 0.0)]
    );
}

// MARK: - Library links

#[test]
fn link_apply_then_unapply_is_identity() {
    let mut link = LibraryLink::new("R.ecadpart", pt(30.0, 40.0));
    link.rotate(std::f64::consts::FRAC_PI_2, pt(10.0, 10.0));
    link.mirror(5.0);
    let item = pin(-20.0, 0.0, 1, 0.0);
    let back = link.unapply(&link.apply(&item));
    assert!((back.points[0].x - item.points[0].x).abs() < 1e-9);
    assert!((back.points[0].y - item.points[0].y).abs() < 1e-9);
}

#[test]
fn moving_a_placed_part_moves_its_link() {
    let definition = resistor(0.0, 0.0, "R", None, "0603");
    let link = LibraryLink::new("R.ecadpart", pt(100.0, 100.0));
    let mut placed = Part::new(
        definition.items.iter().map(|i| link.apply(i)).collect(),
        None,
    );
    placed.link = Some(link.clone());
    placed.rotate(std::f64::consts::FRAC_PI_2, Pt::ORIGIN);
    placed.move_by(pt(10.0, 0.0));

    // Redrawing from the library with the updated link lands in the same place.
    let updated = placed.link.clone().unwrap();
    let redrawn: Vec<Primitive> = definition.items.iter().map(|i| updated.apply(i)).collect();
    for (a, b) in redrawn.iter().zip(placed.items.iter()) {
        assert!((a.points[0].x - b.points[0].x).abs() < 1e-9);
        assert!((a.points[0].y - b.points[0].y).abs() < 1e-9);
    }
}

// MARK: - Numbering

#[test]
fn new_parts_take_the_lowest_free_number() {
    let drawing = Drawing {
        pages: vec![page(vec![
            resistor(0.0, 0.0, "R", Some(1), "0603"),
            resistor(0.0, 50.0, "R", Some(3), "0603"),
        ])],
        ..Drawing::default()
    };
    let mut used = drawing.used_indices();
    let mut fresh = vec![
        resistor(0.0, 100.0, "R", None, "0603"),
        resistor(0.0, 150.0, "R", None, "0603"),
        resistor(0.0, 200.0, "C", None, "0603"),
    ];
    number_parts(&mut fresh, &mut used);
    let refs: Vec<String> = fresh
        .iter()
        .map(|p| p.info.as_ref().unwrap().reference())
        .collect();
    assert_eq!(refs, vec!["R2", "R4", "C1"]);
}

#[test]
fn parse_reference_handles_the_forms() {
    assert_eq!(
        PartInfo::parse_reference("R12"),
        Some(("R".to_string(), Some(12)))
    );
    assert_eq!(
        PartInfo::parse_reference("R?"),
        Some(("R".to_string(), None))
    );
    assert_eq!(
        PartInfo::parse_reference("R"),
        Some(("R".to_string(), None))
    );
    assert_eq!(PartInfo::parse_reference("12"), None);
}

// MARK: - Pin tables

#[test]
fn pin_table_parses_types_sides_and_swapped_columns() {
    let rows =
        PinTable::parse("Pin\tName\tType\n1\tVDD\tpower\n2\tP0.00\tio\tR\nNC,3\n4 nRESET in");
    assert_eq!(
        rows.iter().map(|r| r.number).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(rows[0].pin_type, ecad_core::PinType::Power);
    assert_eq!(rows[1].pin_type, ecad_core::PinType::Bidirectional);
    assert_eq!(rows[1].side, Some(PinSide::Right));
    assert_eq!(rows[2].name, "NC");
    assert_eq!(rows[2].pin_type, ecad_core::PinType::NoConnect);
    assert_eq!(rows[3].pin_type, ecad_core::PinType::Input);
}

#[test]
fn pin_table_part_pins_are_on_the_grid() {
    let text = (1..=13)
        .map(|n| format!("{}\tP{}", n, n))
        .collect::<Vec<_>>()
        .join("\n");
    let rows = PinTable::parse(&text);
    let part = PinTable::make_part(&rows, "X", "U", "", PinLayout::Package);
    let pins: Vec<&Primitive> = part
        .items
        .iter()
        .filter(|i| i.kind == PrimitiveKind::Pin)
        .collect();
    assert_eq!(pins.len(), 13);
    for p in pins {
        let q = p.points[0];
        assert!((q.x % 10.0).abs() < 1e-9, "pin x {} off grid", q.x);
        assert!((q.y % 10.0).abs() < 1e-9, "pin y {} off grid", q.y);
    }
}

// MARK: - Files

#[test]
fn gzip_round_trip() {
    let data = b"{\"hello\":\"eCad\"}";
    let packed = gzip::compress(data).unwrap();
    assert!(gzip::is_gzip(&packed));
    assert_eq!(gzip::unwrap(&packed).unwrap(), data);
    assert_eq!(
        gzip::unwrap(data).unwrap(),
        data,
        "plain JSON passes through"
    );
}

#[test]
fn drawing_round_trips_through_json() {
    let drawing = Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts: vec![resistor(0.0, 0.0, "R", Some(1), "0603")],
            board: Some(Board {
                tracks: vec![Track::new(
                    CopperLayer::Top,
                    0.25,
                    vec![pt(0.0, 0.0), pt(5.0, 5.0)],
                )],
                ..Board::default()
            }),
        }],
        title_block: Some(TitleBlock {
            title: "T".into(),
            revision: "A".into(),
            ..TitleBlock::default()
        }),
        ..Drawing::default()
    };
    let json = serde_json::to_vec(&drawing).unwrap();
    let decoded: Drawing = serde_json::from_slice(&json).unwrap();
    assert_eq!(decoded, drawing);
}

#[test]
fn older_drawings_still_open() {
    let json = br#"{"sheet_size":[420,297],"pages":[{"name":"Page 1","parts":[]}]}"#;
    let drawing: Drawing = serde_json::from_slice(json).unwrap();
    assert!(drawing.title_block.is_none());
    assert!(drawing.pages[0].board.is_none());
}
