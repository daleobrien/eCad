//! The boards in the library, used as they're meant to be: a XIAO with a
//! sensor and a Pico with a display and a card, joined by their declared
//! interfaces, pass Check, and the holes made for them are where the makers'
//! drawings put the pins.

use std::collections::HashMap;

use ecad_core::board::Footprint;
use ecad_core::geometry::Pt;
use ecad_core::model::{Drawing, Size};
use ecad_core::{checks, footprints, gerber};
use ecad_library::carrier::{carrier, Item};
use ecad_library::library_folder;

/// A XIAO RP2040 on headers with a temperature sensor.
fn xiao_carrier() -> Drawing {
    carrier(
        Size::new(594.0, 420.0),
        Size::new(56.0, 30.0),
        &[
            Item {
                path: "Boards/Seeed XIAO/XIAO-RP2040.DIP",
                index: 1,
                sheet: Pt::new(110.0, 210.0),
                board: Pt::new(13.0, 15.0),
                ..Item::default()
            },
            Item {
                path: "Modules/Sensors/Adafruit BME280",
                index: 2,
                sheet: Pt::new(280.0, 210.0),
                board: Pt::new(40.0, 15.0),
                ..Item::default()
            },
        ],
        &[[("U1", "I2C"), ("U2", "I2C")]],
        &[
            ("3V3", &[("U1", "3V3_OUT"), ("U2", "VIN")]),
            ("GND", &[("U1", "GND"), ("U2", "GND")]),
        ],
    )
}

/// A Pico on headers with a display and a card.
fn pico_carrier() -> Drawing {
    carrier(
        Size::new(594.0, 420.0),
        Size::new(100.0, 60.0),
        &[
            Item {
                path: "Boards/Raspberry Pi/Pico.DIP",
                index: 1,
                sheet: Pt::new(110.0, 210.0),
                board: Pt::new(14.0, 30.0),
                ..Item::default()
            },
            Item {
                path: "Modules/Displays/Adafruit OLED 0.96in",
                index: 2,
                sheet: Pt::new(280.0, 210.0),
                board: Pt::new(45.0, 38.0),
                ..Item::default()
            },
            Item {
                path: "Modules/Storage/Adafruit microSD",
                index: 3,
                sheet: Pt::new(450.0, 210.0),
                board: Pt::new(81.0, 30.0),
                ..Item::default()
            },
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
