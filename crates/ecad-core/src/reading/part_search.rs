//! Searching the parts library by what a part is, not only its file's name:
//! its folders, name, value, description and maker. And passives by value:
//! `4.7k 0603` finds no file, so the plain 0603 resistor is offered with
//! 4.7 kΩ filled in ([`Query::offers`]).
//!
//! A value's unit says what it's a value of (`4k7`, `10R`, `100nF`, `10uH`).
//! Without one, k and M are resistors, and p, n and u capacitors, or
//! inductors where the other words ask for one (`10u inductor`). A bare
//! number is only text: `100` might be anything.
//!
//! The app shows what's found in `sheet_view/library_search.rs`.

use crate::knowledge::{parse_value, show_value};
use crate::model::Part;

/// The footprints a value is offered in, the one to offer first at the front:
/// 0805, then the easier to solder by hand, and those on legs.
const SIZES: [&str; 10] = [
    "0805",
    "1206",
    "0603",
    "Axial 6.3x2.5",
    "Ceramic 5mm",
    "Ceramic 2.5mm",
    "0402",
    "1210",
    "2512",
    "0201",
];

/// What a value can be of.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Kind {
    Resistor,
    Capacitor,
    Inductor,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Resistor, Kind::Capacitor, Kind::Inductor];

    fn prefix(self) -> &'static str {
        match self {
            Kind::Resistor => "R",
            Kind::Capacitor => "C",
            Kind::Inductor => "L",
        }
    }

    /// Its unit, as [`parse_value`] takes it and as it's shown.
    fn unit(self) -> (&'static str, &'static str) {
        match self {
            Kind::Resistor => ("ohm", "Ω"),
            Kind::Capacitor => ("f", "F"),
            Kind::Inductor => ("h", "H"),
        }
    }

    /// `value` as the library writes it: "4.7kΩ".
    fn show(self, value: f64) -> String {
        let unit = self.unit().1;
        if value == 0.0 {
            return format!("0{unit}");
        }
        show_value(value, unit).replace(' ', "")
    }
}

/// `text` as it's compared: lower case, with every micro sign a u.
pub fn fold(text: &str) -> String {
    text.chars().flat_map(fold_char).collect()
}

/// [`fold`], a letter at a time.
pub fn fold_char(c: char) -> impl Iterator<Item = char> {
    let c = match c {
        'µ' | 'μ' => 'u',
        c => c,
    };
    c.to_lowercase()
}

/// What a library part is searched by.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Its path, name, value, description and maker, folded.
    text: String,
    /// The value it has, if it's a passive with one.
    value: Option<(Kind, f64)>,
    /// The footprint it comes in, if any value could be put on it: it says
    /// nothing of one maker's part.
    plain: Option<&'static str>,
}

impl Entry {
    /// `path` is the part's, within the library and without its extension;
    /// `part` is `None` if its file couldn't be read.
    pub fn new(path: &str, part: Option<&Part>) -> Entry {
        let Some(info) = part.and_then(|part| part.info.as_ref()) else {
            return Entry {
                text: fold(path),
                value: None,
                plain: None,
            };
        };
        let words = [
            path,
            &info.name,
            &info.value,
            &info.description,
            &info.manufacturer,
        ];
        let kind = Kind::ALL.into_iter().find(|k| k.prefix() == info.prefix);
        let value = kind.and_then(|k| Some((k, parse_value(&info.value, k.unit().0)?)));
        let plain = info.name.is_empty()
            && info.manufacturer.is_empty()
            && info.datasheet.is_empty()
            && info.fields.is_empty();
        let size = SIZES.into_iter().find(|size| *size == info.footprint);
        Entry {
            // A line each, so no word is found across two of them.
            text: fold(&words.join("\n")),
            value,
            plain: size.filter(|_| plain && value.is_some()),
        }
    }
}

/// A plain part to be given the value typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Which of the entries.
    pub index: usize,
    /// The value to give it, as the library writes values.
    pub value: String,
}

#[derive(Debug)]
enum Word {
    Text(String),
    Value {
        /// As typed, in one or two words: `10`, `uf`.
        typed: Vec<String>,
        /// What it could be a value of, the likeliest first.
        of: Vec<(Kind, f64)>,
    },
}

/// What was typed.
#[derive(Debug)]
pub struct Query {
    words: Vec<Word>,
}

