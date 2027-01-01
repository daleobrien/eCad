//! Pin tables: a part's pins as rows of number, name and type, read from
//! text pasted from a datasheet or a spreadsheet (or a CSV file), and
//! written back out for one.
//!
//! Rows can be split by tabs, commas or spaces. A first row of headings
//! (Number, Name, Type…) says which column is which; without one, each
//! row's first whole number is the pin's number, the next cell its name and
//! a later cell naming a type (In, Output, I/O, Power, GND…) its type. Rows
//! that don't read as a pin are reported, not guessed at.
//!
//! A new part from a table is a box with its pins down both sides: power
//! and inputs on the left, outputs and the like on the right (or, when the
//! pins don't divide that way, the first half left and the rest right).

use crate::geometry::Pt;
use crate::model::{LabelField, Part, PartInfo, PinType, Primitive, PrimitiveKind};
use crate::primitive::{approx_text_size, PIN_FONT_SIZE};

/// Pins are this far apart, and this long.
const PITCH: f64 = 10.0;

/// One pin of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinRow {
    pub number: i32,
    pub name: String,
    /// `None` when the table doesn't say.
    pub pin_type: Option<PinType>,
}

impl PinRow {
    /// The type the table gives, or one guessed from the name.
    pub fn pin_type_or_guess(&self) -> PinType {
        self.pin_type.unwrap_or_else(|| guess_type(&self.name))
    }
}

/// A table read from text: its pins, and the lines that weren't one (by
/// line number from 1, with the line).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinTable {
    pub rows: Vec<PinRow>,
    pub skipped: Vec<(usize, String)>,
}

/// Which column holds what, from a row of headings.
#[derive(Default)]
struct Columns {
    number: Option<usize>,
    name: Option<usize>,
    pin_type: Option<usize>,
}

/// Read a pin table from `text`.
pub fn parse(text: &str) -> PinTable {
    let mut table = PinTable::default();
    let mut columns: Option<Columns> = None;
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cells = split(line);
        if table.rows.is_empty() && table.skipped.is_empty() && columns.is_none() {
            columns = headings(&cells);
            if columns.is_some() {
                continue;
            }
        }
        let row = match &columns {
            Some(columns) => by_columns(&cells, columns),
            None => by_reading(&cells),
        };
        match row {
            Some(row) => table.rows.push(row),
            None => table.skipped.push((index + 1, line.trim().to_string())),
        }
    }
    table
}

/// A line's cells: split by tabs, else commas (with "quoted, cells"), else
/// spaces.
fn split(line: &str) -> Vec<String> {
    let cells: Vec<String> = if line.contains('\t') {
        line.split('\t').map(str::to_string).collect()
    } else if line.contains(',') {
        split_csv(line)
    } else {
        line.split_whitespace().map(str::to_string).collect()
    };
    cells.into_iter().map(|c| c.trim().to_string()).collect()
}

fn split_csv(line: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cells.last_mut().unwrap().push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => cells.push(String::new()),
            _ => cells.last_mut().unwrap().push(c),
        }
    }
    cells
}

/// The columns named by `cells`, if they're headings: no pin numbers among
/// them, and at least a number or name column named.
fn headings(cells: &[String]) -> Option<Columns> {
    if cells.iter().any(|c| pin_number(c).is_some()) {
        return None;
    }
    let mut columns = Columns::default();
    for (i, cell) in cells.iter().enumerate() {
        let h = cell.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| h.contains(w));
        if columns.pin_type.is_none() && has(&["type", "direction", "dir", "i/o"]) {
            columns.pin_type = Some(i);
        } else if columns.name.is_none() && has(&["name", "signal", "function", "label"]) {
            columns.name = Some(i);
        } else if columns.number.is_none() && has(&["number", "no", "#", "pin", "pad", "ball"]) {
            columns.number = Some(i);
        }
    }
    (columns.number.is_some() || columns.name.is_some()).then_some(columns)
}

fn by_columns(cells: &[String], columns: &Columns) -> Option<PinRow> {
    let cell = |i: Option<usize>| i.and_then(|i| cells.get(i)).map(String::as_str);
    let number = match columns.number {
        Some(_) => pin_number(cell(columns.number)?)?,
        None => cells.iter().find_map(|c| pin_number(c))?,
    };
    Some(PinRow {
        number,
        name: cell(columns.name).unwrap_or_default().to_string(),
        pin_type: cell(columns.pin_type).and_then(type_word),
    })
}

