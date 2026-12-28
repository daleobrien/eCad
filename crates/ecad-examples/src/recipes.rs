//! What the example boards are drawn from: each one's parts, where they go
//! on the sheet and on the board, and what joins them. Once drawn and routed
//! an example's file is what counts, and it can be changed by hand in eCad.

use ecad_core::geometry::Pt;
use ecad_core::model::Size;
use ecad_library::carrier::Item;

/// One example board.
pub struct Recipe {
    pub id: &'static str,
    /// What its title block says.
    pub title: &'static str,
    pub board: Size,
    pub items: Vec<Item>,
    /// Pins joined by a net's name.
    pub nets: &'static [(&'static str, &'static [(&'static str, &'static str)])],
    /// Wires on the sheet, through these points.
    pub wires: &'static [&'static [(f64, f64)]],
    /// Words on the sheet: where their middle is, and what.
    pub notes: &'static [((f64, f64), &'static str)],
}

/// Flat on the sheet, or stood up with pin 1 at the top.
const FLAT: u8 = 0;
const UP: u8 = 3;

const RESISTOR: &str = "Resistors/Through-hole/10kΩ";
const CERAMIC: &str = "Capacitors/Through-hole/100nF.2.5mm";
const TERMINAL: &str = "Connectors/Screw Terminal/Screw Terminal 2P";
const HOLE: &str = "Mechanical/Mounting Hole M3";

/// A part: its file and number, value (empty for its own), place on the
/// sheet and way round, and place on the board with quarter turns.
fn item(
    path: &'static str,
    index: i32,
    value: &'static str,
    (x, y, sheet_turns): (f64, f64, u8),
    (bx, by, turns): (f64, f64, u8),
) -> Item {
    Item {
        path,
        index,
        value,
        sheet: Pt::new(x, y),
        board: Pt::new(bx, by),
        labels: false,
        turns,
        sheet_turns,
    }
}

/// Holes at the corners of a board of `size`.
fn holes(size: Size, sheet: (f64, f64)) -> Vec<Item> {
    const IN: f64 = 4.0;
    let (w, h) = (size.width() - IN, size.height() - IN);
    let at = [(IN, IN), (w, IN), (IN, h), (w, h)];
    let at = at.into_iter().zip(1..);
    at.map(|((x, y), n)| {
        let along = f64::from(n - 1) * 20.0;
        item(HOLE, n, "", (sheet.0 + along, sheet.1, FLAT), (x, y, 0))
    })
    .collect()
}

pub fn all() -> Vec<Recipe> {
    vec![blinker(), night_light(), dice()]
}

