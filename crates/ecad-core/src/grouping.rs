//! Group and Explode: putting parts together and taking them apart.
//!
//! Explode splits a part into one part per item so that the items can be
//! edited on their own. The pieces of a part with details or a library link
//! remember them, so Group can put the part back together as it was.

use std::collections::HashSet;

use uuid::Uuid;

use crate::model::{ExplodedPart, Page, Part, Primitive};

/// Split the selected parts into one part per item, the pieces taking the
/// part's place in the drawing order. A loose single primitive (one item and
/// no library link) is left as it is.
///
/// Returns the new selection: the pieces, plus any selected parts that were
/// not exploded.
pub fn explode(page: &mut Page, ids: &HashSet<Uuid>) -> HashSet<Uuid> {
    let mut selection = ids.clone();
    for part in std::mem::take(&mut page.parts) {
        if !ids.contains(&part.id) || (part.is_primitive() && part.link.is_none()) {
            page.parts.push(part);
            continue;
        }
        selection.remove(&part.id);
        let origin = if part.info.is_some() || part.link.is_some() {
            Some(ExplodedPart {
                group: Uuid::new_v4(),
                link: part.link,
                info: part.info,
            })
        } else {
            None
        };
        for item in part.items {
            let piece = Part {
                items: vec![item],
                exploded_from: origin.clone(),
                ..Part::default()
            };
            selection.insert(piece.id);
            page.parts.push(piece);
        }
    }
    selection
}

/// Group the selected parts into one part.
///
/// If the selection is exactly the pieces of one exploded part, they go back
/// together as that part, with its details and library link, where the first
/// piece was. Otherwise two or more parts become one plain group at the top of
/// the drawing order.
///
/// Returns the new part's id, or `None` if there was nothing to group.
pub fn group(page: &mut Page, ids: &HashSet<Uuid>) -> Option<Uuid> {
    let selected: Vec<usize> = (0..page.parts.len())
        .filter(|&i| ids.contains(&page.parts[i].id))
        .collect();
    let first = *selected.first()?;
    if let Some(origin) = whole_explosion(page, &selected) {
        let mut part = Part {
            items: take_selected(page, ids),
            info: origin.info,
            link: origin.link,
            ..Part::default()
        };
        part.sync_labels();
        let id = part.id;
        page.parts.insert(first, part);
        return Some(id);
    }
    if selected.len() < 2 {
        return None;
    }
    let part = Part::new(take_selected(page, ids), None);
    let id = part.id;
    page.parts.push(part);
    Some(id)
}

/// What the selected parts were exploded from, if they are all the pieces of
/// one explosion and no piece of it is left out.
fn whole_explosion(page: &Page, selected: &[usize]) -> Option<ExplodedPart> {
    let origin = page.parts[*selected.first()?].exploded_from.as_ref()?;
    let in_group = |p: &Part| {
        p.exploded_from
            .as_ref()
            .is_some_and(|e| e.group == origin.group)
    };
    let all_pieces = selected.iter().all(|&i| in_group(&page.parts[i]));
    let none_left = page.parts.iter().filter(|&p| in_group(p)).count() == selected.len();
    if all_pieces && none_left {
        Some(origin.clone())
    } else {
        None
    }
}

