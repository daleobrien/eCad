//! Turning drawing on the sheet into a library part: giving a group its own
//! details (so it has a reference, value, footprint…), and the definition
//! that is saved to the library for it.
//!
//! A library part is drawn about its own origin, which is where it lands on
//! the grid when placed, so the definition is the part moved to put its
//! reference point (its first pin, or its first item's first point) on the
//! origin.

use crate::geometry::Pt;
use crate::model::{Part, PartInfo};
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