fn blinker() -> Recipe {
    let board = Size::new(56.0, 40.0);
    let mut items = vec![
        item(TERMINAL, 1, "5V", (60.0, 220.0, FLAT), (10.0, 17.5, 1)),
        item(CERAMIC, 3, "", (60.0, 140.0, UP), (22.0, 31.0, 0)),
        item(RESISTOR, 1, "10kΩ", (130.0, 240.0, UP), (35.0, 34.0, 0)),
        item(RESISTOR, 2, "68kΩ", (130.0, 190.0, UP), (35.0, 29.0, 0)),
        item(
            "Capacitors/Electrolytic/10µF",
            1,
            "",
            (130.0, 130.0, UP),
            (22.0, 10.0, 0),
        ),
        item(
            "ICs/Timers/NE555.DIP-8",
            1,
            "",
            (200.0, 190.0, FLAT),
            (23.0, 20.0, 0),
        ),
        item(CERAMIC, 2, "10nF", (300.0, 150.0, UP), (31.5, 11.0, 0)),
        item(RESISTOR, 3, "470Ω", (320.0, 190.0, FLAT), (37.5, 21.0, 0)),
        item(
            "Diodes/LED/LED Red.5mm",
            1,
            "",
            (360.0, 170.0, UP),
            (46.0, 13.0, 0),
        ),
    ];
    items.extend(holes(board, (190.0, 60.0)));
    Recipe {
        id: "555-blinker",
        title: "555 Blinker",
        board,
        items,
        nets: &[
            (
                "5V",
                &[("J1", "#1"), ("C3", "#1"), ("R1", "#1"), ("U1", "VCC")],
            ),
            (
                "GND",
                &[
                    ("J1", "#2"),
                    ("C3", "#2"),
                    ("C1", "#2"),
                    ("U1", "GND"),
                    ("C2", "#2"),
                    ("D1", "K"),
                ],
            ),
        ],
        wires: &[
            // Between R1 and R2, over to DISCH.
            &[(130.0, 220.0), (130.0, 210.0)],
            &[
                (130.0, 220.0),
                (280.0, 220.0),
                (280.0, 170.0),
                (260.0, 170.0),
            ],
            // Under R2, to C1, THRES and TRIG.
            &[(130.0, 170.0), (130.0, 150.0)],
            &[(130.0, 160.0), (200.0, 160.0)],
            &[(170.0, 160.0), (170.0, 180.0), (200.0, 180.0)],
            // RESET held up at VCC.
            &[(200.0, 170.0), (190.0, 170.0), (190.0, 190.0)],
            &[(260.0, 180.0), (300.0, 180.0), (300.0, 170.0)],
            &[(260.0, 190.0), (300.0, 190.0)],
            &[(340.0, 190.0), (360.0, 190.0)],
        ],
        notes: &[
            (
                (345.0, 74.0),
                "C1 fills through R1 and R2, and empties through R2.",
            ),
            (
                (345.0, 66.0),
                "Blinks a second = 1.44 / ((R1 + 2 × R2) × C1): about one.",
            ),
        ],
    }
}

fn night_light() -> Recipe {
    const LED: &str = "Diodes/LED/LED White.5mm";
    let board = Size::new(60.0, 42.0);
    let mut items = vec![
        item(TERMINAL, 1, "5V", (350.0, 230.0, FLAT), (10.0, 18.5, 1)),
        item(
            "Capacitors/Electrolytic/100µF",
            1,
            "",
            (350.0, 150.0, UP),
            (18.0, 33.0, 0),
        ),
        item(RESISTOR, 1, "1kΩ", (100.0, 220.0, UP), (20.0, 26.0, 0)),
        item(
            "Resistors/Variable/Trimmer",
            1,
            "100kΩ",
            (100.0, 170.0, UP),
            (20.0, 17.0, 0),
        ),
        item(
            "Sensors/Photoresistor",
            2,
            "",
            (100.0, 110.0, UP),
            (17.0, 7.0, 0),
        ),
        item(
            "FET/N Channel/IRLZ44N.TO-220",
            1,
            "",
            (240.0, 140.0, FLAT),
            (31.0, 9.0, 0),
        ),
    ];
    for (n, x) in (0..3).zip([200.0, 240.0, 280.0]) {
        let along = f64::from(n);
        items.push(item(
            RESISTOR,
            n + 3,
            "150Ω",
            (x, 240.0, UP),
            (36.0, 34.0 - along * 5.0, 0),
        ));
        items.push(item(
            LED,
            n + 1,
            "",
            (x, 200.0, UP),
            (50.0, 31.0 - along * 9.0, 0),
        ));
    }
    items.extend(holes(board, (190.0, 70.0)));
    Recipe {
        id: "night-light",
        title: "Night Light",
        board,
        items,
        nets: &[
            (
                "5V",
                &[
                    ("J1", "#1"),
                    ("C1", "#1"),
                    ("R1", "#1"),
                    ("R3", "#1"),
                    ("R4", "#1"),
                    ("R5", "#1"),
                ],
            ),
            (
                "GND",
                &[("J1", "#2"), ("C1", "#2"), ("R2", "#2"), ("Q1", "S")],
            ),
        ],
        wires: &[
            &[(100.0, 200.0), (100.0, 190.0)],
            // RV1's wiper, joined to its end, and on to the gate.
            &[(100.0, 150.0), (100.0, 130.0)],
            &[(100.0, 140.0), (220.0, 140.0)],
            &[(120.0, 170.0), (120.0, 140.0)],
            // The LEDs, side by side, down to Q1.
            &[(200.0, 180.0), (280.0, 180.0)],
            &[(240.0, 180.0), (240.0, 160.0)],
        ],
        notes: &[
            (
                (130.0, 25.0),
                "In the dark R2 rises, and the gate with it, so Q1 turns the lights on.",
            ),
            ((150.0, 170.0), "RV1 sets how dark."),
        ],
    }
}

