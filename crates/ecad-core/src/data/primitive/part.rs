//! Parts: their pins, their field labels (shown, hidden, kept in place) and
//! the point that snaps to the grid.

use super::*;

impl Part {
    pub fn is_primitive(&self) -> bool {
        self.items.len() == 1
    }

    pub fn is_wiring(&self) -> bool {
        !self.items.is_empty()
            && self
                .items
                .iter()
                .all(|i| matches!(i.kind, PrimitiveKind::Wire | PrimitiveKind::NetLabel))
    }

    /// Indices of the pin items, in pin-number order.
    pub fn pin_indices(&self) -> Vec<usize> {
        let mut idx: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.kind == PrimitiveKind::Pin)
            .map(|(i, _)| i)
            .collect();
        idx.sort_by_key(|&i| self.items[i].number);
        idx
    }

    /// Refresh label text from the part's fields. A plain group has no details
    /// of its own; its members' labels are left as they are.
    pub fn sync_labels(&mut self) {
        // Pieces of an exploded part keep showing the part's details.
        let Some(info) = self
            .info
            .clone()
            .or_else(|| self.exploded_from.as_ref().and_then(|e| e.info.clone()))
        else {
            return;
        };
        let reference = self.reference_text();
        for item in &mut self.items {
            if let Some(field) = item.field {
                item.text = match field {
                    LabelField::Reference => reference.clone(),
                    _ => info.text_for(field),
                };
            }
        }
    }

    /// How many units this library part has (one for an ordinary part).
    pub fn unit_count(&self) -> usize {
        if self.units.is_empty() {
            1
        } else {
            self.units.len()
        }
    }

    /// Whether this is a multi-unit library part (more than one unit).
    pub fn is_multi_unit(&self) -> bool {
        self.units.len() > 1
    }

    /// Unit `number`'s drawing (1-based) from a library part: its entry in
    /// `units`, or the part's own `items` for an ordinary part.
    pub fn unit_items(&self, number: usize) -> &[Primitive] {
        if self.units.is_empty() {
            return &self.items;
        }
        self.units
            .get(number.saturating_sub(1))
            .map_or(&[], |unit| &unit.items)
    }

    /// Unit `number`'s name: the library's name for it, or its letter.
    pub fn unit_name(&self, number: usize) -> String {
        match self.units.get(number.saturating_sub(1)) {
            Some(unit) if !unit.name.trim().is_empty() => unit.name.clone(),
            _ => crate::model::unit_letter(number as u8),
        }
    }

    /// The reference as shown on the sheet: "U1" for an ordinary part, "U1A"
    /// for unit A of a multi-unit part. Pieces of an exploded part use the
    /// details (and unit) they remember.
    pub fn reference_text(&self) -> String {
        let info = self
            .info
            .as_ref()
            .or_else(|| self.exploded_from.as_ref()?.info.as_ref());
        let Some(info) = info else {
            return String::new();
        };
        let unit = self
            .unit
            .as_ref()
            .or_else(|| self.exploded_from.as_ref()?.unit.as_ref());
        match unit {
            Some(unit) => format!("{}{}", info.reference(), unit.label()),
            None => info.reference(),
        }
    }

    pub fn has_pins(&self) -> bool {
        self.items.iter().any(|i| i.kind == PrimitiveKind::Pin)
    }

    pub fn shows_pin_names(&self) -> bool {
        self.items
            .iter()
            .any(|i| i.kind == PrimitiveKind::Pin && i.name_hidden != Some(true))
    }

    pub fn set_pin_names(&mut self, visible: bool) {
        for item in &mut self.items {
            if item.kind == PrimitiveKind::Pin {
                item.name_hidden = if visible { None } else { Some(true) };
            }
        }
    }

    /// Whether any of the part's pins shows its number on the sheet.
    pub fn shows_pin_numbers(&self) -> bool {
        self.items
            .iter()
            .any(|i| i.kind == PrimitiveKind::Pin && i.shows_pin_number())
    }

    /// Show or hide all the part's pin numbers on the sheet.
    pub fn set_pin_numbers(&mut self, visible: bool) {
        for item in &mut self.items {
            if item.kind == PrimitiveKind::Pin {
                item.number_hidden = if visible { None } else { Some(true) };
            }
        }
    }

    pub fn shows_label(&self, field: LabelField) -> bool {
        self.items
            .iter()
            .any(|i| i.field == Some(field) && !i.is_hidden())
    }

    /// The items drawn on the sheet (turned-off labels aren't).
    pub fn visible_items(&self) -> impl Iterator<Item = &Primitive> {
        self.items.iter().filter(|i| !i.is_hidden())
    }

    /// Show or hide the sheet label for a field. A hidden label keeps its
    /// place, so showing it again puts it back where it was; a label that
    /// never existed is added, stacked to the right of the part.
    pub fn set_label(&mut self, field: LabelField, visible: bool) {
        let mut found = false;
        for item in self.items.iter_mut().filter(|i| i.field == Some(field)) {
            item.hidden = (!visible).then_some(true);
            found = true;
        }
        if found || !visible {
            return;
        }
        let body = self
            .items
            .iter()
            .filter(|i| i.field.is_none())
            .map(|i| i.bounds())
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| self.bounds());
        let row = self.items.iter().filter(|i| i.field.is_some()).count() as f64;
        let mut label = Primitive::new(
            PrimitiveKind::Text,
            vec![Pt::new(
                body.max_x() + 12.0,
                body.y + body.h / 2.0 + 4.0 - row * 7.0,
            )],
        );
        label.field = Some(field);
        label.color = self.items.first().map(|i| i.color).unwrap_or_default();
        label.text = self.info.clone().unwrap_or_default().text_for(field);
        self.items.push(label);
    }

    /// The point snapped to the grid when the part is moved: its first pin's
    /// connection point if it has pins, otherwise its first item's first point.
    pub fn reference_point(&self) -> Pt {
        if let Some(pin) = self.items.iter().find(|i| i.kind == PrimitiveKind::Pin) {
            return pin.points[0];
        }
        self.items
            .first()
            .and_then(|i| i.points.first().copied())
            .unwrap_or(Pt::ORIGIN)
    }

    /// Where a lone net label attaches to its wire: the point it turns and
    /// flips about, so it stays connected. `None` for anything else.
    pub fn net_label_point(&self) -> Option<Pt> {
        match self.items.as_slice() {
            [label] if label.kind == PrimitiveKind::NetLabel => label.points.first().copied(),
            _ => None,
        }
    }

    pub fn has_pins_or_wires(&self) -> bool {
        self.items.iter().any(|i| {
            matches!(
                i.kind,
                PrimitiveKind::Pin | PrimitiveKind::Wire | PrimitiveKind::NetLabel
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_numbers_hide_and_show_together() {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
        pin.radius = 10.0;
        pin.number = 12;
        let mut part = Part::new(vec![pin.clone(), pin], None);
        let shown = part.items[0].bounds();
        assert!(part.shows_pin_numbers());
        part.set_pin_numbers(false);
        assert!(!part.shows_pin_numbers());
        assert!(part.items.iter().all(|i| i.number_hidden == Some(true)));
        // Without the number in the way, the pin's line is unbroken.
        assert_eq!(part.items[0].pin_segments().len(), 1);
        // The number no longer counts towards the pin's size.
        assert!(part.items[0].bounds().h < shown.h);
        part.set_pin_numbers(true);
        assert!(part.items.iter().all(|i| i.number_hidden.is_none()));
        assert_eq!(part.items[0].pin_segments().len(), 2);
    }

    #[test]
    fn hiding_a_label_keeps_its_place_for_when_it_is_shown_again() {
        let pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
        let mut part = Part::new(vec![pin], Some(crate::model::PartInfo::default()));
        part.set_label(LabelField::Value, true);
        let i = part
            .items
            .iter()
            .position(|i| i.field == Some(LabelField::Value))
            .unwrap();
        part.items[i].points[0] = Pt::new(33.0, -7.0);
        part.items[i].angle = 0.5;

        part.set_label(LabelField::Value, false);
        assert!(!part.shows_label(LabelField::Value));
        assert_eq!(part.visible_items().count(), 1);

        part.set_label(LabelField::Value, true);
        assert!(part.shows_label(LabelField::Value));
        assert_eq!(part.items.len(), 2);
        assert_eq!(part.items[i].points[0], Pt::new(33.0, -7.0));
        assert!((part.items[i].angle - 0.5).abs() < 1e-12);
    }

    #[test]
    fn exploded_pieces_keep_the_reference_and_unit_they_came_from() {
        let mut label = Primitive::new(PrimitiveKind::Text, vec![Pt::new(0.0, 20.0)]);
        label.field = Some(LabelField::Reference);
        let group = uuid::Uuid::new_v4();
        let mut piece = Part {
            items: vec![label],
            exploded_from: Some(crate::model::ExplodedPart {
                group,
                link: None,
                info: Some(crate::model::PartInfo {
                    prefix: "U".into(),
                    index: Some(2),
                    ..crate::model::PartInfo::default()
                }),
                unit: Some(crate::model::Unit {
                    group,
                    number: 1,
                    count: 2,
                    name: "A".into(),
                }),
            }),
            ..Part::default()
        };
        piece.sync_labels();
        assert_eq!(piece.items[0].text, "U2A");
    }

    #[test]
    fn a_net_label_turns_about_where_it_joins_the_wire() {
        let label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(30.0, 40.0)]);
        let mut part = Part::new(vec![label], None);
        assert_eq!(part.net_label_point(), Some(Pt::new(30.0, 40.0)));
        part.rotate(std::f64::consts::FRAC_PI_2, Pt::new(30.0, 40.0));
        assert_eq!(part.net_label_point(), Some(Pt::new(30.0, 40.0)));
        let line = Primitive::new(PrimitiveKind::Line, vec![Pt::ORIGIN, Pt::new(1.0, 0.0)]);
        assert_eq!(Part::new(vec![line], None).net_label_point(), None);
    }
}
