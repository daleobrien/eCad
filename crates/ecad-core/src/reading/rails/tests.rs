use super::*;
use crate::geometry::Pt;
use crate::model::{Page, Part, PartField, PartInfo, PinType, Primitive, PrimitiveKind};

#[test]
fn voltages_are_read_from_names() {
    assert_eq!(voltage_in_name("+3V3"), Some(3.3));
    assert_eq!(voltage_in_name("5V"), Some(5.0));
    assert_eq!(voltage_in_name("VCC_1V8"), Some(1.8));
    assert_eq!(voltage_in_name("+12V"), Some(12.0));
    assert_eq!(voltage_in_name("+2.5V"), Some(2.5));
    assert_eq!(voltage_in_name("VCC"), None);
    assert_eq!(voltage_in_name("SDA"), None);
}

/// A pin: where it is, its name and type, and what it draws if it says.
type PinSpec<'a> = (Pt, &'a str, PinType, Option<f64>);

/// Part `prefix``index` with `pins` and `fields`.
fn part(prefix: &str, index: i32, pins: &[PinSpec], fields: &[(&str, &str)]) -> Part {
    let items = pins
        .iter()
        .enumerate()
        .map(|(i, &(at, name, ty, current))| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
            pin.text = name.into();
            pin.number = i as i32 + 1;
            pin.pin_type = Some(ty);
            pin.current = current;
            pin
        })
        .collect();
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        fields: fields
            .iter()
            .map(|(name, value)| PartField {
                name: (*name).into(),
                value: (*value).into(),
            })
            .collect(),
        ..PartInfo::default()
    };
    Part::new(items, Some(info))
}

/// A wire along y = `y` named `name`.
fn rail_wire(y: f64, name: &str) -> Vec<Part> {
    let wire = Primitive::new(
        PrimitiveKind::Wire,
        vec![Pt::new(0.0, y), Pt::new(200.0, y)],
    );
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(190.0, y)]);
    label.text = name.into();
    vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
}

fn at(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

/// +5V from a connector, a regulator from it to +3V3, three loads on +3V3
/// (one not saying), a capacitor, and an MCU on both rails.
fn board(mcu_pin_current: Option<f64>) -> Drawing {
    let mut parts = rail_wire(0.0, "+3V3");
    parts.extend(rail_wire(50.0, "+5V"));
    parts.extend([
        part(
            "J",
            1,
            &[(at(0.0, 50.0), "5V", PinType::Passive, None)],
            &[],
        ),
        part(
            "U",
            1,
            &[
                (at(10.0, 50.0), "VIN", PinType::Power, None),
                (at(10.0, 0.0), "VOUT", PinType::Power, None),
            ],
            &[("Output current", "300 mA"), ("Current", "5 mA")],
        ),
        part(
            "U",
            2,
            &[(at(20.0, 0.0), "VDD", PinType::Power, None)],
            &[("Current", "15 mA")],
        ),
        part(
            "U",
            3,
            &[(at(40.0, 0.0), "VCC", PinType::Power, None)],
            &[("Icc", "0.1 A")],
        ),
        part("U", 4, &[(at(60.0, 0.0), "VDD", PinType::Power, None)], &[]),
        part("C", 1, &[(at(80.0, 0.0), "", PinType::Passive, None)], &[]),
        part(
            "U",
            5,
            &[
                (at(100.0, 0.0), "VDD", PinType::Power, mcu_pin_current),
                (at(100.0, 50.0), "VBAT", PinType::Power, None),
            ],
            &[("Current", "20 mA")],
        ),
    ]);
    Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts,
            board: None,
            ..Page::default()
        }],
        ..Drawing::default()
    }
}

fn rail_named(drawing: &Drawing, name: &str) -> Rail {
    let netlist = Netlist::new(drawing);
    let index = netlist.nets.iter().position(|n| n.name == name).unwrap();
    rail(drawing, &netlist, index).unwrap()
}

fn references(parts: &[RailPart]) -> Vec<&str> {
    parts.iter().map(|p| p.reference.as_str()).collect()
}

#[test]
fn a_rail_gathers_its_source_and_loads() {
    let drawing = board(None);
    let rail = rail_named(&drawing, "+3V3");
    assert_eq!(rail.voltage, Some(3.3));
    assert!(rail.voltage_from_name);
    assert_eq!(references(&rail.sources), vec!["U1"]);
    assert_eq!(rail.limit(), Some(0.3));
    assert_eq!(references(&rail.loads), vec!["U2", "U3", "U4", "U5"]);
    // The MCU's 20 mA is shared between its two rails.
    let mcu = &rail.loads[3];
    assert!((mcu.amps.unwrap() - 0.01).abs() < 1e-12);
    assert!(mcu.estimate);
    assert!((rail.total() - 0.125).abs() < 1e-9);
    assert_eq!(rail.unknown(), 1);
    assert!(!rail.overloaded());
}

#[test]
fn a_regulator_draws_what_it_feeds() {
    let drawing = board(None);
    let rail = rail_named(&drawing, "+5V");
    assert_eq!(references(&rail.sources), vec!["J1"]);
    assert_eq!(rail.limit(), None);
    let regulator = rail.loads.iter().find(|l| l.reference == "U1").unwrap();
    // Its own 5 mA, and the +3V3 rail's 125 mA.
    assert!((regulator.amps.unwrap() - 0.13).abs() < 1e-9);
    assert_eq!(regulator.feeds, vec!["+3V3".to_string()]);
}

#[test]
fn pin_currents_replace_the_part_wide_figure() {
    let drawing = board(Some(0.018));
    let rail = rail_named(&drawing, "+3V3");
    let mcu = rail.loads.iter().find(|l| l.reference == "U5").unwrap();
    assert_eq!(mcu.amps, Some(0.018));
    assert!(!mcu.estimate);
    // Its other pin says nothing, so it draws nothing from +5V.
    let five = rail_named(&drawing, "+5V");
    let mcu = five.loads.iter().find(|l| l.reference == "U5").unwrap();
    assert_eq!(mcu.amps, Some(0.0));
}
