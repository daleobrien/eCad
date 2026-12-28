//! The sample drawing, `Samples/xiao-weather/xiao-weather.ecad`: a XIAO, a sensor, a
//! WS2812B, a button and USB-C power, all from the library. The first test
//! draws its sheet from nothing; the second checks the file, whose board was
//! then routed, up to the files to order it with.

use std::collections::{BTreeMap, BTreeSet};

use ecad_core::geometry::Pt;
use ecad_core::model::{Drawing, Size};
use ecad_core::netlist::Netlist;
use ecad_core::{checks, document, footprints, gerber};
use ecad_library::carrier::{carrier, Item};
use ecad_library::library_folder;

/// The sample before it's routed.
pub fn sample() -> Drawing {
    let item = |path, index, value, sheet: (f64, f64), board: (f64, f64), turns| Item {
        path,
        index,
        value,
        sheet: Pt::new(sheet.0, sheet.1),
        board: Pt::new(board.0, board.1),
        turns,
        sheet_turns: 0,
        // The boxes.
        labels: value.is_empty() && sheet.1 >= 130.0,
    };
    let hole = "Mechanical/Mounting Hole M3";
    carrier(
        Size::new(420.0, 297.0),
        Size::new(80.0, 50.0),
        &[
            item(
                "Connectors/USB/USB-C power only",
                1,
                "",
                (50.0, 240.0),
                (40.0, 3.4),
                0,
            ),
            item(
                "Resistors/0805/100kΩ.0805",
                1,
                "5.1kΩ",
                (80.0, 170.0),
                (32.0, 6.0),
                0,
            ),
            item(
                "Resistors/0805/100kΩ.0805",
                2,
                "5.1kΩ",
                (80.0, 135.0),
                (48.0, 6.0),
                0,
            ),
            item(
                "Diodes/Schottky/B5819W",
                1,
                "",
                (80.0, 100.0),
                (35.0, 12.0),
                0,
            ),
            item(
                "Capacitors/0805/10µF.0805",
                1,
                "",
                (80.0, 65.0),
                (45.0, 12.0),
                0,
            ),
            item(
                "Boards/Seeed XIAO/XIAO-ESP32-C3.DIP",
                1,
                "",
                (180.0, 240.0),
                (17.0, 26.0),
                0,
            ),
            item(
                "Modules/Sensors/Adafruit BME280",
                2,
                "",
                (315.0, 240.0),
                (61.0, 29.0),
                0,
            ),
            item(
                "Diodes/Signal/1N4148W",
                2,
                "",
                (200.0, 120.0),
                (40.0, 24.0),
                0,
            ),
            item("Diodes/LED/WS2812B", 3, "", (300.0, 130.0), (40.0, 40.0), 0),
            item(
                "Capacitors/0805/10µF.0805",
                2,
                "100nF",
                (200.0, 85.0),
                (40.0, 30.0),
                0,
            ),
            item(
                "Switches/Push Button 6x6",
                1,
                "",
                (200.0, 50.0),
                (62.0, 10.0),
                0,
            ),
            item(hole, 1, "", (280.0, 60.0), (4.0, 4.0), 0),
            item(hole, 2, "", (310.0, 60.0), (76.0, 4.0), 0),
            item(hole, 3, "", (340.0, 60.0), (4.0, 46.0), 0),
            item(hole, 4, "", (370.0, 60.0), (76.0, 46.0), 0),
        ],
        &[[("U1", "I2C"), ("U2", "I2C")]],
        &[
            // A diode each way in, so the XIAO's own USB can be in as well.
            ("USB_5V", &[("J1", "VBUS"), ("D1", "A"), ("C1", "#1")]),
            ("5V", &[("D1", "K"), ("U1", "VBUS"), ("D2", "A")]),
            // 0.7 V less than 5 V, so the XIAO's 3.3 V is enough for its data.
            ("PIXEL_5V", &[("D2", "K"), ("D3", "VDD"), ("C2", "#1")]),
            ("3V3", &[("U1", "3V3_OUT"), ("U2", "VIN")]),
            ("CC1", &[("J1", "CC1"), ("R1", "#1")]),
            ("CC2", &[("J1", "CC2"), ("R2", "#1")]),
            ("PIXEL", &[("U1", "D3/A3"), ("D3", "DIN")]),
            ("BUTTON", &[("U1", "D1/A1"), ("SW1", "#1")]),
            (
                "GND",
                &[
                    ("J1", "GND"),
                    ("J1", "SHIELD"),
                    ("R1", "#2"),
                    ("R2", "#2"),
                    ("C1", "#2"),
                    ("U1", "GND"),
                    ("U2", "GND"),
                    ("D3", "VSS"),
                    ("C2", "#2"),
                    ("SW1", "#2"),
                ],
            ),
        ],
    )
}

#[test]
fn it_can_be_drawn_with_only_the_library() {
    let drawing = sample();
    let footprints = footprints::for_board(&drawing, Some(&library_folder()));
    let report = checks::run(&drawing, &footprints, None);
    let open: Vec<_> = report.open.iter().map(|i| &i.message).collect();
    assert!(open.is_empty(), "{open:#?}");
}

#[test]
fn its_file_is_ready_to_order() {
    let file = library_folder().join("../Samples/xiao-weather/xiao-weather.ecad");
    let drawing = document::load_drawing(file).unwrap();
    let footprints = footprints::for_board(&drawing, Some(&library_folder()));
    let report = checks::run(&drawing, &footprints, None);
    let open: Vec<_> = report.open.iter().map(|i| &i.message).collect();
    assert!(open.is_empty(), "{open:#?}");
    assert_eq!(report.unrouted, 0);

    let reference = |d: &Drawing, id| {
        let mut parts = d.pages.iter().flat_map(|p| &p.parts);
        let part = parts.find(|p| p.id == id).unwrap();
        part.info.as_ref().unwrap().reference()
    };
    // Improve may turn a resistor round, so by which parts a net joins.
    let nets = |d: &Drawing| -> BTreeMap<String, BTreeSet<String>> {
        let netlist = Netlist::new(d);
        let named = netlist.nets.iter().filter(|n| n.is_named);
        let parts = named.map(|net| {
            let on = net.pins.iter().map(|pin| reference(d, pin.part));
            (net.name.clone(), on.collect())
        });
        parts.collect()
    };
    assert_eq!(nets(&drawing), nets(&sample()));

    let made = gerber::manufacturing(&drawing, &footprints, "sample").unwrap();
    let of = |ending: &str| {
        let file = made.files.iter().find(|(name, _)| name.ends_with(ending));
        file.unwrap_or_else(|| panic!("no {ending}")).1.as_str()
    };
    for ending in ["-F_Cu.gbr", "-B_Cu.gbr", "-Edge_Cuts.gbr", ".drl"] {
        assert!(!of(ending).is_empty());
    }
    // The four M3 holes, in the file of holes with no copper.
    assert!(of("-NPTH.drl").contains("C3.200"));
    let bom = of("-bom.csv");
    for (part, number) in [
        ("5.1kΩ", "C27834"),
        ("100nF", "C49678"),
        ("B5819W", "C8598"),
        ("1N4148W", "C81598"),
    ] {
        let line = bom.lines().find(|l| l.contains(part));
        let line = line.unwrap_or_else(|| panic!("no {part} in {bom}"));
        assert!(line.contains(number), "{line}");
    }
    assert!(!bom.contains("Mounting"), "{bom}");
}