/// A row without headings: its first whole number, the next cell after it
/// as the name, and a later cell naming a type.
fn by_reading(cells: &[String]) -> Option<PinRow> {
    let at = cells.iter().position(|c| pin_number(c).is_some())?;
    let number = pin_number(&cells[at])?;
    let mut rest = cells[at + 1..].iter().filter(|c| !c.is_empty());
    let name = rest.next().cloned().unwrap_or_default();
    let rest: Vec<&String> = rest.collect();
    // The type may be one cell, or (split by spaces) two: "Power In".
    let pin_type = rest.iter().find_map(|c| type_word(c)).or_else(|| {
        rest.windows(2)
            .find_map(|w| type_word(&format!("{} {}", w[0], w[1])))
    });
    Some(PinRow {
        number,
        name,
        pin_type,
    })
}

fn pin_number(cell: &str) -> Option<i32> {
    cell.trim().parse::<i32>().ok().filter(|n| *n >= 0)
}

/// The pin type a word names, as datasheets and other tools write them.
pub fn type_word(word: &str) -> Option<PinType> {
    let w = word
        .trim()
        .to_lowercase()
        .replace(['_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some(match w.as_str() {
        "passive" | "pas" | "p" => PinType::Passive,
        "input" | "in" | "i" | "di" => PinType::Input,
        "output" | "out" | "o" | "do" => PinType::Output,
        "bidirectional" | "bidir" | "bi" | "io" | "i/o" | "inout" | "in/out" => {
            PinType::Bidirectional
        }
        "power" | "pwr" | "power in" | "power out" | "powerin" | "powerout" | "supply" => {
            PinType::Power
        }
        "ground" | "gnd" => PinType::Ground,
        "open collector" | "opencollector" | "open drain" | "opendrain" | "oc" | "od" => {
            PinType::OpenCollector
        }
        "not connected" | "no connect" | "nc" | "n/c" | "unconnected" => PinType::NoConnect,
        _ => return None,
    })
}

/// A pin's type guessed from its name: GND and VSS are ground, VCC, VDD and
/// the like power, NC not connected, anything else passive.
pub fn guess_type(name: &str) -> PinType {
    let n = name.trim().to_uppercase();
    let grounds = [
        "GND", "VSS", "AGND", "DGND", "PGND", "GROUND", "0V", "VSSA", "EPAD",
    ];
    let powers = [
        "VCC", "VDD", "VBAT", "VIN", "V+", "AVDD", "DVDD", "VBUS", "3V3", "5V", "VREF",
    ];
    if grounds.contains(&n.as_str()) {
        PinType::Ground
    } else if powers.iter().any(|p| n.starts_with(p)) {
        PinType::Power
    } else if n == "NC" || n == "N/C" {
        PinType::NoConnect
    } else {
        PinType::Passive
    }
}

/// A new part `name` from `rows`: a box with its pins down both sides,
/// labelled with its reference and name.
pub fn symbol(rows: &[PinRow], name: &str) -> Part {
    let (left, right) = sides(rows);
    symbol_with_sides(&left, &right, name)
}

/// [`symbol`], with `left` and `right` down its sides, in order.
pub fn symbol_with_sides(left: &[&PinRow], right: &[&PinRow], name: &str) -> Part {
    let width = |side: &[&PinRow]| {
        side.iter()
            .map(|r| approx_text_size(&r.name, PIN_FONT_SIZE).0)
            .fold(0.0, f64::max)
    };
    // Room for the names facing each other, on the grid.
    let inside = ((width(left) + width(right) + PITCH) / PITCH).ceil() * PITCH;
    let inside = inside.max(4.0 * PITCH);
    let tall = left.len().max(right.len()).max(1) as f64;
    let (x0, x1) = (PITCH, PITCH + inside);
    let (top, bottom) = (PITCH, -tall * PITCH);
    let mut items = vec![Primitive::new(
        PrimitiveKind::Rectangle,
        vec![
            Pt::new(x0, bottom),
            Pt::new(x0, top),
            Pt::new(x1, top),
            Pt::new(x1, bottom),
        ],
    )];
    let mut pins = |side: &[&PinRow], x: f64, angle: f64| {
        for (i, row) in side.iter().enumerate() {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, -(i as f64) * PITCH)]);
            pin.text = row.name.clone();
            pin.number = row.number;
            pin.angle = angle;
            pin.radius = PITCH;
            pin.pin_type = Some(row.pin_type_or_guess());
            if row.name.is_empty() {
                pin.name_hidden = Some(true);
            }
            items.push(pin);
        }
    };
    pins(left, 0.0, 0.0);
    pins(right, x1 + PITCH, std::f64::consts::PI);
    let info = PartInfo {
        name: name.to_string(),
        ..PartInfo::default()
    };
    let mut part = Part::new(items, Some(info));
    part.set_label(LabelField::Reference, true);
    part.set_label(LabelField::Name, true);
    part
}

