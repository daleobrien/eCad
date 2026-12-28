//! The boards in the library, used as they're meant to be: a XIAO with a
//! sensor and a Pico with a display and a card, joined by their declared
//! interfaces, pass Check, and the holes made for them are where the makers'
//! drawings put the pins.

use std::collections::HashMap;

use ecad_core::board::{Board, BoardPlacement, Footprint};
use ecad_core::geometry::Pt;
use ecad_core::model::{Drawing, NetStyle, Page, PrimitiveKind, Size};
use ecad_core::{checks, document, footprints, gerber, interface, no_connect, pin_net};
use ecad_library::library_folder;

/// A part of the board: its library path, reference, and place on the board.
type Item = (&'static str, &'static str, i32, Pt);

/// `items` on a sheet and a board of `size`, with `ports` joined and the pins
/// of each of `nets` on it. The pins left over are marked not connected.
fn carrier(
    size: Size,
    items: &[Item],
    ports: &[[(&str, &str); 2]],
    nets: &[(&str, &[(&str, &str)])],
) -> Drawing {
    let mut drawing = Drawing::new_drawing();
    drawing.sheet_size = Size::new(594.0, 420.0);
    let mut board = Board {
        outline: Board::rectangle(size, Pt::ORIGIN),
        ..Board::default()
    };
    for (n, (path, prefix, index, at)) in items.iter().enumerate() {
        let mut part = document::load_part(library_folder().join(path)).unwrap();
        part.id = uuid::Uuid::new_v4();
        let middle = Pt::new(110.0 + 170.0 * n as f64, 210.0);
        for point in part.items.iter_mut().flat_map(|i| &mut i.points) {
            *point = Pt::new(point.x + middle.x, point.y + middle.y);
        }
        let info = part.info.as_mut().unwrap();
        assert_eq!(info.prefix, *prefix);
        info.index = Some(*index);
        board.placements.push(BoardPlacement {
            id: uuid::Uuid::new_v4(),
            part: part.id,
            footprint: info.footprint.clone(),
            offset: *at,
            ..BoardPlacement::default()
        });
        drawing.pages[0].parts.push(part);
    }
    let mut page = Page::new("Board");
    page.board = Some(board);
    drawing.pages.push(page);

    for pair in ports {
        let placed = interface::ports(&drawing);
        let [a, b] = pair.map(|(reference, port)| {
            let is_it = |p: &&interface::Placed| p.reference == reference && p.port.name == port;
            placed.iter().find(is_it).unwrap()
        });
        let done = interface::connect(&mut drawing, a, b).unwrap();
        assert!(done.joined > 0, "{pair:?}: {:?}", done.problems);
    }
    let pins = |drawing: &Drawing, reference: &str| {
        let is_it = |p: &&ecad_core::model::Part| {
            p.info.as_ref().is_some_and(|i| i.reference() == reference)
        };
        let part = drawing.pages[0].parts.iter().find(is_it).unwrap();
        let pins = part.items.iter().enumerate();
        let pins = pins.filter(|(_, i)| i.kind == PrimitiveKind::Pin);
        let pins: Vec<_> = pins.map(|(n, i)| (part.id, n, i.text.clone())).collect();
        pins
    };
    for (net, on) in nets {
        for (reference, name) in *on {
            let mut found = false;
            for (part, item, text) in pins(&drawing, reference) {
                if text == *name {
                    let style = match *net {
                        // Its supply is a pin that takes 5 V or gives it, so
                        // it takes a symbol to say it's fed.
                        "5V" => NetStyle::PowerBar,
                        _ => pin_net::label_style(&drawing, net),
                    };
                    found = pin_net::connect_pin(&mut drawing.pages[0], part, item, net, style);
                    assert!(found, "{reference} {name}");
                }
            }
            assert!(found, "{reference} has no {name}");
        }
    }
    let netlist = ecad_core::netlist::Netlist::new(&drawing);
    for (_, prefix, index, _) in items {
        for (part, item, _) in pins(&drawing, &format!("{prefix}{index}")) {
            let pin = ecad_core::netlist::ItemRef { part, item };
            let joined = netlist.net_of.get(&pin);
            if joined.is_none_or(|n| !netlist.nets[*n].is_named) {
                no_connect::toggle(&mut drawing.pages[0], part, item);
            }
        }
    }
    drawing
}

