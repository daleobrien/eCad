//! Calculators on parts (S9): dividers, RC filters, LED resistors.

use ecad_core::calc::{calculators, Calc};
use ecad_core::dc::solve;
use ecad_core::{Drawing, Netlist, Page, Part, PartInfo, Primitive, PrimitiveKind, Pt};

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

fn capacitor(x: f64, index: i32, value: &str, a: &str, b: &str) -> Vec<Part> {
    part(x, "C", index, value, &[(1, "", a), (2, "", b)])
}

fn calcs(parts: Vec<Vec<Part>>) -> Vec<Calc> {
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
    calculators(&drawing, &netlist, &values)
}

fn titled<'a>(calcs: &'a [Calc], title: &str) -> &'a Calc {
    calcs
        .iter()
        .find(|c| c.title == title)
        .unwrap_or_else(|| panic!("no {title} in {calcs:?}"))
}

#[test]
fn a_divider_gives_its_ratio_and_output() {
    let c = calcs(vec![
        resistor(0.0, 1, "30k", "+12V", "MID"),
        resistor(100.0, 2, "10k", "MID", "GND"),
    ]);
    let d = titled(&c, "Divider R1, R2");
    assert_eq!(
        d.lines,
        [
            "Ratio 0.250: R2 / (R1 + R2)",
            "12.00 V in, 3.00 V out (unloaded)",
            "Source resistance 7.5 kΩ",
        ]
    );
    assert_eq!(d.parts.len(), 2);
}

#[test]
fn a_divider_with_a_capacitor_says_its_cut_off() {
    let c = calcs(vec![
        resistor(0.0, 1, "10k", "+5V", "MID"),
        resistor(100.0, 2, "10k", "MID", "GND"),
        capacitor(200.0, 1, "100n", "MID", "GND"),
    ]);
    let d = titled(&c, "Divider R1, R2");
    // 1 / (2π · 5k · 100n) ≈ 318.3 Hz.
    assert_eq!(d.lines.last().unwrap(), "With C1: cut-off 318.31 Hz");
    assert_eq!(d.parts.len(), 3);
}

#[test]
fn an_rc_low_pass_gives_its_cut_off() {
    let c = calcs(vec![
        resistor(0.0, 1, "1k", "IN", "OUT"),
        capacitor(100.0, 1, "1u", "OUT", "GND"),
    ]);
    let f = titled(&c, "Low-pass R1, C1");
    assert_eq!(f.lines, ["Cut-off 159.155 Hz", "Time constant 1 ms"]);
}

#[test]
fn an_rc_high_pass_gives_its_cut_off() {
    let c = calcs(vec![
        capacitor(0.0, 1, "10n", "IN", "OUT"),
        resistor(100.0, 1, "100k", "OUT", "GND"),
    ]);
    let f = titled(&c, "High-pass C1, R1");
    assert_eq!(f.lines[0], "Cut-off 159.155 Hz");
}

#[test]
fn an_led_resistor_gives_the_current() {
    let c = calcs(vec![
        resistor(0.0, 1, "330", "+5V", "A"),
        part(100.0, "LED", 1, "red", &[(1, "K", "GND"), (2, "A", "A")]),
    ]);
    let l = titled(&c, "LED LED1 with R1");
    assert_eq!(l.lines[0], "LED current 9.091 mA: 3.00 V across 330 Ω");
    assert_eq!(l.lines[1], "R1 dissipates 27.273 mW");
    assert_eq!(
        l.lines[2],
        "For 2 mA: 1.5 kΩ, 5 mA: 600 Ω, 10 mA: 300 Ω, 20 mA: 150 Ω"
    );
}

#[test]
fn an_led_on_its_cathode_side_resistor() {
    let c = calcs(vec![
        part(0.0, "D", 1, "LED green", &[(1, "K", "K"), (2, "A", "+3V3")]),
        resistor(100.0, 1, "1k", "K", "GND"),
    ]);
    let l = titled(&c, "LED D1 with R1");
    assert_eq!(l.lines[0], "LED current 1.3 mA: 1.30 V across 1 kΩ");
}

#[test]
fn an_led_without_enough_voltage_says_so() {
    let c = calcs(vec![
        resistor(0.0, 1, "100", "+1V5", "A"),
        part(100.0, "LED", 1, "", &[(1, "K", "GND"), (2, "A", "A")]),
    ]);
    let l = titled(&c, "LED LED1 with R1");
    assert!(
        l.lines[0].starts_with("Too little voltage"),
        "{:?}",
        l.lines
    );
}

#[test]
fn a_changed_value_changes_the_figures() {
    let c = calcs(vec![
        resistor(0.0, 1, "10k", "+5V", "MID"),
        resistor(100.0, 2, "40k", "MID", "GND"),
    ]);
    assert_eq!(
        titled(&c, "Divider R1, R2").lines[0],
        "Ratio 0.800: R2 / (R1 + R2)"
    );
}
