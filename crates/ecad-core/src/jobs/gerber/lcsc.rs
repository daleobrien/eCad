//! LCSC part numbers for the parts list, from the dated table in `lcsc.txt`:
//! common resistors and capacitors by value, and common parts by name.
//! They're looked up as the files are written and never saved, so a drawing
//! gets the table's latest.

use crate::knowledge::parse_value;
use crate::model::PartInfo;

const TABLE: &str = include_str!("lcsc.txt");

/// The number to order `info` by, given the value it's fitted with. A field
/// the part has for it wins, even an empty one.
pub(super) fn number(info: &PartInfo, value: &str) -> String {
    let field = info.fields.iter().find(|f| {
        let name = f.name.to_lowercase();
        matches!(name.as_str(), "lcsc" | "lcsc part #" | "lcsc part")
    });
    match field {
        Some(field) => field.value.clone(),
        None => looked_up(info, value).unwrap_or_default().to_string(),
    }
}

fn looked_up(info: &PartInfo, value: &str) -> Option<&'static str> {
    // One with a maker or a name isn't just any resistor.
    let plain = info.name.is_empty() && info.manufacturer.is_empty();
    let name = if plain { value } else { &info.name };
    let unit = match info.prefix.as_str() {
        "R" => "ohm",
        "C" => "f",
        _ => "",
    };
    let wanted = parse_value(value, unit).filter(|_| plain && !unit.is_empty());
    rows().find_map(|row| {
        let same = match row.prefix {
            "=" => row.what == name,
            prefix => {
                prefix == info.prefix
                    && wanted
                        .zip(parse_value(row.what, unit))
                        .is_some_and(|(a, b)| (a - b).abs() <= b * 1e-6)
            }
        };
        (same && row.footprint == info.footprint).then_some(row.number)
    })
}

struct Row {
    prefix: &'static str,
    footprint: &'static str,
    /// Its value, or its name, which may have spaces.
    what: &'static str,
    number: &'static str,
}

fn rows() -> impl Iterator<Item = Row> {
    let lines = TABLE.lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(|line| {
        let (rest, _maker) = line.rsplit_once(' ')?;
        let (rest, number) = rest.rsplit_once(' ')?;
        let (prefix, rest) = rest.split_once(' ')?;
        let (footprint, what) = rest.split_once(' ')?;
        Some(Row {
            prefix,
            footprint,
            what,
            number,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn part(prefix: &str, footprint: &str, name: &str) -> PartInfo {
        PartInfo {
            prefix: prefix.into(),
            footprint: footprint.into(),
            name: name.into(),
            ..PartInfo::default()
        }
    }

    #[test]
    fn every_row_can_be_read_and_is_there_once() {
        let mut seen = HashSet::new();
        for row in rows() {
            let digits = row.number.strip_prefix('C').unwrap();
            assert!(digits.parse::<u64>().is_ok(), "{}", row.number);
            let unit = match row.prefix {
                "R" => "ohm",
                "C" => "f",
                "=" => "",
                other => panic!("{other}"),
            };
            if !unit.is_empty() {
                assert!(parse_value(row.what, unit).is_some(), "{}", row.what);
            }
            assert!(seen.insert((row.prefix, row.footprint, row.what)));
        }
        let lines = TABLE.lines().filter(|l| !l.is_empty());
        assert_eq!(seen.len(), lines.filter(|l| !l.starts_with('#')).count());
    }

    #[test]
    fn a_plain_part_is_found_by_its_value_however_written() {
        let r = part("R", "0805", "");
        for value in ["10kΩ", "10k", "10000", "10 kΩ"] {
            assert_eq!(number(&r, value), "C17414", "{value}");
        }
        assert_eq!(number(&r, "0Ω"), "C17477");
        assert_eq!(number(&part("C", "0805", ""), "0.1u"), "C49678");
        assert_eq!(number(&r, "10.7k"), "");
        assert_eq!(number(&r, ""), "");
        assert_eq!(number(&part("R", "Axial 6.3x2.5", ""), "10k"), "");
        assert_eq!(number(&part("L", "0805", ""), "10u"), "");
    }

    #[test]
    fn a_part_with_a_maker_or_name_is_not_just_any() {
        let mut r = part("R", "0805", "");
        r.manufacturer = "Vishay".into();
        assert_eq!(number(&r, "10k"), "");
        assert_eq!(number(&part("R", "0805", "Shunt"), "10k"), "");
    }

    #[test]
    fn a_chip_is_found_by_its_name_in_its_package() {
        assert_eq!(number(&part("U", "SOIC-8", "NE555"), ""), "C7593");
        assert_eq!(number(&part("U", "DIP-8", "NE555"), ""), "");
        assert_eq!(number(&part("D", "0603", ""), "LED Red"), "C2286");
    }

    #[test]
    fn the_parts_own_number_wins() {
        let mut r = part("R", "0805", "");
        r.set_field("LCSC", "C1");
        assert_eq!(number(&r, "10k"), "C1");
        r.fields[0].value.clear();
        assert_eq!(number(&r, "10k"), "");
    }
}
