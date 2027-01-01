//! Turning drawing on the sheet into a library part: giving a group its own
//! details (so it has a reference, value, footprint…), the definition that
//! is saved to the library for it, and redrawing the other copies of a
//! library part when it is saved again, and telling which copies are
//! behind the library (`copies_behind`) or linked to a part it no longer
//! has (`links_missing`).
//!
//! A library part is drawn about its own origin, which is where it lands on
//! the grid when placed, so the definition is the part moved to put its
//! reference point (its first pin, or its first item's first point) on the
//! origin.

use crate::geometry::Pt;
use uuid::Uuid;

use crate::model::{unit_letter, Drawing, Page, Part, PartInfo, Unit, UnitDrawing};
use crate::primitive::{Extent, Transform};

/// Give a group of drawing (a part with no details) the details of a part,
/// so it can be numbered, labelled and saved. Returns false, changing
/// nothing, if it already has details or is a single primitive.
pub fn make_part(part: &mut Part) -> bool {
    if part.info.is_some() || part.items.len() < 2 {
        return false;
    }
    part.info = Some(PartInfo::default());
    part.exploded_from = None;
    part.grouped_from.clear();
    part.grouped_placements.clear();
    part.sync_labels();
    true
}

/// The library definition of `part`, and where its origin is on the sheet
/// (its reference point on the grid of `pitch`), for linking the part on the
/// sheet to the saved file.
///
/// The definition has no reference number (placed copies get the next free
/// one), and no library link or record of what it was exploded from.
pub fn library_definition(part: &Part, pitch: f64) -> (Part, Pt) {
    let origin = part.reference_point().snapped(pitch);
    let mut definition = Part::new(part.items.clone(), part.info.clone());
    definition.move_by(-origin);
    if let Some(info) = definition.info.as_mut() {
        info.index = None;
    }
    definition.sync_labels();
    (definition, origin)
}

/// Redraw every copy of library part `path` (other than `except`, the part
/// it was just saved from) from its new `definition`: each copy keeps where
/// it is, its turn and mirroring, and its own details (reference, value…),
/// which its labels show. Returns how many copies were redrawn.
pub fn refresh_copies(drawing: &mut Drawing, path: &str, definition: &Part, except: Uuid) -> usize {
    let mut redrawn = 0;
    for page in &mut drawing.pages {
        for part in page.parts.iter_mut().filter(|p| p.id != except) {
            let Some(link) = part.link.as_ref().filter(|link| link.path == path) else {
                continue;
            };
            let number = crate::units::number(part);
            let source = if definition.units.is_empty() {
                &definition.items
            } else {
                if number > definition.unit_count() {
                    continue;
                }
                definition.unit_items(number)
            };
            let mut items: Vec<_> = source.iter().map(|item| link.apply(item)).collect();
            crate::no_connect::keep_marks(&part.items, &mut items);
            crate::swaps::keep_swaps(&part.items, &mut items);
            part.items = items;
            if definition.is_multi_unit() {
                let id = part.id;
                let unit = part.unit.get_or_insert_with(|| Unit {
                    group: id,
                    number: number as u8,
                    count: definition.unit_count() as u8,
                    name: definition.unit_name(number),
                });
                unit.count = definition.unit_count() as u8;
                unit.name = definition.unit_name(number);
            } else {
                part.unit = None;
            }
            if part.info.is_none() {
                part.info = definition.info.clone();
            }
            // Interfaces declared on the library part reach copies that
            // declare none of their own.
            if let (Some(info), Some(from)) = (part.info.as_mut(), definition.info.as_ref()) {
                if info.ports.is_empty() && !from.ports.is_empty() {
                    info.ports = from.ports.clone();
                }
                // So does what its datasheet says.
                if info.facts.is_empty() && !from.facts.is_empty() {
                    info.facts = from.facts.clone();
                }
                // And which pins can trade places.
                if info.swaps.is_empty() && !from.swaps.is_empty() {
                    info.swaps = from.swaps.clone();
                }
            }
            part.sync_labels();
            redrawn += 1;
        }
    }
    redrawn
}

