//! Multi-unit parts: one physical part drawn as several units (the four op
//! amps of a quad, a logic chip's power unit), placed separately but sharing
//! one reference and footprint.
//!
//! A placed unit is an ordinary [`Part`] whose [`Part::unit`] names the
//! physical part it belongs to ([`Unit::group`]) and its place in it. A
//! library part holds every unit's drawing in [`Part::units`], so placing a
//! unit copies that unit's items and links it to the same file as its
//! siblings.

use std::collections::HashMap;

use uuid::Uuid;

use crate::model::{Drawing, Part};

/// The physical part `part` belongs to: its unit group, or its own id for an
/// ordinary part.
pub fn group_id(part: &Part) -> Uuid {
    part.unit.as_ref().map_or(part.id, |unit| unit.group)
}

/// The physical part that part `id` belongs to, if it is in `drawing`.
pub fn group_of(drawing: &Drawing, id: Uuid) -> Option<Uuid> {
    drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .find(|part| part.id == id)
        .map(group_id)
}

/// Every physical part in `drawing`, each as its placed units in drawing
/// order. An ordinary part is a group of one.
pub fn groups(drawing: &Drawing) -> Vec<Vec<&Part>> {
    groups_paged(drawing)
        .into_iter()
        .map(|group| group.into_iter().map(|(_, part)| part).collect())
        .collect()
}

/// [`groups`] with each unit's page index.
pub fn groups_paged(drawing: &Drawing) -> Vec<Vec<(usize, &Part)>> {
    let mut out: Vec<Vec<(usize, &Part)>> = Vec::new();
    let mut at: HashMap<Uuid, usize> = HashMap::new();
    for (page, part) in drawing
        .pages
        .iter()
        .enumerate()
        .flat_map(|(page, sheet)| sheet.parts.iter().map(move |part| (page, part)))
    {
        let group = group_id(part);
        match at.get(&group) {
            Some(&index) => out[index].push((page, part)),
            None => {
                at.insert(group, out.len());
                out.push(vec![(page, part)]);
            }
        }
    }
    out
}

/// The placed units of physical part `group`, in drawing order.
pub fn members(drawing: &Drawing, group: Uuid) -> Vec<&Part> {
    drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .filter(|part| group_id(part) == group)
        .collect()
}

/// One representative of each physical part, in drawing order.
pub fn representatives(drawing: &Drawing) -> Vec<&Part> {
    groups(drawing)
        .into_iter()
        .filter_map(|group| group.first().copied())
        .collect()
}

/// The unit number of `part` within its physical part (1-based).
pub fn number(part: &Part) -> usize {
    part.unit
        .as_ref()
        .map(|unit| (unit.number as usize).max(1))
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, PartInfo, Unit};

    fn unit(group: Uuid, number: u8) -> Part {
        let mut part = Part::new(
            Vec::new(),
            Some(PartInfo {
                prefix: "U".into(),
                index: Some(1),
                ..PartInfo::default()
            }),
        );
        part.unit = Some(Unit {
            group,
            number,
            count: 4,
            name: String::new(),
        });
        part
    }

    #[test]
    fn units_of_one_part_group_together_and_keep_their_order() {
        let group = Uuid::new_v4();
        let plain = Part::new(Vec::new(), None);
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![unit(group, 2), plain.clone(), unit(group, 1)];
        drawing.pages.push(Page {
            parts: vec![unit(group, 3)],
            ..Page::new("2")
        });

        let groups = groups(&drawing);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), 3);
        assert_eq!(groups[1], vec![&plain]);
        assert_eq!(representatives(&drawing).len(), 2);
        assert_eq!(members(&drawing, group).len(), 3);
        assert_eq!(group_of(&drawing, groups[0][1].id), Some(group));
        assert_eq!(group_of(&drawing, plain.id), Some(plain.id));
    }
}
