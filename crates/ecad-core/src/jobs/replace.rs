//! Find and replace across a drawing's part values, references and net
//! names, shown as a plan of changes before anything changes.
//!
//! Text is replaced wherever it's found in a field ("10k" in "10k 1%"), or
//! only where it's the whole field; case is ignored unless asked. A
//! reference that wouldn't read as one afterwards (no prefix, or "R1x") is
//! left alone. Renaming a net renames each of its labels, so every page
//! follows. The units of a multi-unit part share their reference and value,
//! so each change to those is listed once and made to every unit.

use std::collections::HashSet;

use crate::geometry::Pt;
use crate::model::{Drawing, PartInfo, PrimitiveKind};
use crate::primitive::Extent;
use crate::units::group_id;
use uuid::Uuid;

/// What's searched, and how.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ReplaceOptions {
    pub values: bool,
    pub references: bool,
    pub nets: bool,
    /// Only where upper and lower case match too.
    pub match_case: bool,
    /// Only where the text is the whole field.
    pub whole: bool,
}

impl Default for ReplaceOptions {
    fn default() -> Self {
        Self {
            values: true,
            references: true,
            nets: true,
            match_case: false,
            whole: false,
        }
    }
}

/// Which field of a part changes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Changed {
    Value,
    Reference,
    /// The net label that is the part's `item`.
    Net {
        item: usize,
    },
}

/// One field changing.
#[derive(Clone, Debug, PartialEq)]
pub struct Replacement {
    pub page: usize,
    /// The part (for a multi-unit part, its first unit listed).
    pub part: Uuid,
    /// The physical part: a value or reference changes on all its units.
    pub group: Uuid,
    pub changed: Changed,
    pub from: String,
    pub to: String,
    /// Where it is, to show it.
    pub at: Pt,
}

/// The changes replacing `find` with `with` in `drawing` would make, sheet
/// by sheet. Empty when `find` is or nothing matches.
pub fn plan(
    drawing: &Drawing,
    find: &str,
    with: &str,
    options: ReplaceOptions,
) -> Vec<Replacement> {
    let mut out = Vec::new();
    if find.is_empty() {
        return out;
    }
    let replaced =
        |text: &str| replace_text(text, find, with, options).filter(|to| to.as_str() != text);
    // Physical parts whose details are already listed.
    let mut listed: HashSet<Uuid> = HashSet::new();
    for (page, sheet) in drawing.pages.iter().enumerate() {
        for part in &sheet.parts {
            let at = part.bounds().center();
            let group = group_id(part);
            let first_unit = listed.insert(group);
            let mut change = |changed: Changed, from: &str, to: String| {
                out.push(Replacement {
                    page,
                    part: part.id,
                    group,
                    changed,
                    from: from.to_string(),
                    to,
                    at,
                });
            };
            if let Some(info) = part.info.as_ref().filter(|_| first_unit) {
                if options.references {
                    let from = info.reference();
                    let readable = |to: &String| PartInfo::parse_reference(to).is_some();
                    if let Some(to) = replaced(&from).filter(readable) {
                        change(Changed::Reference, &from, to);
                    }
                }
                if options.values {
                    if let Some(to) = replaced(&info.value) {
                        change(Changed::Value, &info.value, to);
                    }
                }
            }
            if options.nets {
                for (item, p) in part.items.iter().enumerate() {
                    if p.kind != PrimitiveKind::NetLabel {
                        continue;
                    }
                    if let Some(to) = replaced(&p.text) {
                        change(Changed::Net { item }, &p.text, to);
                    }
                }
            }
        }
    }
    out
}

/// Make `replacements` (from [`plan`]) in `drawing`, labels and all.
pub fn apply(drawing: &mut Drawing, replacements: &[Replacement]) {
    for r in replacements {
        if let Changed::Net { item } = r.changed {
            let label = drawing
                .pages
                .get_mut(r.page)
                .and_then(|page| page.parts.iter_mut().find(|p| p.id == r.part))
                .and_then(|part| part.items.get_mut(item));
            if let Some(label) = label {
                label.text = r.to.clone();
            }
            continue;
        }
        // A value or reference: every unit of the physical part.
        let units = drawing
            .pages
            .iter_mut()
            .flat_map(|page| page.parts.iter_mut())
            .filter(|part| group_id(part) == r.group);
        for part in units {
            let Some(info) = part.info.as_mut() else {
                continue;
            };
            match r.changed {
                Changed::Value => info.value = r.to.clone(),
                Changed::Reference => {
                    if let Some((prefix, index)) = PartInfo::parse_reference(&r.to) {
                        info.prefix = prefix;
                        info.index = index;
                    }
                }
                Changed::Net { .. } => {}
            }
            part.sync_labels();
        }
    }
}

