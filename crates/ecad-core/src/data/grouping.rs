//! Group and Explode: putting parts together and taking them apart.
//!
//! Explode splits a part into one part per item so that the items can be
//! edited on their own. The pieces of a part with details or a library link
//! remember them, so Group can put the part back together as it was. A group
//! made from several parts remembers those parts, so Explode puts them back
//! rather than reducing them to primitives.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::model::{Drawing, ExplodedPart, Page, Part, Primitive};

/// Split the selected parts on page `page` into their pieces (or, for a
/// group, back into the parts it was made from). Returns the new selection.
///
/// A loose single primitive (one item and no library link) is left as it is.
/// A group's board placements are put back on the drawing's board.
pub fn explode(drawing: &mut Drawing, page: usize, ids: &HashSet<Uuid>) -> HashSet<Uuid> {
    let (selection, placements) = explode_page(&mut drawing.pages[page], ids);
    if !placements.is_empty() {
        if let Some(index) = drawing.board_page_index() {
            if let Some(board) = drawing.pages[index].board.as_mut() {
                insert_placements(board, placements);
            }
        }
    }
    selection
}

/// The page-level part of [`explode`], returning the placements to put back
/// on the drawing's board.
fn explode_page(page: &mut Page, ids: &HashSet<Uuid>) -> (HashSet<Uuid>, Vec<BoardPlacement>) {
    let mut selection = ids.clone();
    let mut placements = Vec::new();
    for part in std::mem::take(&mut page.parts) {
        if !ids.contains(&part.id)
            || (part.is_primitive() && part.link.is_none() && part.grouped_from.is_empty())
        {
            page.parts.push(part);
            continue;
        }
        selection.remove(&part.id);
        // A group made from several parts comes apart into those parts;
        // a part in its own right comes apart into primitives.
        if part.info.is_none() && part.link.is_none() && !part.grouped_from.is_empty() {
            placements.extend(restore_group(page, &mut selection, part));
            continue;
        }
        let origin = if part.info.is_some() || part.link.is_some() || part.unit.is_some() {
            Some(ExplodedPart {
                group: Uuid::new_v4(),
                link: part.link,
                info: part.info,
                unit: part.unit,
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
    (selection, placements)
}

/// Group the selected parts on page `page` into one part.
///
/// If the selection is exactly the pieces of one exploded part, they go back
/// together as that part, with its details and library link, where the first
/// piece was. Otherwise two or more parts become one plain group at the top of
/// the drawing order, remembering the parts (and their board placements) so
/// that [`explode`] can put them back.
///
/// Returns the new part's id, or `None` if there was nothing to group.
pub fn group(drawing: &mut Drawing, page: usize, ids: &HashSet<Uuid>) -> Option<Uuid> {
    let placements = take_placements(drawing, page, ids);
    let (grouped, leftover) = group_page(&mut drawing.pages[page], ids, placements);
    if !leftover.is_empty() {
        if let Some(index) = drawing.board_page_index() {
            if let Some(board) = drawing.pages[index].board.as_mut() {
                insert_placements(board, leftover);
            }
        }
    }
    grouped
}

/// The page-level part of [`group`], returning any placements that were not
/// stored on the new group.
fn group_page(
    page: &mut Page,
    ids: &HashSet<Uuid>,
    placements: Vec<BoardPlacement>,
) -> (Option<Uuid>, Vec<BoardPlacement>) {
    let selected: Vec<usize> = (0..page.parts.len())
        .filter(|&i| ids.contains(&page.parts[i].id))
        .collect();
    let Some(&first) = selected.first() else {
        return (None, placements);
    };
    if let Some(origin) = whole_explosion(page, &selected) {
        let mut part = Part {
            items: take_selected(page, ids),
            info: origin.info,
            link: origin.link,
            unit: origin.unit,
            ..Part::default()
        };
        part.sync_labels();
        let id = part.id;
        page.parts.insert(first, part);
        return (Some(id), placements);
    }
    if selected.len() < 2 {
        return (None, placements);
    }
    let members = take_selected_parts(page, ids);
    let items = members
        .iter()
        .flat_map(|part| part.items.iter().cloned())
        .collect();
    let mut part = Part::new(items, None);
    part.grouped_from = members;
    part.grouped_placements = placements;
    let id = part.id;
    page.parts.push(part);
    (Some(id), Vec::new())
}

/// The board placements of the parts being grouped, when all the units of
/// their physical part are in the group. They are taken off the board and
/// kept on the group until it is exploded.
fn take_placements(drawing: &mut Drawing, page: usize, ids: &HashSet<Uuid>) -> Vec<BoardPlacement> {
    let selected: HashSet<Uuid> = drawing.pages[page]
        .parts
        .iter()
        .filter(|part| ids.contains(&part.id))
        .map(crate::units::group_id)
        .collect();
    if selected.is_empty() {
        return Vec::new();
    }
    let part_group: HashMap<Uuid, Uuid> = drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .map(|part| (part.id, crate::units::group_id(part)))
        .collect();
    let remaining: HashSet<Uuid> = drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .filter(|part| !ids.contains(&part.id))
        .map(crate::units::group_id)
        .collect();
    let Some(index) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[index].board.as_mut() else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    board.placements.retain(|placement| {
        let group = placement
            .group
            .or_else(|| part_group.get(&placement.part).copied());
        let take =
            group.is_some_and(|group| selected.contains(&group) && !remaining.contains(&group));
        if take {
            taken.push(placement.clone());
        }
        !take
    });
    taken
}

/// Put `placements` back on `board`, skipping any already there.
fn insert_placements(board: &mut Board, placements: Vec<BoardPlacement>) {
    for placement in placements {
        let present = board.placements.iter().any(|existing| {
            existing.id == placement.id
                || existing.part == placement.part
                || (existing.group.is_some() && existing.group == placement.group)
        });
        if !present {
            board.placements.push(placement);
        }
    }
}

/// Put the parts a group was made from back on `page`, in its place, and
/// select them. The group's current items are dealt out by the members' item
/// counts, so moving, turning or restyling the group carries through. Returns
/// the group's board placements.
fn restore_group(
    page: &mut Page,
    selection: &mut HashSet<Uuid>,
    group: Part,
) -> Vec<BoardPlacement> {
    let counted: usize = group
        .grouped_from
        .iter()
        .map(|member| member.items.len())
        .sum();
    // The group's items may have been edited: use them while there are
    // enough to go round. Extra items (a label added to the group, say)
    // stay as loose drawing; if items were lost, the members' own copies
    // are the safer record.
    let split = counted <= group.items.len();
    let mut current = group.items;
    let placements = group.grouped_placements;
    let mut offset = 0;
    for mut member in group.grouped_from {
        if split {
            let end = (offset + member.items.len()).min(current.len());
            member.items = current[offset..end].to_vec();
            offset = end;
        }
        selection.insert(member.id);
        page.parts.push(member);
    }
    if split && offset < current.len() {
        let extra = Part::new(current.split_off(offset), None);
        selection.insert(extra.id);
        page.parts.push(extra);
    }
    placements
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

/// Remove the selected parts from the page, returning them whole in drawing
/// order.
fn take_selected_parts(page: &mut Page, ids: &HashSet<Uuid>) -> Vec<Part> {
    let mut taken = Vec::new();
    for part in std::mem::take(&mut page.parts) {
        if ids.contains(&part.id) {
            taken.push(part);
        } else {
            page.parts.push(part);
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Pt;
    use crate::model::{LabelField, LibraryLink, PartInfo, PrimitiveKind};
    use crate::primitive::Transform;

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

    fn drawing(parts: Vec<Part>) -> Drawing {
        Drawing {
            pages: vec![page(parts)],
            ..Drawing::default()
        }
    }

    fn ids_of(parts: &[Part]) -> HashSet<Uuid> {
        parts.iter().map(|p| p.id).collect()
    }

    #[test]
    fn explode_splits_a_part_into_pieces_that_remember_it() {
        let r = resistor();
        let mut drawing = drawing(vec![r.clone()]);
        let selection = explode(&mut drawing, 0, &HashSet::from([r.id]));
        let page = &drawing.pages[0];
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
        let mut drawing = drawing(vec![a.clone(), r.clone(), b.clone()]);
        let selection = explode(&mut drawing, 0, &HashSet::from([r.id, b.id]));
        let page = &drawing.pages[0];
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
        let mut drawing = drawing(vec![a.clone()]);
        let selection = explode(&mut drawing, 0, &HashSet::from([a.id]));
        assert_eq!(drawing.pages[0].parts, vec![a.clone()]);
        assert_eq!(selection, HashSet::from([a.id]));
    }

    #[test]
    fn group_of_one_explosion_restores_the_part() {
        let (a, r) = (loose(-10.0), resistor());
        let mut drawing = drawing(vec![a.clone(), r.clone()]);
        let pieces = explode(&mut drawing, 0, &HashSet::from([r.id]));
        let id = group(&mut drawing, 0, &pieces).unwrap();
        let page = &drawing.pages[0];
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
        let mut drawing = drawing(vec![a.clone(), r, b.clone()]);
        let ids = HashSet::from([a.id, drawing.pages[0].parts[1].id]);
        let id = group(&mut drawing, 0, &ids).unwrap();
        let page = &drawing.pages[0];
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
        let mut drawing = drawing(vec![r.clone()]);
        explode(&mut drawing, 0, &HashSet::from([r.id]));
        let two = ids_of(&drawing.pages[0].parts[..2]);
        let id = group(&mut drawing, 0, &two).unwrap();
        let page = &drawing.pages[0];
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
        let mut drawing = drawing(vec![a.clone(), r.clone()]);
        assert_eq!(group(&mut drawing, 0, &HashSet::from([r.id])), None);
        assert_eq!(group(&mut drawing, 0, &HashSet::new()), None);
        assert_eq!(drawing.pages[0].parts, vec![a, r]);
    }

    #[test]
    fn group_and_explode_restores_the_original_parts() {
        let (a, r, b) = (loose(-10.0), resistor(), loose(20.0));
        let mut drawing = drawing(vec![a.clone(), r.clone(), b.clone()]);
        let ids = HashSet::from([a.id, r.id, b.id]);
        let grouped = group(&mut drawing, 0, &ids).unwrap();
        assert_eq!(drawing.pages[0].parts.len(), 1);
        assert_eq!(drawing.pages[0].parts[0].grouped_from.len(), 3);
        let selection = explode(&mut drawing, 0, &HashSet::from([grouped]));
        assert_eq!(drawing.pages[0].parts, vec![a, r, b]);
        assert_eq!(selection, ids);
    }

    #[test]
    fn exploding_a_group_uses_its_current_items() {
        let (a, b) = (loose(0.0), loose(10.0));
        let mut drawing = drawing(vec![a.clone(), b.clone()]);
        let grouped = group(&mut drawing, 0, &HashSet::from([a.id, b.id])).unwrap();
        // Move the group, then edit one of its primitives directly.
        drawing.pages[0].parts[0].move_by(Pt::new(5.0, 5.0));
        drawing.pages[0].parts[0].items[0].points[0] = Pt::new(7.0, 7.0);
        explode(&mut drawing, 0, &HashSet::from([grouped]));
        let page = &drawing.pages[0];
        let restored_a = page.parts.iter().find(|part| part.id == a.id).unwrap();
        let restored_b = page.parts.iter().find(|part| part.id == b.id).unwrap();
        assert_eq!(restored_a.items[0].points[0], Pt::new(7.0, 7.0));
        assert_eq!(restored_b.items[0].points[0], Pt::new(15.0, 5.0));
    }

    #[test]
    fn groups_nest_and_come_apart_again() {
        let (a, b, c) = (loose(0.0), loose(10.0), loose(20.0));
        let mut drawing = drawing(vec![a.clone(), b.clone(), c.clone()]);
        let inner = group(&mut drawing, 0, &HashSet::from([a.id, b.id])).unwrap();
        let outer = group(&mut drawing, 0, &HashSet::from([inner, c.id])).unwrap();
        assert_eq!(drawing.pages[0].parts.len(), 1);

        let selection = explode(&mut drawing, 0, &HashSet::from([outer]));
        assert_eq!(selection, HashSet::from([inner, c.id]));
        let selection = explode(&mut drawing, 0, &HashSet::from([inner]));
        assert_eq!(selection, HashSet::from([a.id, b.id]));
        assert_eq!(drawing.pages[0].parts.len(), 3);
        for original in [a, b, c] {
            let restored = drawing.pages[0]
                .parts
                .iter()
                .find(|part| part.id == original.id)
                .unwrap();
            assert_eq!(restored, &original);
        }
    }

    #[test]
    fn grouping_takes_and_restores_board_placements() {
        let a = resistor();
        let b = loose(20.0);
        let mut drawing = drawing(vec![a.clone(), b.clone()]);
        let placement = BoardPlacement {
            id: Uuid::new_v4(),
            part: a.id,
            group: Some(a.id),
            footprint: "0805".into(),
            ..BoardPlacement::default()
        };
        drawing.pages.push(Page {
            board: Some(Board {
                placements: vec![placement.clone()],
                ..Board::default()
            }),
            ..Page::new("Board")
        });
        let ids = HashSet::from([a.id, b.id]);
        let grouped = group(&mut drawing, 0, &ids).unwrap();
        assert!(drawing.pages[1]
            .board
            .as_ref()
            .unwrap()
            .placements
            .is_empty());
        assert_eq!(
            drawing.pages[0].parts[0].grouped_placements,
            vec![placement.clone()]
        );

        let selection = explode(&mut drawing, 0, &HashSet::from([grouped]));
        assert_eq!(selection, ids);
        assert_eq!(
            drawing.pages[1].board.as_ref().unwrap().placements,
            vec![placement]
        );
    }

    #[test]
    fn a_group_made_into_a_part_explodes_to_primitives() {
        let (a, b) = (loose(0.0), loose(10.0));
        let mut drawing = drawing(vec![a, b]);
        let ids = HashSet::from([drawing.pages[0].parts[0].id, drawing.pages[0].parts[1].id]);
        let grouped = group(&mut drawing, 0, &ids).unwrap();
        assert!(crate::part_library::make_part(
            &mut drawing.pages[0].parts[0]
        ));
        let selection = explode(&mut drawing, 0, &HashSet::from([grouped]));
        let page = &drawing.pages[0];
        assert_eq!(page.parts.len(), 2);
        assert!(page
            .parts
            .iter()
            .all(|part| part.info.is_none() && part.exploded_from.is_some()));
        assert_eq!(selection, ids_of(&page.parts));
    }
}
