//! Live values (S9): DC voltages and currents of simple circuits.

use ecad_core::dc::{solve, Values};
use ecad_core::{Drawing, Netlist, Page, Part, PartField, PartInfo, Primitive, PrimitiveKind, Pt};

/// A part at `x`: its pins (number, name) 20 apart down from y = 0, each
/// wired a little to the left to a label naming its net.
fn part(x: f64, prefix: &str, index: i32, value: &str, pins: &[(i32, &str, &str)]) -> Vec<Part> {
    let mut items = Vec::new();
    let mut out = Vec::new();
    for (i, (number, name, net)) in pins.iter().enumerate() {
        let at = Pt::new(x, i as f64 * 20.0);
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![at]);
        pin.number = *number;
        pin.text = name.to_string();
        pin.radius = 5.0;
        items.push(pin);
        let end = Pt::new(x - 8.0, at.y);
        out.push(Part::new(
            vec![Primitive::new(PrimitiveKind::Wire, vec![at, end])],
            None,
        ));
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![end]);
        label.text = net.to_string();
        out.push(Part::new(vec![label], None));
    }
    let info = PartInfo {
        prefix: prefix.into(),
        index: Some(index),
        value: value.into(),
        ..PartInfo::default()
    };
    out.push(Part::new(items, Some(info)));
    out
}

fn resistor(x: f64, index: i32, value: &str, a: &str, b: &str) -> Vec<Part> {
    part(x, "R", index, value, &[(1, "", a), (2, "", b)])
}

fn solved(parts: Vec<Vec<Part>>) -> (Drawing, Netlist, Values) {
    let drawing = Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts: parts.into_iter().flatten().collect(),
            ..Page::default()
        }],
        ..Drawing::default()
    };
    let netlist = Netlist::new(&drawing);
    let values = solve(&drawing, &netlist);
    (drawing, netlist, values)
}

fn volts(netlist: &Netlist, values: &Values, name: &str) -> Option<f64> {
    let net = netlist.nets.iter().position(|n| n.name == name)?;
    values.volts.get(&net).copied()
}

fn amps(drawing: &Drawing, values: &Values, reference: &str) -> f64 {
    let part = drawing.pages[0]
        .parts
        .iter()
        .find(|p| p.info.as_ref().is_some_and(|i| i.reference() == reference))
        .unwrap();
    values.amps[&part.id]
}

fn near(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} isn't {b} (± {within})");
}

#[test]
fn a_divider_halves_its_supply() {
    let (d, n, v) = solved(vec![
        resistor(0.0, 1, "10k", "+5V", "MID"),
        resistor(100.0, 2, "10k", "MID", "GND"),
    ]);
    near(volts(&n, &v, "MID").unwrap(), 2.5, 1e-6);
    near(volts(&n, &v, "+5V").unwrap(), 5.0, 0.0);
    near(amps(&d, &v, "R1"), 0.25e-3, 1e-9);
    assert!(!v.unsettled);
}

#[test]
fn an_led_and_its_resistor() {
    let (d, n, v) = solved(vec![
        resistor(0.0, 1, "330", "+5V", "A"),
        part(100.0, "D", 1, "LED red", &[(1, "K", "GND"), (2, "A", "A")]),
    ]);
    // (5 - 2) / 330.
    near(amps(&d, &v, "R1"), 3.0 / 330.0, 0.05e-3);
    near(amps(&d, &v, "D1"), 3.0 / 330.0, 0.05e-3);
    near(volts(&n, &v, "A").unwrap(), 2.0, 0.01);
}

#[test]
fn a_diode_backwards_carries_nothing() {
    let (d, n, v) = solved(vec![
        resistor(0.0, 1, "1k", "+5V", "A"),
        part(100.0, "D", 1, "1N4148", &[(1, "K", "A"), (2, "A", "GND")]),
    ]);
    near(amps(&d, &v, "D1"), 0.0, 1e-9);
    near(volts(&n, &v, "A").unwrap(), 5.0, 1e-3);
}

#[test]
fn a_transistor_switch_saturates() {
    // 10k into the base from 5V, 1k collector load to 5V.
    let (d, n, v) = solved(vec![
        resistor(0.0, 1, "10k", "+5V", "BASE"),
        resistor(100.0, 2, "1k", "+5V", "OUT"),
        part(
            200.0,
            "Q",
            1,
            "MMBT3904",
            &[(1, "B", "BASE"), (2, "E", "GND"), (3, "C", "OUT")],
        ),
    ]);
    near(volts(&n, &v, "BASE").unwrap(), 0.65, 0.01);
    near(volts(&n, &v, "OUT").unwrap(), 0.2, 0.01);
    near(amps(&d, &v, "Q1"), 4.8e-3, 0.05e-3);
}

#[test]
fn a_transistor_with_little_base_current_is_active() {
    // Ib = (5 - 0.65) / 1M ≈ 4.35 µA, Ic = 100 × that = 0.435 mA, across
    // 1k: 0.435 V dropped.
    let (d, n, v) = solved(vec![
        resistor(0.0, 1, "1M", "+5V", "BASE"),
        resistor(100.0, 2, "1k", "+5V", "OUT"),
        part(
            200.0,
            "Q",
            1,
            "NPN",
            &[(1, "B", "BASE"), (2, "E", "GND"), (3, "C", "OUT")],
        ),
    ]);
    near(amps(&d, &v, "Q1"), 0.435e-3, 0.005e-3);
    near(volts(&n, &v, "OUT").unwrap(), 5.0 - 0.435, 0.01);
}

#[test]
fn a_pnp_high_side_switch() {
    // Emitter at 5V, base pulled to ground through 10k, load 1k to ground.
    let (d, n, v) = solved(vec![
        resistor(0.0, 1, "10k", "BASE", "GND"),
        resistor(100.0, 2, "1k", "OUT", "GND"),
        part(
            200.0,
            "Q",
            1,
            "BC857 PNP",
            &[(1, "B", "BASE"), (2, "E", "+5V"), (3, "C", "OUT")],
        ),
    ]);
    near(volts(&n, &v, "BASE").unwrap(), 4.35, 0.01);
    near(volts(&n, &v, "OUT").unwrap(), 4.8, 0.01);
    near(amps(&d, &v, "Q1"), 4.8e-3, 0.05e-3);
}

#[test]
fn a_net_joined_only_by_a_capacitor_has_no_voltage() {
    let (_, n, v) = solved(vec![
        part(0.0, "C", 1, "100n", &[(1, "", "+5V"), (2, "", "FLOAT")]),
        resistor(100.0, 1, "10k", "+5V", "GND"),
    ]);
    assert_eq!(volts(&n, &v, "FLOAT"), None);
}

#[test]
fn a_forward_voltage_field_is_followed() {
    let mut led = part(100.0, "D", 1, "LED", &[(1, "K", "GND"), (2, "A", "A")]);
    led.last_mut()
        .unwrap()
        .info
        .as_mut()
        .unwrap()
        .fields
        .push(PartField {
            name: "Vf".into(),
            value: "3.0V".into(),
        });
    let (d, _, v) = solved(vec![resistor(0.0, 1, "100", "+5V", "A"), led]);
    near(amps(&d, &v, "D1"), 0.02, 0.0005);
}