impl Query {
    pub fn new(text: &str) -> Query {
        let typed: Vec<&str> = text.split_whitespace().collect();
        let mut words = Vec::new();
        let mut at = 0;
        while at < typed.len() {
            let word = typed[at];
            // `10 uF`, the unit a word of its own.
            let unit = typed.get(at + 1).filter(|next| {
                word.parse::<f64>().is_ok() && next.starts_with(|c: char| !c.is_ascii_digit())
            });
            let joined = unit.map(|unit| (values(&format!("{word}{unit}")), *unit));
            match joined {
                Some((of, unit)) if !of.is_empty() => {
                    let typed = vec![fold(word), fold(unit)];
                    words.push(Word::Value { typed, of });
                    at += 2;
                    continue;
                }
                _ => {}
            }
            let of = values(word);
            words.push(match of.is_empty() {
                true => Word::Text(fold(word)),
                false => Word::Value {
                    typed: vec![fold(word)],
                    of,
                },
            });
            at += 1;
        }
        Query { words }
    }

    /// Whether `entry` has every word: anywhere in what it says, or for a
    /// value, as its own (`4k7` finds 4.7kΩ).
    pub fn matches(&self, entry: &Entry) -> bool {
        self.words.iter().all(|word| match word {
            Word::Text(text) => entry.text.contains(text.as_str()),
            Word::Value { typed, of } => {
                typed.iter().all(|word| entry.text.contains(word.as_str()))
                    || of.iter().any(|value| has(entry, *value))
            }
        })
    }

    /// The plain parts of `entries` that could have the value typed, one for
    /// each size, that match the other words. None without a value typed, or
    /// with two.
    pub fn offers(&self, entries: &[Entry]) -> Vec<Offer> {
        let mut values = self.words.iter().filter_map(|word| match word {
            Word::Value { of, .. } => Some(of),
            Word::Text(_) => None,
        });
        let (Some(of), None) = (values.next(), values.next()) else {
            return Vec::new();
        };
        let fits = |entry: &Entry| {
            self.words.iter().all(|word| match word {
                Word::Text(text) => entry.text.contains(text.as_str()),
                Word::Value { .. } => true,
            })
        };
        for &(kind, value) in of {
            let found = SIZES.into_iter().filter_map(|size| {
                let mut plain = entries.iter().enumerate().filter(|(_, entry)| {
                    entry.plain == Some(size)
                        && entry.value.is_some_and(|(k, _)| k == kind)
                        && fits(entry)
                });
                let first = plain.next()?;
                // The one with that very value, where there is one.
                let index = std::iter::once(first)
                    .chain(plain)
                    .find(|(_, entry)| has(entry, (kind, value)))
                    .map_or(first.0, |(index, _)| index);
                Some(Offer {
                    index,
                    value: kind.show(value),
                })
            });
            let found: Vec<Offer> = found.collect();
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }
}

/// Whether `entry` has that value, to a part in a million.
fn has(entry: &Entry, (kind, value): (Kind, f64)) -> bool {
    entry
        .value
        .is_some_and(|(k, v)| k == kind && (v - value).abs() <= v.abs() * 1e-6)
}

/// What `word` could be a value of, the likeliest first.
fn values(word: &str) -> Vec<(Kind, f64)> {
    if !word.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return Vec::new();
    }
    let lower = word.to_lowercase();
    let letters: String = lower
        .chars()
        .filter(|c| !c.is_ascii_digit() && *c != '.')
        .collect();
    // `4k7` has a digit or two after the letter; `2n7002` is a transistor.
    let last = lower.rfind(|c: char| !c.is_ascii_digit());
    if last.is_some_and(|at| lower[at..].chars().skip(1).count() > 2) {
        return Vec::new();
    }
    let kinds: &[Kind] = match letters.as_str() {
        "k" | "r" => &[Kind::Resistor],
        // A small m would be milliohms, which nobody types bare.
        "m" if word.contains('M') => &[Kind::Resistor],
        "p" | "n" | "u" | "µ" | "μ" => &[Kind::Capacitor, Kind::Inductor],
        _ if ["ω", "ohm", "ohms"].iter().any(|u| letters.ends_with(u)) => &[Kind::Resistor],
        "kr" => &[Kind::Resistor],
        "f" | "pf" | "nf" | "uf" | "µf" | "μf" | "mf" => &[Kind::Capacitor],
        "h" | "nh" | "uh" | "µh" | "μh" | "mh" => &[Kind::Inductor],
        _ => return Vec::new(),
    };
    let read = |kind: &Kind| Some((*kind, parse_value(word, kind.unit().0)?));
    kinds.iter().filter_map(read).collect()
}

