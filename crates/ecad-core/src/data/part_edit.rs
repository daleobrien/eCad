//! Changing a part's details: one of the fields the app's inspector and
//! the server set, on every unit of a physical part at once (the units
//! share their details).

use std::collections::HashSet;

use uuid::Uuid;

use crate::model::{Drawing, Part, PartInfo};
use crate::units::group_id;

/// A part detail that can be edited in the inspector.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum InspectorField {
    /// Prefix and index together, typed as R12 or R?.
    Reference,
    Prefix,
    Name,
    Value,
    Footprint,
    Manufacturer,
    Description,
    Datasheet,
}

impl InspectorField {
    /// This field of a part's details.
    pub fn get(self, info: &PartInfo) -> String {
        match self {
            InspectorField::Reference => info.reference(),
            InspectorField::Prefix => info.prefix.clone(),
            InspectorField::Name => info.name.clone(),
            InspectorField::Value => info.value.clone(),
            InspectorField::Footprint => info.footprint.clone(),
            InspectorField::Manufacturer => info.manufacturer.clone(),
            InspectorField::Description => info.description.clone(),
            InspectorField::Datasheet => info.datasheet.clone(),
        }
    }

    /// Set this field of a part's details to `value`; whether it changed.
    /// A reference that can't be read changes nothing.
    pub fn set(self, info: &mut PartInfo, value: &str) -> bool {
        let slot = match self {
            InspectorField::Prefix => &mut info.prefix,
            InspectorField::Name => &mut info.name,
            InspectorField::Value => &mut info.value,
            InspectorField::Footprint => &mut info.footprint,
            InspectorField::Manufacturer => &mut info.manufacturer,
            InspectorField::Description => &mut info.description,
            InspectorField::Datasheet => &mut info.datasheet,
            InspectorField::Reference => {
                let Some((prefix, index)) = PartInfo::parse_reference(value) else {
                    return false;
                };
                let changed = info.prefix != prefix || info.index != index;
                info.prefix = prefix;
                info.index = index;
                return changed;
            }
        };
        let changed = *slot != value;
        *slot = value.to_string();
        changed
    }
}

impl Drawing {
    /// Every unit placed of the physical parts `groups`.
    fn units_mut<'a>(
        &'a mut self,
        groups: &'a HashSet<Uuid>,
    ) -> impl Iterator<Item = &'a mut Part> {
        self.pages
            .iter_mut()
            .flat_map(|page| page.parts.iter_mut())
            .filter(|part| groups.contains(&group_id(part)))
    }

    /// Set `field` of physical parts `groups` to `value`, with the labels
    /// that show it. Whether anything changed. The board's placements keep
    /// their footprint: [`Drawing::set_footprint`] sets both.
    pub fn set_info_field(
        &mut self,
        groups: &HashSet<Uuid>,
        field: InspectorField,
        value: &str,
    ) -> bool {
        let mut changed = false;
        for part in self.units_mut(groups) {
            let set = part.info.as_mut().is_some_and(|i| field.set(i, value));
            if set {
                part.sync_labels();
                changed = true;
            }
        }
        changed
    }

    /// Change the details of physical part `group` with `change`, which
    /// says whether it changed anything. Whether it did on any unit. For
    /// details no label shows.
    pub fn change_info(&mut self, group: Uuid, change: impl Fn(&mut PartInfo) -> bool) -> bool {
        let mut changed = false;
        for part in self.units_mut(&HashSet::from([group])) {
            if let Some(info) = part.info.as_mut() {
                changed |= change(info);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LabelField, Page, Unit};

    /// R1 in two units on two sheets, and R2.
    fn drawing() -> (Drawing, Uuid) {
        let part = |index| {
            let info = PartInfo {
                prefix: "R".into(),
                index: Some(index),
                value: "10k".into(),
                ..PartInfo::default()
            };
            let mut part = Part::new(Vec::new(), Some(info));
            part.set_label(LabelField::Value, true);
            part
        };
        let group = Uuid::new_v4();
        let unit = |number| {
            let mut unit = part(1);
            unit.unit = Some(Unit {
                group,
                number,
                ..Unit::default()
            });
            unit
        };
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![unit(1), part(2)];
        drawing.pages.push(Page {
            parts: vec![unit(2)],
            ..Page::new("2")
        });
        (drawing, group)
    }

    fn values(drawing: &Drawing) -> Vec<(&str, &str)> {
        let parts = drawing.pages.iter().flat_map(|page| page.parts.iter());
        parts
            .map(|part| {
                let label = part.items.iter().find(|i| i.field.is_some()).unwrap();
                (
                    part.info.as_ref().unwrap().value.as_str(),
                    label.text.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn setting_a_field_says_whether_it_changed() {
        let mut info = PartInfo {
            value: "10k".into(),
            ..PartInfo::default()
        };
        assert!(!InspectorField::Value.set(&mut info, "10k"));
        assert!(InspectorField::Value.set(&mut info, "4k7"));
        assert_eq!(InspectorField::Value.get(&info), "4k7");
        assert!(InspectorField::Reference.set(&mut info, "R3"));
        assert_eq!((info.prefix.as_str(), info.index), ("R", Some(3)));
        assert_eq!(InspectorField::Reference.get(&info), "R3");
        assert!(!InspectorField::Reference.set(&mut info, "R3"));
        assert!(!InspectorField::Reference.set(&mut info, "12"));
    }

    #[test]
    fn every_unit_takes_a_field_and_shows_it() {
        let (mut drawing, group) = drawing();
        let groups = HashSet::from([group]);
        assert!(drawing.set_info_field(&groups, InspectorField::Value, "4k7"));
        let wanted = [("4k7", "4k7"), ("10k", "10k"), ("4k7", "4k7")];
        assert_eq!(values(&drawing), wanted);
        assert!(!drawing.set_info_field(&groups, InspectorField::Value, "4k7"));
    }

    #[test]
    fn every_unit_takes_a_change() {
        let (mut drawing, group) = drawing();
        assert!(drawing.change_info(group, |info| info.set_field("Tolerance", "1%")));
        assert!(!drawing.change_info(group, |info| info.set_field("Tolerance", "1%")));
        let parts = drawing.pages.iter().flat_map(|page| page.parts.iter());
        let own = parts.filter_map(|p| p.info.as_ref()?.field("tolerance"));
        assert_eq!(own.count(), 2);
    }
}