fn dice() -> Recipe {
    const LED: &str = "Diodes/LED/LED Red.5mm";
    let board = Size::new(72.0, 56.0);
    let mut items = vec![
        item(TERMINAL, 1, "3-5V", (60.0, 270.0, FLAT), (20.0, 5.5, 0)),
        item(CERAMIC, 1, "", (60.0, 190.0, UP), (21.0, 31.0, 1)),
        item(
            "ICs/Microcontrollers/ATtiny85.DIP-8",
            1,
            "",
            (130.0, 210.0, FLAT),
            (10.0, 27.0, 0),
        ),
        item(RESISTOR, 8, "10kΩ", (60.0, 80.0, UP), (12.0, 36.0, 0)),
        item(
            "Connectors/Pin Header 2.54mm/2x03",
            2,
            "ISP",
            (150.0, 110.0, FLAT),
            (10.0, 18.5, 0),
        ),
        item(
            "Switches/Push Button 6x6",
            1,
            "Roll",
            (150.0, 60.0, FLAT),
            (44.0, 7.0, 0),
        ),
    ];
    // The faces of a die: a corner and the one across from it, the other
    // two, the middles of the sides, and the centre.
    let spots = [
        (32.0, 48.0),
        (60.0, 20.0),
        (32.0, 20.0),
        (60.0, 48.0),
        (32.0, 34.0),
        (60.0, 34.0),
        (46.0, 34.0),
    ];
    for (n, (x, y)) in (0..).zip(spots) {
        let row = 270.0 - f64::from(n) * 30.0;
        items.push(item(
            RESISTOR,
            n + 1,
            "330Ω",
            (290.0, row, FLAT),
            (x, y - 5.0, 0),
        ));
        items.push(item(LED, n + 1, "", (330.0, row, FLAT), (x, y, 0)));
    }
    items.extend(holes(board, (200.0, 30.0)));
    Recipe {
        id: "attiny85-dice",
        title: "ATtiny85 Dice",
        board,
        items,
        nets: &[
            (
                "5V",
                &[
                    ("J1", "#1"),
                    ("C1", "#1"),
                    ("U1", "VCC"),
                    ("R8", "#1"),
                    ("J2", "#2"),
                ],
            ),
            (
                "GND",
                &[
                    ("J1", "#2"),
                    ("C1", "#2"),
                    ("U1", "GND"),
                    ("J2", "#6"),
                    ("SW1", "#2"),
                    ("D1", "K"),
                    ("D2", "K"),
                    ("D3", "K"),
                    ("D4", "K"),
                    ("D5", "K"),
                    ("D6", "K"),
                    ("D7", "K"),
                ],
            ),
            ("RESET", &[("U1", "PB5//RESET"), ("R8", "#2"), ("J2", "#5")]),
            (
                "PB0",
                &[("U1", "PB0/SDA"), ("J2", "#4"), ("R1", "#1"), ("R2", "#1")],
            ),
            (
                "PB1",
                &[("U1", "PB1"), ("J2", "#1"), ("R3", "#1"), ("R4", "#1")],
            ),
            (
                "PB2",
                &[("U1", "PB2/SCL"), ("J2", "#3"), ("R5", "#1"), ("R6", "#1")],
            ),
            ("PB4", &[("U1", "PB4"), ("R7", "#1")]),
            ("ROLL", &[("U1", "PB3"), ("SW1", "#1")]),
        ],
        wires: &[],
        notes: &[
            ((160.0, 262.0), "Four pins light seven LEDs:"),
            ((160.0, 254.0), "a die's dots go in pairs, and one."),
        ],
    }
}