/// A XIAO RP2040 on headers with a temperature sensor.
pub fn xiao_carrier() -> Drawing {
    carrier(
        Size::new(56.0, 30.0),
        &[
            (
                "Boards/Seeed XIAO/XIAO-RP2040.DIP.ecadpart",
                "U",
                1,
                Pt::new(13.0, 15.0),
            ),
            (
                "Modules/Sensors/Adafruit BME280.ecadpart",
                "U",
                2,
                Pt::new(40.0, 15.0),
            ),
        ],
        &[[("U1", "I2C"), ("U2", "I2C")]],
        &[
            ("3V3", &[("U1", "3V3_OUT"), ("U2", "VIN")]),
            ("GND", &[("U1", "GND"), ("U2", "GND")]),
        ],
    )
}

/// A Pico on headers with a display and a card.
pub fn pico_carrier() -> Drawing {
    carrier(
        Size::new(100.0, 60.0),
        &[
            (
                "Boards/Raspberry Pi/Pico.DIP.ecadpart",
                "U",
                1,
                Pt::new(14.0, 30.0),
            ),
            (
                "Modules/Displays/Adafruit OLED 0.96in.ecadpart",
                "U",
                2,
                Pt::new(45.0, 38.0),
            ),
            (
                "Modules/Storage/Adafruit microSD.ecadpart",
                "U",
                3,
                Pt::new(81.0, 30.0),
            ),
        ],
        &[
            [("U1", "I2C0"), ("U2", "I2C")],
            [("U1", "SPI0"), ("U3", "SPI")],
        ],
        &[
            ("3V3", &[("U1", "3V3"), ("U2", "VIN")]),
            ("5V", &[("U1", "VBUS"), ("U3", "5V")]),
            ("GND", &[("U1", "GND"), ("U2", "GND"), ("U3", "GND")]),
        ],
    )
}

fn footprints_of(drawing: &Drawing) -> HashMap<String, Footprint> {
    footprints::for_board(drawing, Some(&library_folder()))
}

#[test]
fn a_xiao_and_a_pico_carrier_pass_check() {
    for drawing in [xiao_carrier(), pico_carrier()] {
        let report = checks::run(&drawing, &footprints_of(&drawing), None);
        let open: Vec<_> = report.open.iter().map(|i| &i.message).collect();
        assert!(open.is_empty(), "{open:#?}");
        assert!(report.unrouted > 0);
    }
}

/// The plated holes the drill file has, in millimetres.
fn holes(drawing: &Drawing) -> Vec<Pt> {
    let made = gerber::manufacturing(drawing, &footprints_of(drawing), "carrier").unwrap();
    let is_plated = |name: &str| name.ends_with(".drl") && !name.contains("NPTH");
    let (_, text) = made.files.iter().find(|(name, _)| is_plated(name)).unwrap();
    let hole = |line: &str| {
        let (x, y) = line.strip_prefix('X')?.split_once('Y')?;
        Some(Pt::new(x.parse().ok()?, y.parse().ok()?))
    };
    text.lines().filter_map(hole).collect()
}

/// Two rows of `count` pins `rows` apart, 2.54 mm from pin to pin, about `at`.
fn assert_rows(holes: &[Pt], at: Pt, count: i32, rows: f64) {
    for side in [-0.5, 0.5] {
        for n in 0..count {
            let y = (f64::from(n) - f64::from(count - 1) / 2.0) * 2.54;
            let pin = Pt::new(at.x + side * rows, at.y + y);
            let nearest = holes.iter().map(|h| h.distance(pin));
            let off = nearest.fold(f64::MAX, f64::min);
            assert!(off < 0.002, "no hole at {pin:?}, the nearest {off} away");
        }
    }
}

/// Seeed: 7 pins a side, 15.24 mm apart. Raspberry Pi: 20, 17.78 mm apart.
#[test]
fn the_holes_made_are_where_the_makers_have_the_pins() {
    assert_rows(&holes(&xiao_carrier()), Pt::new(13.0, 15.0), 7, 15.24);
    assert_rows(&holes(&pico_carrier()), Pt::new(14.0, 30.0), 20, 17.78);
}