/// How many of the drawing's copies of library part `path` its library
/// `definition` would redraw differently: their drawing, not where their
/// labels are. Those copies are behind the library.
pub fn copies_behind(drawing: &Drawing, path: &str, definition: &Part) -> usize {
    let drawn = |part: &Part| -> Vec<crate::model::Primitive> {
        part.items
            .iter()
            .filter(|item| item.field.is_none())
            .cloned()
            .collect()
    };
    drawing
        .pages
        .iter()
        .flat_map(|page| &page.parts)
        .filter(|part| part.link.as_ref().is_some_and(|link| link.path == path))
        .filter(|part| {
            let mut alone = Drawing {
                pages: vec![Page {
                    parts: vec![(*part).clone()],
                    ..Page::new("")
                }],
                ..Drawing::default()
            };
            refresh_copies(&mut alone, path, definition, Uuid::nil());
            let (was, now) = (drawn(part), drawn(&alone.pages[0].parts[0]));
            was.len() != now.len()
                || !was
                    .iter()
                    .zip(&now)
                    .all(|(a, b)| crate::part_store::close(a, b))
        })
        .count()
}

/// The library parts the drawing's copies are linked to that aren't in the
/// library (`library`, its parts' paths): the copies keep working, drawn
/// as they are.
pub fn links_missing(drawing: &Drawing, library: &[&str]) -> Vec<String> {
    let mut missing: Vec<String> = drawing
        .pages
        .iter()
        .flat_map(|page| &page.parts)
        .filter_map(|part| part.link.as_ref())
        .map(|link| link.path.clone())
        .filter(|path| !library.contains(&path.as_str()))
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

/// Library part `definition` laid out on an editing sheet with its origin
/// at `at`: a fresh copy with the same details, not linked to the library.
/// For a multi-unit part this is its first unit; use [`for_editing_units`] to
/// edit every unit.
pub fn for_editing(definition: &Part, at: Pt) -> Part {
    let mut part = Part::new(definition.unit_items(1).to_vec(), definition.info.clone());
    part.move_by(at);
    part
}

/// Every unit of library part `definition` laid out on an editing sheet,
/// side by side and centred on `at`, each with the same details and its own
/// unit marker. One part for an ordinary part.
pub fn for_editing_units(definition: &Part, at: Pt) -> Vec<Part> {
    if !definition.is_multi_unit() {
        return vec![for_editing(definition, at)];
    }
    let group = Uuid::new_v4();
    let count = definition.unit_count();
    let mut parts: Vec<Part> = (1..=count)
        .map(|number| {
            let mut part = Part::new(
                definition.unit_items(number).to_vec(),
                definition.info.clone(),
            );
            part.unit = Some(Unit {
                group,
                number: number as u8,
                count: count as u8,
                name: definition.unit_name(number),
            });
            part.sync_labels();
            part
        })
        .collect();
    // Lay them left to right, centred on `at`, with a gap between.
    let gap = 20.0;
    let widths: Vec<f64> = parts.iter().map(|part| part.bounds().w).collect();
    let total: f64 = widths.iter().sum::<f64>() + gap * count.saturating_sub(1) as f64;
    let mut x = at.x - total / 2.0;
    for (part, width) in parts.iter_mut().zip(widths) {
        let bounds = part.bounds();
        part.move_by(Pt::new(x - bounds.x, at.y - bounds.center().y));
        x += width + gap;
    }
    parts
}

/// The multi-unit library definition made from an editing sheet's `parts`:
/// each unit's drawing (and anything drawn loose, which joins the first unit)
/// put back on its own origin. `None` if no part carries a unit marker.
pub fn library_definition_units(parts: &[Part], pitch: f64) -> Option<Part> {
    use std::collections::BTreeMap;

    let unit_of = |part: &Part| {
        part.unit.clone().or_else(|| {
            part.exploded_from
                .as_ref()
                .and_then(|from| from.unit.clone())
        })
    };
    let mut by_unit: BTreeMap<u8, Vec<&Part>> = BTreeMap::new();
    let mut loose: Vec<&Part> = Vec::new();
    for part in parts {
        match unit_of(part) {
            Some(unit) => by_unit.entry(unit.number).or_default().push(part),
            None => loose.push(part),
        }
    }
    let first = *by_unit.keys().next()?;
    let info_of = |part: &Part| {
        part.info
            .clone()
            .or_else(|| part.exploded_from.as_ref()?.info.clone())
    };
    let mut info = parts
        .iter()
        .filter(|part| unit_of(part).is_some())
        .find_map(info_of)
        .or_else(|| parts.iter().find_map(info_of))
        .unwrap_or_default();
    info.index = None;

    let mut units: Vec<UnitDrawing> = Vec::new();
    for (number, mut members) in by_unit {
        if number == first {
            members.extend(loose.iter().copied());
        }
        let name = members
            .iter()
            .find_map(|part| unit_of(part))
            .map(|unit| unit.label())
            .unwrap_or_else(|| unit_letter(number));
        let mut items: Vec<_> = members
            .iter()
            .flat_map(|part| part.items.iter().cloned())
            .collect();
        let probe = Part::new(items.clone(), Some(info.clone()));
        let origin = probe.reference_point().snapped(pitch);
        for item in &mut items {
            item.move_by(-origin);
        }
        units.push(UnitDrawing { name, items });
    }

    // Library definitions are unnumbered: each unit's labels read U?A, U?B…
    let count = units.len();
    for (index, unit) in units.iter_mut().enumerate() {
        let mut probe = Part::new(std::mem::take(&mut unit.items), Some(info.clone()));
        probe.unit = Some(Unit {
            group: Uuid::nil(),
            number: index as u8 + 1,
            count: count as u8,
            name: unit.name.clone(),
        });
        probe.sync_labels();
        unit.items = probe.items;
    }

    let mut definition = if units.len() == 1 {
        let mut definition = Part::new(units.remove(0).items, Some(info));
        definition.sync_labels();
        definition
    } else {
        let mut definition = Part::new(units[0].items.clone(), Some(info));
        definition.units = units;
        definition
    };
    definition.link = None;
    definition.exploded_from = None;
    definition.unit = None;
    Some(definition)
}

/// The one part to save from an editing sheet's `parts`: the first with
/// details, with every other part's drawing added to it (anything drawn
/// alongside). `None` if no part has details.
pub fn merge_parts(parts: &[Part]) -> Option<Part> {
    let base = parts.iter().position(|p| p.info.is_some())?;
    let mut merged = parts[base].clone();
    for (i, part) in parts.iter().enumerate() {
        if i != base {
            merged.items.extend(part.items.iter().cloned());
        }
    }
    Some(merged)
}

/// A file name (without extension) for saving `part`: its name, else its
/// prefix, with anything that cannot go in a file name replaced.
pub fn file_name(part: &Part) -> String {
    let info = part.info.clone().unwrap_or_default();
    let name = [info.name.trim(), info.prefix.trim()]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or("Part");
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.+()".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edited_part_takes_in_whatever_was_drawn_beside_it() {
        use crate::model::{Primitive, PrimitiveKind};
        let pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
        let library = Part::new(vec![pin], Some(PartInfo::default()));
        let placed = for_editing(&library, Pt::new(200.0, 150.0));
        assert_eq!(placed.items[0].points[0], Pt::new(200.0, 150.0));
        assert!(placed.link.is_none() && placed.info.is_some());
        let line = Part::new(
            vec![Primitive::new(
                PrimitiveKind::Line,
                vec![Pt::new(0.0, 0.0), Pt::new(1.0, 0.0)],
            )],
            None,
        );
        let merged = merge_parts(&[line.clone(), placed.clone()]).unwrap();
        assert_eq!(merged.id, placed.id);
        assert_eq!(merged.items.len(), 2);
        assert!(merge_parts(&[line]).is_none());
    }
    use crate::model::{Primitive, PrimitiveKind};

    fn group() -> Part {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(42.0, 31.0)]);
        pin.radius = 10.0;
        let line = Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(50.0, 30.0), Pt::new(60.0, 30.0)],
        );
        Part::new(vec![pin, line], None)
    }

    #[test]
    fn a_group_becomes_a_part_once() {
        let mut part = group();
        assert!(make_part(&mut part));
        assert_eq!(part.info.as_ref().map(|i| i.reference()), Some("U?".into()));
        assert!(!make_part(&mut part));
        let mut single = Part::new(vec![group().items[1].clone()], None);
        assert!(!make_part(&mut single));
    }

    #[test]
    fn the_definition_sits_on_its_first_pin_without_a_number() {
        let mut part = group();
        make_part(&mut part);
        if let Some(info) = part.info.as_mut() {
            info.index = Some(3);
            info.name = "LM358".into();
        }
        let (definition, origin) = library_definition(&part, 10.0);
        assert_eq!(origin, Pt::new(40.0, 30.0));
        assert_eq!(definition.items[0].points[0], Pt::new(2.0, 1.0));
        assert_eq!(definition.items[1].points[1], Pt::new(20.0, 0.0));
        assert_eq!(definition.info.as_ref().and_then(|i| i.index), None);
        assert_eq!(definition.link, None);
        assert_eq!(part.items[0].points[0], Pt::new(42.0, 31.0));
    }

    #[test]
    fn copies_of_an_updated_part_are_redrawn_where_they_are() {
        use crate::model::{LibraryLink, Page};
        let mut part = group();
        make_part(&mut part);
        let (old, _) = library_definition(&part, 10.0);
        let place = |at: Pt, index: i32| {
            let link = LibraryLink::new("ICs/X.ecadpart", at);
            let mut copy = Part::new(
                old.items.iter().map(|i| link.apply(i)).collect(),
                old.info.clone(),
            );
            if let Some(info) = copy.info.as_mut() {
                info.index = Some(index);
            }
            copy.link = Some(link);
            copy
        };
        let edited = place(Pt::new(100.0, 100.0), 1);
        let other = place(Pt::new(200.0, 50.0), 2);
        let mut unrelated = place(Pt::ORIGIN, 3);
        if let Some(link) = unrelated.link.as_mut() {
            link.path = "ICs/Y.ecadpart".into();
        }
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![edited.clone(), other];
        drawing.pages.push(Page {
            parts: vec![unrelated],
            ..Page::new("Sheet 2")
        });

        // The edited part gains a line, and is saved over the library part.
        let mut changed = edited.clone();
        changed.items.push(Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(100.0, 90.0), Pt::new(110.0, 90.0)],
        ));
        // And declares an interface, which reaches the copy with none.
        changed.info.as_mut().unwrap().ports = vec![crate::model::Port {
            name: "I2C".into(),
            kind: "I2C".into(),
            pins: Vec::new(),
        }];
        let (new, _) = library_definition(&changed, 10.0);
        let redrawn = refresh_copies(&mut drawing, "ICs/X.ecadpart", &new, edited.id);
        assert_eq!(redrawn, 1);
        let other = &drawing.pages[0].parts[1];
        assert_eq!(other.info.as_ref().unwrap().ports.len(), 1);
        assert_eq!(other.items.len(), 3);
        assert_eq!(other.items[2].points[0], Pt::new(200.0, 40.0));
        assert_eq!(other.info.as_ref().and_then(|i| i.index), Some(2));
        assert_eq!(drawing.pages[0].parts[0].items.len(), 2);
        assert_eq!(drawing.pages[1].parts[0].items.len(), 2);
    }

    #[test]
    fn multi_unit_parts_edit_and_save_unit_by_unit() {
        let pin = |number, x| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, 0.0)]);
            pin.number = number;
            pin
        };
        let info = PartInfo {
            prefix: "U".into(),
            name: "LM358".into(),
            ..PartInfo::default()
        };
        let mut definition = Part::new(vec![pin(1, 0.0)], Some(info));
        definition.units = vec![
            UnitDrawing {
                name: "A".into(),
                items: vec![pin(1, 0.0)],
            },
            UnitDrawing {
                name: "B".into(),
                items: vec![pin(2, 10.0)],
            },
        ];
        definition.items = definition.units[0].items.clone();

        let parts = for_editing_units(&definition, Pt::new(200.0, 150.0));
        assert_eq!(parts.len(), 2);
        let group = parts[0].unit.as_ref().unwrap().group;
        assert_eq!(parts[0].unit.as_ref().unwrap().number, 1);
        assert_eq!(parts[1].unit.as_ref().unwrap().number, 2);
        assert_eq!(parts[1].unit.as_ref().unwrap().group, group);
        assert_eq!(parts[1].unit.as_ref().unwrap().label(), "B");

        let saved = library_definition_units(&parts, 10.0).unwrap();
        assert_eq!(saved.unit_count(), 2);
        assert_eq!(saved.unit_name(1), "A");
        assert_eq!(saved.unit_name(2), "B");
        assert_eq!(saved.info.as_ref().and_then(|info| info.index), None);
        assert!(saved.unit.is_none());
        assert_eq!(saved.items, saved.unit_items(1));
    }

    #[test]
    fn copies_of_a_multi_unit_part_redraw_their_own_unit() {
        use crate::model::LibraryLink;

        let pin = |number, x| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, 0.0)]);
            pin.number = number;
            pin
        };
        let mut definition = Part::new(
            vec![pin(1, 0.0)],
            Some(PartInfo {
                prefix: "U".into(),
                ..PartInfo::default()
            }),
        );
        definition.units = vec![
            UnitDrawing {
                name: "A".into(),
                items: vec![pin(1, 0.0)],
            },
            UnitDrawing {
                name: "B".into(),
                items: vec![pin(2, 10.0)],
            },
        ];
        definition.items = definition.units[0].items.clone();

        let group = Uuid::new_v4();
        let place = |number: usize, at: Pt| {
            let link = LibraryLink::new("ICs/Dual.ecadpart", at);
            let mut part = Part::new(
                definition
                    .unit_items(number)
                    .iter()
                    .map(|item| link.apply(item))
                    .collect(),
                definition.info.clone(),
            );
            part.link = Some(link);
            part.unit = Some(Unit {
                group,
                number: number as u8,
                count: 2,
                name: definition.unit_name(number),
            });
            part
        };
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![
            place(1, Pt::new(100.0, 100.0)),
            place(2, Pt::new(200.0, 100.0)),
        ];

        let mut changed = definition.clone();
        changed.units[1].items.push(Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(20.0, 0.0), Pt::new(30.0, 0.0)],
        ));
        let redrawn = refresh_copies(&mut drawing, "ICs/Dual.ecadpart", &changed, Uuid::nil());
        assert_eq!(redrawn, 2);
        assert_eq!(drawing.pages[0].parts[0].items.len(), 1);
        assert_eq!(drawing.pages[0].parts[1].items.len(), 2);
        assert_eq!(
            drawing.pages[0].parts[1].items[1].points[0],
            Pt::new(220.0, 100.0)
        );
    }

    #[test]
    fn file_names_come_from_the_name_and_are_safe() {
        let mut part = group();
        assert_eq!(file_name(&part), "U");
        make_part(&mut part);
        if let Some(info) = part.info.as_mut() {
            info.name = "TL072 / dual".into();
        }
        assert_eq!(file_name(&part), "TL072 - dual");
    }
}