/// Remove the selected parts from the page, returning their items in drawing
/// order.
fn take_selected(page: &mut Page, ids: &HashSet<Uuid>) -> Vec<Primitive> {
    let mut items = Vec::new();
    for part in std::mem::take(&mut page.parts) {
        if ids.contains(&part.id) {
            items.extend(part.items);
        } else {
            page.parts.push(part);
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Pt;
    use crate::model::{LabelField, LibraryLink, PartInfo, PrimitiveKind};

    fn line(x: f64) -> Primitive {
        Primitive::new(PrimitiveKind::Line, vec![Pt::new(x, 0.0), Pt::new(x, 10.0)])
    }

    fn loose(x: f64) -> Part {
        Part::new(vec![line(x)], None)
    }

    fn resistor() -> Part {
        let mut label = Primitive::new(PrimitiveKind::Text, vec![Pt::new(0.0, 20.0)]);
        label.field = Some(LabelField::Value);
        label.text = "old".into();
        let info = PartInfo {
            prefix: "R".into(),
            index: Some(3),
            value: "10k".into(),
            ..PartInfo::default()
        };
        Part {
            items: vec![line(0.0), line(5.0), label],
            info: Some(info),
            link: Some(LibraryLink::new(
                "Passive/Resistor.ecad",
                Pt::new(100.0, 50.0),
            )),
            ..Part::default()
        }
    }

    fn page(parts: Vec<Part>) -> Page {
        let mut page = Page::new("1");
        page.parts = parts;
        page
    }

    fn ids_of(parts: &[Part]) -> HashSet<Uuid> {
        parts.iter().map(|p| p.id).collect()
    }

    #[test]
    fn explode_splits_a_part_into_pieces_that_remember_it() {
        let r = resistor();
        let mut page = page(vec![r.clone()]);
        let selection = explode(&mut page, &HashSet::from([r.id]));
        assert_eq!(page.parts.len(), 3);
        assert_eq!(selection, ids_of(&page.parts));
        let group = page.parts[0].exploded_from.as_ref().unwrap().group;
        for (piece, item) in page.parts.iter().zip(&r.items) {
            assert_eq!(piece.items, vec![item.clone()]);
            assert!(piece.info.is_none() && piece.link.is_none());
            let origin = piece.exploded_from.as_ref().unwrap();
            assert_eq!(origin.group, group);
            assert_eq!(origin.info, r.info);
            assert_eq!(origin.link, r.link);
        }
    }

    #[test]
    fn explode_keeps_the_drawing_order() {
        let (a, r, b) = (loose(-10.0), resistor(), loose(20.0));
        let mut page = page(vec![a.clone(), r.clone(), b.clone()]);
        let selection = explode(&mut page, &HashSet::from([r.id, b.id]));
        assert_eq!(page.parts.len(), 5);
        assert_eq!(page.parts[0].id, a.id);
        assert_eq!(page.parts[4].id, b.id);
        let middle: Vec<_> = page.parts[1..4]
            .iter()
            .map(|p| p.items[0].clone())
            .collect();
        assert_eq!(middle, r.items);
        // The loose line stays selected; the resistor's place goes to its pieces.
        assert_eq!(selection, ids_of(&page.parts[1..]));
    }

    #[test]
    fn explode_leaves_a_loose_primitive_alone() {
        let a = loose(0.0);
        let mut page = page(vec![a.clone()]);
        let selection = explode(&mut page, &HashSet::from([a.id]));
        assert_eq!(page.parts, vec![a.clone()]);
        assert_eq!(selection, HashSet::from([a.id]));
    }

    #[test]
    fn group_of_one_explosion_restores_the_part() {
        let (a, r) = (loose(-10.0), resistor());
        let mut page = page(vec![a.clone(), r.clone()]);
        let pieces = explode(&mut page, &HashSet::from([r.id]));
        let id = group(&mut page, &pieces).unwrap();
        assert_eq!(page.parts.len(), 2);
        assert_eq!(page.parts[0].id, a.id);
        let part = &page.parts[1];
        assert_eq!(part.id, id);
        assert_eq!(part.items[..2], r.items[..2]);
        assert_eq!(part.info, r.info);
        assert_eq!(part.link, r.link);
        assert!(part.exploded_from.is_none());
        assert_eq!(part.items[2].text, "10k");
    }

    #[test]
    fn group_of_unrelated_parts_is_one_plain_part() {
        let (a, r, b) = (loose(-10.0), resistor(), loose(20.0));
        let mut page = page(vec![a.clone(), r, b.clone()]);
        let ids = HashSet::from([a.id, page.parts[1].id]);
        let id = group(&mut page, &ids).unwrap();
        assert_eq!(page.parts.len(), 2);
        assert_eq!(page.parts[0].id, b.id);
        let part = &page.parts[1];
        assert_eq!(part.id, id);
        assert_eq!(part.items.len(), 4);
        assert_eq!(part.items[0], a.items[0]);
        assert!(part.info.is_none() && part.link.is_none() && part.exploded_from.is_none());
    }

    #[test]
    fn group_of_part_of_an_explosion_is_a_plain_group() {
        let r = resistor();
        let mut page = page(vec![r.clone()]);
        explode(&mut page, &HashSet::from([r.id]));
        let two = ids_of(&page.parts[..2]);
        let id = group(&mut page, &two).unwrap();
        assert_eq!(page.parts.len(), 2);
        let part = &page.parts[1];
        assert_eq!(part.id, id);
        assert_eq!(part.items, r.items[..2]);
        assert!(part.info.is_none() && part.link.is_none() && part.exploded_from.is_none());
        // The piece left out still remembers the resistor.
        assert!(page.parts[0].exploded_from.is_some());
    }

    #[test]
    fn group_of_one_part_does_nothing() {
        let (a, r) = (loose(0.0), resistor());
        let mut page = page(vec![a.clone(), r.clone()]);
        assert_eq!(group(&mut page, &HashSet::from([r.id])), None);
        assert_eq!(group(&mut page, &HashSet::new()), None);
        assert_eq!(page.parts, vec![a, r]);
    }
}