/// `part` with `value`, and its label showing it.
pub fn give_value(part: &mut Part, value: &str) {
    if let Some(info) = part.info.as_mut() {
        info.value = value.to_string();
    }
    part.sync_labels();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PartInfo;

    fn entry(path: &str, prefix: &str, value: &str, size: &str, description: &str) -> Entry {
        let info = PartInfo {
            prefix: prefix.into(),
            value: value.into(),
            footprint: size.into(),
            description: description.into(),
            ..PartInfo::default()
        };
        Entry::new(path, Some(&Part::new(Vec::new(), Some(info))))
    }

    fn library() -> Vec<Entry> {
        vec![
            entry("C/1nF.0402", "C", "1nF", "0402", "Capacitor"),
            entry("C/100nF.0402", "C", "100nF", "0402", "Capacitor"),
            entry("C/100µF", "C", "100µF", "Radial", "Polarised"),
            entry("L/10µH.0805", "L", "10µH", "0805", "Inductor"),
            entry("R/100kΩ.0603", "R", "100kΩ", "0603", "Resistor"),
            entry("R/100kΩ.0805", "R", "100kΩ", "0805", "Resistor"),
            entry("ICs/XIAO", "U", "", "XIAO", "Board: Bluetooth LE"),
        ]
    }

    fn offered(query: &str) -> Vec<(usize, String)> {
        let offers = Query::new(query).offers(&library());
        offers.into_iter().map(|o| (o.index, o.value)).collect()
    }

    fn found(query: &str) -> Vec<usize> {
        let (query, entries) = (Query::new(query), library());
        let of = entries.iter().enumerate();
        of.filter(|(_, e)| query.matches(e)).map(|e| e.0).collect()
    }

    #[test]
    fn a_value_is_offered_in_the_size_asked_or_0805_first() {
        assert_eq!(offered("4.7k 0603"), [(4, "4.7kΩ".into())]);
        assert_eq!(
            offered("4k7"),
            [(5, "4.7kΩ".to_string()), (4, "4.7kΩ".into())]
        );
        assert_eq!(offered("4.7k 1206"), []);
        // The part that has the value already, not the first of its size.
        assert_eq!(offered("0.1uF"), [(1, "100nF".into())]);
    }

    #[test]
    fn values_are_read_however_theyre_written() {
        for (typed, value) in [
            ("4.7K", "4.7kΩ"),
            ("4700R", "4.7kΩ"),
            ("4R7", "4.7Ω"),
            ("0R", "0Ω"),
            ("1M", "1MΩ"),
            ("1M5", "1.5MΩ"),
            ("4.7 kΩ", "4.7kΩ"),
            ("4.7kΩ", "4.7kΩ"),
            ("100 ohm", "100Ω"),
            (".5ohms", "500mΩ"),
            ("100n", "100nF"),
            ("2n2", "2.2nF"),
            ("22pf", "22pF"),
            ("1000nF", "1µF"),
            ("10u", "10µF"),
            ("10 uF", "10µF"),
            ("10µF", "10µF"),
            ("10μF", "10µF"),
            ("4.7uH", "4.7µH"),
            ("1mH", "1mH"),
            ("10u inductor", "10µH"),
        ] {
            let offers = offered(typed);
            assert!(!offers.is_empty(), "{typed}");
            assert_eq!(offers[0].1, value, "{typed}");
        }
    }

    #[test]
    fn what_isnt_a_value_offers_nothing() {
        for typed in [
            "",
            "100",
            "0603",
            "2n7002",
            "2N7002",
            "1n4148",
            "32MHz",
            "3v3",
            "1x07",
            "500mA",
            "5m",
            "74HC595",
            "4.7k 10k",
            "k",
            "4k7k",
            "4.7k relay",
        ] {
            assert_eq!(offered(typed), [], "{typed}");
        }
    }

    #[test]
    fn a_makers_own_part_isnt_given_another_value() {
        let mut part = Part::new(Vec::new(), Some(PartInfo::default()));
        let info = part.info.as_mut().unwrap();
        info.prefix = "R".into();
        info.value = "10kΩ".into();
        info.footprint = "0603".into();
        info.set_field("LCSC", "C1");
        let entry = Entry::new("Mine/10k", Some(&part));
        assert!(Query::new("10k").matches(&entry));
        assert_eq!(Query::new("4.7k").offers(&[entry]), []);
    }

    #[test]
    fn descriptions_and_values_are_searched() {
        assert_eq!(found("bluetooth"), [6]);
        assert_eq!(found("LE xiao"), [6]);
        assert_eq!(found("polarised 100uF"), [2]);
        assert_eq!(found("0.1u"), [1]);
        assert_eq!(found("100 kΩ 0805"), [5]);
        assert!(found("4.7k").is_empty());
        assert_eq!(found("").len(), 7);
        // No match runs from one of its texts into the next.
        assert!(found("0805r").is_empty());
    }

    #[test]
    fn a_part_that_cant_be_read_is_found_by_its_path() {
        let entry = Entry::new("Odd/Broken", None);
        assert!(Query::new("broken odd").matches(&entry));
    }
}