/// Which pins go down the left and which down the right, each side in the
/// table's order but for the left's supplies on top and grounds below.
fn sides(rows: &[PinRow]) -> (Vec<&PinRow>, Vec<&PinRow>) {
    let rank = |row: &PinRow| match row.pin_type_or_guess() {
        PinType::Power => 0,
        PinType::Input => 1,
        PinType::Passive => 2,
        PinType::Ground => 3,
        PinType::NoConnect => 4,
        PinType::Output | PinType::Bidirectional | PinType::OpenCollector => 5,
    };
    let (mut left, right): (Vec<&PinRow>, Vec<&PinRow>) = rows.iter().partition(|r| rank(r) < 5);
    if left.is_empty() || right.is_empty() {
        let half = rows.len().div_ceil(2);
        return (rows[..half].iter().collect(), rows[half..].iter().collect());
    }
    left.sort_by_key(|r| rank(r));
    (left, right)
}

/// The pins of `parts` (a part, or every unit of a multi-unit part) as a
/// table, a row each in number order, tab-separated so it pastes into a
/// spreadsheet as columns.
pub fn table(parts: &[&Part]) -> String {
    let mut pins: Vec<&Primitive> = parts
        .iter()
        .flat_map(|part| part.items.iter())
        .filter(|i| i.kind == PrimitiveKind::Pin)
        .collect();
    pins.sort_by_key(|p| p.number);
    let mut out = String::from("Number\tName\tType\n");
    for pin in pins {
        let kind = pin.pin_type.unwrap_or(PinType::Passive).title();
        out.push_str(&format!("{}\t{}\t{}\n", pin.number, pin.text, kind));
    }
    out
}

/// Give `part`'s pins the names and types `rows` give their numbers.
/// Returns how many pins changed; pins the rows don't mention, and types
/// they don't give, stay as they are.
pub fn update_pins(part: &mut Part, rows: &[PinRow]) -> usize {
    let mut changed = 0;
    for pin in part
        .items
        .iter_mut()
        .filter(|i| i.kind == PrimitiveKind::Pin)
    {
        let Some(row) = rows.iter().find(|r| r.number == pin.number) else {
            continue;
        };
        let pin_type = row.pin_type.or(pin.pin_type);
        if pin.text != row.name || pin.pin_type != pin_type {
            pin.text = row.name.clone();
            pin.pin_type = pin_type;
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(number: i32, name: &str, pin_type: Option<PinType>) -> PinRow {
        PinRow {
            number,
            name: name.into(),
            pin_type,
        }
    }

    #[test]
    fn tables_read_with_or_without_headings() {
        let csv = "Pin,Name,Type\n1,VDD,Power\n2,\"SDA, data\",I/O\n\nx,y,z\n";
        let table = parse(csv);
        assert_eq!(
            table.rows,
            vec![
                row(1, "VDD", Some(PinType::Power)),
                row(2, "SDA, data", Some(PinType::Bidirectional)),
            ]
        );
        assert_eq!(table.skipped, vec![(5, "x,y,z".to_string())]);
        // Pasted from a PDF: spaces, a two-word type, no headings.
        let pasted = parse("3 PA0 Power In\n4 NRST\n");
        assert_eq!(
            pasted.rows,
            vec![row(3, "PA0", Some(PinType::Power)), row(4, "NRST", None)]
        );
        // Headings in another order, tab-separated.
        let tabs = parse("Name\tType\tPin #\nGND\tpower_in\t5\n");
        assert_eq!(tabs.rows, vec![row(5, "GND", Some(PinType::Power))]);
    }

    #[test]
    fn a_table_round_trips_through_a_part() {
        let rows = vec![
            row(1, "VCC", None),
            row(2, "IN", Some(PinType::Input)),
            row(3, "OUT", Some(PinType::Output)),
            row(4, "GND", None),
        ];
        let part = symbol(&rows, "Buffer");
        let back = parse(&table(&[&part]));
        let guessed: Vec<PinRow> = rows
            .iter()
            .map(|r| row(r.number, &r.name, Some(r.pin_type_or_guess())))
            .collect();
        assert_eq!(back.rows, guessed);
        assert!(back.skipped.is_empty());
        // Outputs face left from the right-hand side.
        let out = part.items.iter().find(|i| i.text == "OUT").unwrap();
        assert!(out.points[0].x > 0.0 && (out.angle - std::f64::consts::PI).abs() < 1e-9);
        assert_eq!(part.info.as_ref().unwrap().name, "Buffer");
    }

    #[test]
    fn pasting_onto_a_part_renames_its_pins_by_number() {
        let mut part = symbol(&[row(1, "A", Some(PinType::Input)), row(2, "B", None)], "X");
        let changed = update_pins(&mut part, &[row(1, "EN", None), row(9, "Z", None)]);
        assert_eq!(changed, 1);
        let en = part
            .items
            .iter()
            .find(|i| i.number == 1 && i.kind == PrimitiveKind::Pin);
        let en = en.unwrap();
        assert_eq!(
            (en.text.as_str(), en.pin_type),
            ("EN", Some(PinType::Input))
        );
    }
}
