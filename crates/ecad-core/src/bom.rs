//! Bill of materials: one row per distinct part, value and footprint.

use std::collections::{BTreeMap, HashSet};

use crate::model::Drawing;
use crate::units::group_id;

/// One line of a bill of materials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BomRow {
    /// Reference designators sharing this value and footprint, e.g. `R1`, `R2`.
    pub references: Vec<String>,
    pub value: String,
    pub footprint: String,
    /// Part number / name, e.g. `BC817`.
    pub part: String,
}

impl BomRow {
    pub fn quantity(&self) -> usize {
        self.references.len()
    }
}

pub struct Bom;

impl Bom {
    /// Group the drawing's components by (part, value, footprint), across
    /// pages: those fitted in the variant chosen, with its values.
    pub fn rows(drawing: &Drawing) -> Vec<BomRow> {
        let mut groups: BTreeMap<(String, String, String), Vec<String>> = BTreeMap::new();
        // The units of a multi-unit part are one component: one reference.
        let mut seen: HashSet<uuid::Uuid> = HashSet::new();
        for page in &drawing.pages {
            for part in &page.parts {
                let Some(info) = part.info.as_ref() else {
                    continue;
                };
                if !seen.insert(group_id(part)) {
                    continue;
                }
                // The variant chosen says what's fitted, and its values.
                if !crate::variants::fitted(drawing, part) {
                    continue;
                }
                let key = (
                    info.name.clone(),
                    crate::variants::value(drawing, part),
                    info.footprint.clone(),
                );
                groups.entry(key).or_default().push(info.reference());
            }
        }
        let mut rows: Vec<BomRow> = groups
            .into_iter()
            .map(|((part, value, footprint), mut references)| {
                references.sort_by(|a, b| natural_cmp(a, b));
                BomRow {
                    references,
                    value,
                    footprint,
                    part,
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            natural_cmp(&a.part, &b.part)
                .then_with(|| a.value.cmp(&b.value))
                .then_with(|| a.footprint.cmp(&b.footprint))
        });
        rows
    }

    /// A CSV bill of materials with a header row.
    pub fn csv(drawing: &Drawing) -> String {
        let mut out = String::from("Quantity,Reference(s),Value,Footprint,Part\n");
        for row in Self::rows(drawing) {
            out.push_str(&format!(
                "{},{},{},{},{}\n",
                row.quantity(),
                csv_field(&row.references.join(" ")),
                csv_field(&row.value),
                csv_field(&row.footprint),
                csv_field(&row.part),
            ));
        }
        out
    }
}

/// Quote a CSV field when it contains a comma, quote or newline.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// Order `R2` before `R10`: compare the letter prefix, then the number.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn split(s: &str) -> (&str, i64) {
        let start = s.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        let (alpha, digits) = s.split_at(start);
        (alpha, digits.parse::<i64>().unwrap_or(i64::MAX))
    }
    split(a).cmp(&split(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, Part, PartInfo};

    fn part(prefix: &str, index: i32, value: &str, footprint: &str) -> Part {
        let info = PartInfo {
            prefix: prefix.to_string(),
            index: Some(index),
            name: "Part".to_string(),
            value: value.to_string(),
            footprint: footprint.to_string(),
            ..PartInfo::default()
        };
        Part::new(Vec::new(), Some(info))
    }

    #[test]
    fn groups_equal_parts_and_orders_references() {
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![
                    part("R", 10, "10k", "0805"),
                    part("R", 2, "10k", "0805"),
                    part("C", 1, "100n", "0603"),
                ],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let rows = Bom::rows(&drawing);
        assert_eq!(rows.len(), 2);
        let resistors = rows.iter().find(|r| r.value == "10k").unwrap();
        assert_eq!(resistors.quantity(), 2);
        assert_eq!(resistors.references, vec!["R2", "R10"]);
    }

    #[test]
    fn csv_has_header_and_quotes_commas() {
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![part("R", 1, "1k, 1%", "0805")],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let csv = Bom::csv(&drawing);
        assert!(csv.starts_with("Quantity,Reference(s),Value,Footprint,Part\n"));
        assert!(csv.contains("\"1k, 1%\""));
    }

    #[test]
    fn units_of_one_part_are_one_component() {
        let group = uuid::Uuid::new_v4();
        let unit = |number| {
            let mut part = part("U", 1, "LM358", "SOIC-8");
            part.unit = Some(crate::model::Unit {
                group,
                number,
                count: 2,
                name: String::new(),
            });
            part
        };
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![unit(1), unit(2)],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let rows = Bom::rows(&drawing);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].quantity(), 1);
        assert_eq!(rows[0].references, vec!["U1"]);
    }

    #[test]
    fn groups_the_same_part_across_pages() {
        let drawing = Drawing {
            pages: vec![
                Page {
                    name: "1".into(),
                    parts: vec![part("R", 1, "10k", "0805")],
                    board: None,
                    ..Page::default()
                },
                Page {
                    name: "2".into(),
                    parts: vec![part("R", 2, "10k", "0805")],
                    board: None,
                    ..Page::default()
                },
            ],
            ..Drawing::default()
        };
        let rows = Bom::rows(&drawing);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].quantity(), 2);
        assert_eq!(rows[0].references, vec!["R1", "R2"]);
    }
}
