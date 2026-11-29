//! Turning drawing on the sheet into a library part: giving a group its own
//! details (so it has a reference, value, footprint…), the definition that
//! is saved to the library for it, and redrawing the other copies of a
//! library part when it is saved again.
//!
//! A library part is drawn about its own origin, which is where it lands on
//! the grid when placed, so the definition is the part moved to put its
//! reference point (its first pin, or its first item's first point) on the
//! origin.

use crate::geometry::Pt;
use uuid::Uuid;

use crate::model::{Drawing, Part, PartInfo};
use crate::primitive::Transform;

/// Give a group of drawing (a part with no details) the details of a part,
/// so it can be numbered, labelled and saved. Returns false, changing
/// nothing, if it already has details or is a single primitive.
pub fn make_part(part: &mut Part) -> bool {
    if part.info.is_some() || part.items.len() < 2 {
        return false;
    }
    part.info = Some(PartInfo::default());
    part.exploded_from = None;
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
            let mut items: Vec<_> = definition
                .items
                .iter()
                .map(|item| link.apply(item))
                .collect();
            crate::no_connect::keep_marks(&part.items, &mut items);
            part.items = items;
            if part.info.is_none() {
                part.info = definition.info.clone();
            }
            part.sync_labels();
            redrawn += 1;
        }
    }
    redrawn
}

/// Library part `definition` laid out on an editing sheet with its origin
/// at `at`: a fresh copy with the same details, not linked to the library.
pub fn for_editing(definition: &Part, at: Pt) -> Part {
    let mut part = Part::new(definition.items.clone(), definition.info.clone());
    part.move_by(at);
    part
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
        let (new, _) = library_definition(&changed, 10.0);
        let redrawn = refresh_copies(&mut drawing, "ICs/X.ecadpart", &new, edited.id);
        assert_eq!(redrawn, 1);
        let other = &drawing.pages[0].parts[1];
        assert_eq!(other.items.len(), 3);
        assert_eq!(other.items[2].points[0], Pt::new(200.0, 40.0));
        assert_eq!(other.info.as_ref().and_then(|i| i.index), Some(2));
        assert_eq!(drawing.pages[0].parts[0].items.len(), 2);
        assert_eq!(drawing.pages[1].parts[0].items.len(), 2);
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