/// `text` with `find` replaced by `with`, or `None` if it isn't there.
fn replace_text(text: &str, find: &str, with: &str, options: ReplaceOptions) -> Option<String> {
    if options.whole {
        return matches_at(text, find, options.match_case)
            .filter(|&len| len == text.len())
            .map(|_| with.to_string());
    }
    let mut out = String::new();
    let mut found = false;
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(len) = matches_at(rest, find, options.match_case) {
            out.push_str(with);
            rest = &rest[len..];
            found = true;
        } else {
            let c = rest.chars().next().unwrap_or_default();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    found.then_some(out)
}

/// How many bytes of `text`, from its start, match `find`; `None` if they
/// don't.
fn matches_at(text: &str, find: &str, match_case: bool) -> Option<usize> {
    let mut chars = text.char_indices();
    for wanted in find.chars() {
        let (_, got) = chars.next()?;
        let same = if match_case {
            got == wanted
        } else {
            got.to_lowercase().eq(wanted.to_lowercase())
        };
        if !same {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(i, _)| i))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, Part, Primitive};

    fn options() -> ReplaceOptions {
        ReplaceOptions::default()
    }

    #[test]
    fn text_is_replaced_everywhere_in_a_field() {
        let o = options();
        assert_eq!(
            replace_text("10k 10K", "10k", "4k7", o).as_deref(),
            Some("4k7 4k7")
        );
        let cased = ReplaceOptions {
            match_case: true,
            ..o
        };
        assert_eq!(
            replace_text("10k 10K", "10k", "4k7", cased).as_deref(),
            Some("4k7 10K")
        );
        let whole = ReplaceOptions { whole: true, ..o };
        assert_eq!(replace_text("10k 1%", "10k", "4k7", whole), None);
        assert_eq!(
            replace_text("10K", "10k", "4k7", whole).as_deref(),
            Some("4k7")
        );
        assert_eq!(replace_text("µF", "µ", "u", o).as_deref(), Some("uF"));
        assert_eq!(replace_text("1nF", "µ", "u", o), None);
    }

    fn resistor(index: i32, value: &str) -> Part {
        let info = PartInfo {
            prefix: "R".into(),
            index: Some(index),
            value: value.into(),
            ..PartInfo::default()
        };
        let pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(index as f64, 0.0)]);
        Part::new(vec![pin], Some(info))
    }

    fn label(name: &str) -> Part {
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(0.0, 0.0)]);
        label.text = name.into();
        Part::new(vec![label], None)
    }

    #[test]
    fn a_multi_unit_part_is_listed_once_and_changed_on_every_unit() {
        let group = Uuid::new_v4();
        let unit = |number: u8| {
            let mut part = resistor(1, "10k");
            part.unit = Some(crate::model::Unit {
                group,
                number,
                count: 2,
                name: String::new(),
            });
            part
        };
        let mut d = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![unit(1), unit(2)],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let changes = plan(&d, "10k", "22k", options());
        assert_eq!(changes.len(), 1);
        apply(&mut d, &changes);
        assert!(d.pages[0]
            .parts
            .iter()
            .all(|part| part.info.as_ref().unwrap().value == "22k"));
    }

    #[test]
    fn values_references_and_nets_change_where_chosen() {
        let mut d = Drawing {
            pages: vec![
                Page {
                    name: "1".into(),
                    parts: vec![resistor(1, "10k"), label("SDA1")],
                    board: None,
                    ..Page::default()
                },
                Page {
                    name: "2".into(),
                    parts: vec![label("SDA1")],
                    board: None,
                    ..Page::default()
                },
            ],
            ..Drawing::default()
        };
        let changes = plan(&d, "1", "2", options());
        let shown: Vec<(&str, &str)> = changes
            .iter()
            .map(|r| (r.from.as_str(), r.to.as_str()))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("R1", "R2"),
                ("10k", "20k"),
                ("SDA1", "SDA2"),
                ("SDA1", "SDA2")
            ]
        );
        let nets_only = ReplaceOptions {
            values: false,
            references: false,
            ..options()
        };
        assert_eq!(plan(&d, "1", "2", nets_only).len(), 2);
        // A reference that wouldn't read as one stays as it is.
        assert!(plan(&d, "R", "", options()).is_empty());
        apply(&mut d, &changes);
        let info = d.pages[0].parts[0].info.as_ref().unwrap();
        assert_eq!(
            (info.reference(), info.value.as_str()),
            ("R2".into(), "20k")
        );
        assert_eq!(d.pages[1].parts[0].items[0].text, "SDA2");
    }
}
