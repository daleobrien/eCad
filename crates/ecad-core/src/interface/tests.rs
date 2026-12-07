use super::*;
use crate::model::{Page, Part, PartInfo, Primitive};

fn named(pins: &[(i32, &str)]) -> Vec<(i32, String)> {
    pins.iter().map(|(n, s)| (*n, s.to_string())).collect()
}

fn roles(port: &Port) -> Vec<(&str, i32)> {
    port.pins.iter().map(|p| (p.role.as_str(), p.pin)).collect()
}

#[test]
fn ports_are_found_from_pin_names() {
    let found = suggest(&named(&[
        (1, "VDD"),
        (2, "PB6/I2C1_SCL/USART1_TX"),
        (3, "PB7/I2C1_SDA/USART1_RX"),
        (4, "GND"),
    ]));
    let i2c = found.iter().find(|p| p.kind == "I2C").unwrap();
    assert_eq!(i2c.name, "I2C1");
    assert_eq!(roles(i2c), [("SDA", 3), ("SCL", 2)]);
    let uart = found.iter().find(|p| p.kind == "UART").unwrap();
    assert_eq!(uart.name, "UART1");
    assert_eq!(roles(uart), [("TX", 2), ("RX", 3)]);
    assert_eq!(found.len(), 2);
}

#[test]
fn a_sensor_s_plain_pin_names_make_ports_named_for_their_kind() {
    let found = suggest(&named(&[
        (1, "SCK"),
        (2, "SDI"),
        (3, "SDO"),
        (4, "~CS"),
        (5, "INT"),
    ]));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "SPI");
    assert_eq!(
        roles(&found[0]),
        [("SCK", 1), ("MOSI", 2), ("MISO", 3), ("CS", 4)]
    );
    // Numbered roles make numbered instances.
    let found = suggest(&named(&[
        (1, "SDA1"),
        (2, "SCL1"),
        (3, "SDA2"),
        (4, "SCL2"),
    ]));
    let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["I2C1", "I2C2"]);
    // A lone clock is no SPI port.
    assert!(suggest(&named(&[(1, "CLK"), (2, "SCK")])).is_empty());
}

fn port(name: &str, kind: &str, pins: &[(&str, i32)]) -> Port {
    Port {
        name: name.into(),
        kind: kind.into(),
        pins: pins
            .iter()
            .map(|(role, pin)| PortPin {
                role: role.to_string(),
                pin: *pin,
            })
            .collect(),
    }
}

#[test]
fn a_uart_crosses_tx_and_rx_and_others_match_by_name() {
    let a = port("UART1", "UART", &[("TX", 1), ("RX", 2)]);
    let b = port("UART", "UART", &[("RX", 7), ("TX", 8), ("CTS", 9)]);
    let m = match_ports(&a, &b).unwrap();
    let pairs: Vec<(&str, i32, &str, i32)> = m
        .pairs
        .iter()
        .map(|p| (p.role.as_str(), p.pin, p.other_role.as_str(), p.other_pin))
        .collect();
    assert_eq!(pairs, [("TX", 1, "RX", 7), ("RX", 2, "TX", 8)]);
    assert_eq!(m.other_alone, ["CTS"]);
    let i2c = port("I2C", "I2C", &[("SDA", 1)]);
    assert!(match_ports(&a, &i2c).is_err());
    assert!(meets("i2c", "SDA", "SDA") && !meets("I2C", "SDA", "SCL"));
    assert!(meets("UART", "TX", "RX") && !meets("UART", "TX", "TX"));
    assert!(meets("MyBus", "A", "A") && !meets("MyBus", "A", "B"));
}

/// A part `reference` with pins 1 and 2 (ends at x, y and x, y - 10), and
/// `ports`.
fn chip(reference: &str, x: f64, ports: Vec<Port>) -> Part {
    let pin = |n: i32, y: f64| {
        let mut p = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, y)]);
        p.number = n;
        p.radius = 5.0;
        p
    };
    let (prefix, index) = reference.split_at(1);
    Part::new(
        vec![pin(1, 0.0), pin(2, -10.0)],
        Some(PartInfo {
            prefix: prefix.into(),
            index: index.parse().ok(),
            ports,
            ..PartInfo::default()
        }),
    )
}

fn drawing(parts: Vec<Part>) -> Drawing {
    Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts,
            ..Page::default()
        }],
        ..Drawing::default()
    }
}

#[test]
fn connecting_two_ports_joins_their_pins_by_role() {
    let mut d = drawing(vec![
        chip(
            "U1",
            0.0,
            vec![port("I2C1", "I2C", &[("SDA", 1), ("SCL", 2)])],
        ),
        chip(
            "U2",
            100.0,
            vec![port("I2C", "I2C", &[("SCL", 1), ("SDA", 2)])],
        ),
    ]);
    let all = ports(&d);
    assert_eq!(all.len(), 2);
    let done = connect(&mut d, &all[0], &all[1]).unwrap();
    assert_eq!((done.joined, done.already), (4, 0));
    assert!(done.problems.is_empty(), "{:?}", done.problems);
    let netlist = Netlist::new(&d);
    let net = |part: usize, item: usize| {
        let id = d.pages[0].parts[part].id;
        netlist.nets[netlist.net_of[&ItemRef { part: id, item }]]
            .name
            .clone()
    };
    // U1 pin 1 (SDA) with U2 pin 2 (SDA).
    assert_eq!(net(0, 0), "I2C1_SDA");
    assert_eq!(net(1, 1), "I2C1_SDA");
    assert_eq!(net(1, 0), "I2C1_SCL");
    assert!(clashes(&d, &netlist).is_empty());
    // Again: nothing more to do.
    let all = ports(&d);
    let again = connect(&mut d, &all[0], &all[1]).unwrap();
    assert_eq!((again.joined, again.already), (0, 2));
}

#[test]
fn a_third_part_joins_the_nets_already_there() {
    let mut d = drawing(vec![
        chip(
            "U1",
            0.0,
            vec![port("I2C1", "I2C", &[("SDA", 1), ("SCL", 2)])],
        ),
        chip(
            "U2",
            100.0,
            vec![port("I2C", "I2C", &[("SDA", 1), ("SCL", 2)])],
        ),
        chip(
            "U3",
            200.0,
            vec![port("I2C", "I2C", &[("SDA", 1), ("SCL", 2)])],
        ),
    ]);
    let all = ports(&d);
    connect(&mut d, &all[0], &all[1]).unwrap();
    let all = ports(&d);
    connect(&mut d, &all[0], &all[2]).unwrap();
    let netlist = Netlist::new(&d);
    let sda = netlist.nets.iter().find(|n| n.name == "I2C1_SDA").unwrap();
    assert_eq!(sda.pins.len(), 3);
}

#[test]
fn pins_whose_roles_cant_meet_clash() {
    // U1's TX wired by name to U2's TX.
    let mut d = drawing(vec![
        chip(
            "U1",
            0.0,
            vec![port("UART1", "UART", &[("TX", 1), ("RX", 2)])],
        ),
        chip(
            "U2",
            100.0,
            vec![port("UART", "UART", &[("TX", 1), ("RX", 2)])],
        ),
    ]);
    let (a, b) = (d.pages[0].parts[0].id, d.pages[0].parts[1].id);
    let style = crate::model::NetStyle::Label;
    crate::pin_net::connect_pin(&mut d.pages[0], a, 0, "SER", style);
    crate::pin_net::connect_pin(&mut d.pages[0], b, 0, "SER", style);
    let found = clashes(&d, &Netlist::new(&d));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].message, "U1 TX (UART1) meets U2 TX (UART) on SER");
}
