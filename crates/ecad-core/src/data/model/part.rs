//! Parts: a group of items with its reference, value and fields, and the
//! link back to the library part it was placed from.

use super::*;

use crate::board::BoardPlacement;

/// A placed unit of a multi-unit part: which physical part it belongs to,
/// and its place among that part's units. The units share one reference and
/// footprint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unit {
    /// Shared by every placed unit of the same physical part.
    pub group: Uuid,
    /// 1-based unit number: 1 is A, 2 is B…
    pub number: u8,
    /// How many units the part has; 0 when unknown.
    pub count: u8,
    /// The unit's name as the library gives it ("A", "B"…); empty to use the
    /// letter for `number`.
    pub name: String,
}

impl Default for Unit {
    fn default() -> Self {
        Self {
            group: Uuid::nil(),
            number: 1,
            count: 0,
            name: String::new(),
        }
    }
}

impl Unit {
    /// The unit's name: its library name, or its number as a letter (A, B…).
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            unit_letter(self.number)
        } else {
            self.name.clone()
        }
    }
}

/// One unit's drawing in a multi-unit library part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitDrawing {
    /// The unit's name: "A", "B"…
    pub name: String,
    pub items: Vec<Primitive>,
}

/// 1 → "A", 2 → "B" … 26 → "Z", 27 → "AA".
pub fn unit_letter(number: u8) -> String {
    let mut n = number.max(1) as usize;
    let mut out = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.push((b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    out.iter().rev().collect()
}

/// A user-defined extra field, such as tolerance or voltage rating.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartField {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// What a part is, as opposed to what it looks like.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartInfo {
    /// Reference designator prefix: R, C, Q, U…
    pub prefix: String,
    /// Reference number; nil until annotated (shown as "?").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<i32>,
    /// Part number, e.g. BC817.
    pub name: String,
    /// Value, e.g. 100kΩ or 10µF.
    pub value: String,
    /// PCB footprint / package, e.g. SOT-23 or 0805.
    pub footprint: String,
    pub manufacturer: String,
    pub description: String,
    pub datasheet: String,
    pub fields: Vec<PartField>,
    /// Sets of its pins that work together as one interface (I2C, SPI…),
    /// each pin by its role (see [`crate::interface`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<Port>,
    /// What its datasheet says matters around it: decoupling, pull-ups,
    /// ratings (see [`crate::knowledge`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<crate::model::fact::Fact>,
    /// Sets of its pins that can trade places on the board (a connector's
    /// spare pins, an MCU's GPIOs), each by pin number (see
    /// [`crate::swaps`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub swaps: Vec<Vec<i32>>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

/// A part's interface: which of its pins play which role in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Port {
    /// What it's called on the part, e.g. "I2C1".
    pub name: String,
    /// What kind it is: a built-in one ("I2C", "SPI", "UART"…) or any
    /// other name, whose roles then match by name.
    pub kind: String,
    /// Its pins, each by role.
    pub pins: Vec<PortPin>,
}

/// One pin of a [`Port`]: its role (SDA, MOSI…) and the pin's number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortPin {
    pub role: String,
    pub pin: i32,
}

impl Default for PartInfo {
    fn default() -> Self {
        Self {
            prefix: "U".to_string(),
            index: None,
            name: String::new(),
            value: String::new(),
            footprint: String::new(),
            manufacturer: String::new(),
            description: String::new(),
            datasheet: String::new(),
            fields: Vec::new(),
            ports: Vec::new(),
            facts: Vec::new(),
            swaps: Vec::new(),
            extra: Default::default(),
        }
    }
}

impl PartInfo {
    /// "R12", or "R?" until annotated.
    pub fn reference(&self) -> String {
        match self.index {
            Some(n) => format!("{}{}", self.prefix, n),
            None => format!("{}?", self.prefix),
        }
    }

    /// `"R12"` → `("R", Some(12))`; `"R?"` or `"R"` → `("R", None)`.
    /// `None` if there is no prefix.
    pub fn parse_reference(text: &str) -> Option<(String, Option<i32>)> {
        let t = text.trim();
        let split = t
            .char_indices()
            .find(|(_, c)| c.is_ascii_digit() || *c == '?')
            .map(|(i, _)| i)
            .unwrap_or(t.len());
        let prefix = &t[..split];
        if prefix.is_empty() {
            return None;
        }
        let rest = &t[split..];
        if rest.is_empty() || rest == "?" {
            return Some((prefix.to_string(), None));
        }
        rest.parse::<i32>()
            .ok()
            .map(|n| (prefix.to_string(), Some(n)))
    }

    /// The value of the field called `name` (case ignored).
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.name.trim().eq_ignore_ascii_case(name))
            .map(|field| field.value.as_str())
    }

    /// Set the field called `name` (case ignored) to `value`, adding it if
    /// it's new; an empty value removes it. Returns whether anything changed.
    pub fn set_field(&mut self, name: &str, value: &str) -> bool {
        let at = self
            .fields
            .iter()
            .position(|field| field.name.trim().eq_ignore_ascii_case(name));
        match (at, value.is_empty()) {
            (None, true) => false,
            (Some(at), true) => {
                self.fields.remove(at);
                true
            }
            (Some(at), false) if self.fields[at].value == value => false,
            (Some(at), false) => {
                self.fields[at].value = value.to_string();
                true
            }
            (None, false) => {
                self.fields.push(PartField {
                    name: name.to_string(),
                    value: value.to_string(),
                });
                true
            }
        }
    }

    pub fn text_for(&self, field: LabelField) -> String {
        match field {
            LabelField::Reference => self.reference(),
            LabelField::Value => self.value.clone(),
            LabelField::Name => self.name.clone(),
            LabelField::Footprint => self.footprint.clone(),
        }
    }
}

/// A part: one or more primitives drawn together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: Uuid,
    /// More than one item means a group (made with Group, split with Ungroup).
    pub items: Vec<Primitive>,
    /// Reference, value, footprint and so on; nil for plain drawing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<PartInfo>,
    /// For a copy of a library part: which part, and where this copy sits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<LibraryLink>,
    /// For a piece of an exploded part: what it came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exploded_from: Option<ExplodedPart>,
    /// For a placed unit of a multi-unit part: which unit, and which physical
    /// part it belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// For a multi-unit library part: every unit's drawing, in unit order.
    /// Empty for an ordinary part, whose drawing is `items`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<UnitDrawing>,
    /// For a group made from several parts: the parts it was made from, in
    /// drawing order, so Explode can put them back. The group's current
    /// `items` are split by these parts' item counts, so edits to the group
    /// carry through to the restored parts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grouped_from: Vec<Part>,
    /// For a group: the board placements of the parts it was made from, put
    /// back when the group is exploded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grouped_placements: Vec<BoardPlacement>,
    /// For a part of a placed copy of a block: which block and copy, and
    /// which of the block's parts it was made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<crate::model::BlockMember>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

impl Default for Part {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            items: Vec::new(),
            info: None,
            link: None,
            exploded_from: None,
            unit: None,
            units: Vec::new(),
            grouped_from: Vec::new(),
            grouped_placements: Vec::new(),
            block: None,
            extra: Default::default(),
        }
    }
}

impl Part {
    pub fn new(items: Vec<Primitive>, info: Option<PartInfo>) -> Self {
        Self {
            items,
            info,
            ..Self::default()
        }
    }

    /// Give this part and everything grouped inside it fresh ids, keeping
    /// units of one physical part together and pieces of one explosion
    /// together. Used when pasting, so the copies don't collide with the
    /// originals.
    pub fn reassign_ids(&mut self) {
        Self::reassign_all_ids(std::slice::from_mut(self));
    }

    /// [`Self::reassign_ids`] for parts copied together, whose units and
    /// pieces belong together across them.
    pub fn reassign_all_ids(parts: &mut [Part]) {
        let mut units = HashMap::new();
        let mut explosions = HashMap::new();
        for part in parts {
            part.reassign_ids_with(&mut units, &mut explosions);
        }
    }

    fn reassign_ids_with(
        &mut self,
        units: &mut HashMap<Uuid, Uuid>,
        explosions: &mut HashMap<Uuid, Uuid>,
    ) {
        self.id = Uuid::new_v4();
        // A pasted group's parts get fresh board placements when it is
        // ungrouped; the originals' placements stay with the originals.
        self.grouped_placements.clear();
        // A pasted part of a block's copy is a part of its own.
        self.block = None;
        if let Some(unit) = self.unit.as_mut() {
            unit.group = *units.entry(unit.group).or_insert_with(Uuid::new_v4);
        }
        if let Some(origin) = self.exploded_from.as_mut() {
            origin.group = *explosions.entry(origin.group).or_insert_with(Uuid::new_v4);
            if let Some(unit) = origin.unit.as_mut() {
                unit.group = *units.entry(unit.group).or_insert_with(Uuid::new_v4);
            }
        }
        for member in &mut self.grouped_from {
            member.reassign_ids_with(units, explosions);
        }
    }
}

/// Which library part a part is a copy of, and how the copy is placed: the
/// library drawing is flipped (if `mirrored`), turned by `rotation` about its
/// origin, then moved to `offset`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryLink {
    /// Library file, relative to the library folder.
    pub path: String,
    pub offset: Pt,
    pub rotation: f64,
    pub mirrored: bool,
    /// Fingerprint of the library file when this copy was drawn from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

impl Default for LibraryLink {
    fn default() -> Self {
        Self {
            path: String::new(),
            offset: Pt::ORIGIN,
            rotation: 0.0,
            mirrored: false,
            revision: None,
        }
    }
}

impl LibraryLink {
    pub fn new(path: impl Into<String>, offset: Pt) -> Self {
        Self {
            path: path.into(),
            offset,
            ..Self::default()
        }
    }

    /// The part's name: the file name without its extension.
    pub fn name(&self) -> String {
        let file = self.path.rsplit('/').next().unwrap_or(&self.path);
        match file.rsplit_once('.') {
            Some((stem, _)) => stem.to_string(),
            None => file.to_string(),
        }
    }

    /// A library item placed in the drawing.
    pub fn apply(&self, item: &Primitive) -> Primitive {
        let mut p = item.clone();
        if self.mirrored {
            p.mirror(0.0);
        }
        p.rotate(self.rotation, Pt::ORIGIN);
        p.move_by(self.offset);
        p
    }

    /// A drawing item taken back into library coordinates.
    pub fn unapply(&self, item: &Primitive) -> Primitive {
        let mut p = item.clone();
        p.move_by(-self.offset);
        p.rotate(-self.rotation, Pt::ORIGIN);
        if self.mirrored {
            p.mirror(0.0);
        }
        p
    }

    /// Where a library point ends up in the drawing.
    pub fn transform(&self, q: Pt) -> Pt {
        let flipped = if self.mirrored { Pt::new(-q.x, q.y) } else { q };
        flipped.rotated(self.rotation, Pt::ORIGIN) + self.offset
    }
}

impl Transform for LibraryLink {
    fn move_by(&mut self, d: Pt) {
        self.offset += d;
    }

    fn rotate(&mut self, a: f64, about: Pt) {
        self.offset = self.offset.rotated(a, about);
        self.rotation += a;
    }

    fn mirror(&mut self, about_x: f64) {
        self.mirrored = !self.mirrored;
        self.rotation = -self.rotation;
        self.offset.x = 2.0 * about_x - self.offset.x;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExplodedPart {
    /// Shared by all the pieces of one explosion.
    pub group: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LibraryLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<PartInfo>,
    /// For a unit of a multi-unit part: the unit it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reference_forms() {
        assert_eq!(
            PartInfo::parse_reference("R12"),
            Some(("R".to_string(), Some(12)))
        );
        assert_eq!(
            PartInfo::parse_reference("R?"),
            Some(("R".to_string(), None))
        );
        assert_eq!(
            PartInfo::parse_reference("R"),
            Some(("R".to_string(), None))
        );
        assert_eq!(PartInfo::parse_reference("12"), None);
    }

    #[test]
    fn reference_before_and_after_annotation() {
        let mut info = PartInfo {
            prefix: "Q".to_string(),
            ..PartInfo::default()
        };
        assert_eq!(info.reference(), "Q?");
        info.index = Some(3);
        assert_eq!(info.reference(), "Q3");
    }

    #[test]
    fn fields_are_set_found_and_removed_by_name() {
        let mut info = PartInfo::default();
        assert!(info.set_field("Current", "15 mA"));
        assert!(!info.set_field("current", "15 mA"));
        assert_eq!(info.field("CURRENT"), Some("15 mA"));
        assert!(info.set_field("Current", "20 mA"));
        assert_eq!(info.fields.len(), 1);
        assert!(info.set_field("current", ""));
        assert!(info.fields.is_empty());
        assert!(!info.set_field("Gone", ""));
    }

    #[test]
    fn unit_letters_run_a_to_z_then_aa() {
        assert_eq!(unit_letter(1), "A");
        assert_eq!(unit_letter(2), "B");
        assert_eq!(unit_letter(26), "Z");
        assert_eq!(unit_letter(27), "AA");
        assert_eq!(unit_letter(0), "A");
    }

    #[test]
    fn a_unit_shows_its_letter_after_the_shared_reference() {
        let info = PartInfo {
            prefix: "U".into(),
            index: Some(3),
            ..PartInfo::default()
        };
        let mut part = Part::new(Vec::new(), Some(info));
        assert_eq!(part.reference_text(), "U3");
        part.unit = Some(Unit {
            group: Uuid::new_v4(),
            number: 2,
            count: 4,
            name: String::new(),
        });
        assert_eq!(part.reference_text(), "U3B");
        part.unit.as_mut().unwrap().name = "P".into();
        assert_eq!(part.reference_text(), "U3P");
    }

    #[test]
    fn reassigning_ids_recurses_into_grouped_parts() {
        let unit_group = Uuid::new_v4();
        let mut member = Part::new(Vec::new(), None);
        member.unit = Some(Unit {
            group: unit_group,
            number: 1,
            count: 2,
            name: "A".into(),
        });
        let mut part = Part::new(Vec::new(), None);
        part.grouped_from = vec![member];
        let old_member = part.grouped_from[0].id;
        part.reassign_ids();
        assert_ne!(part.grouped_from[0].id, old_member);
        assert_ne!(
            part.grouped_from[0].unit.as_ref().unwrap().group,
            unit_group
        );
    }

    #[test]
    fn a_placed_unit_round_trips() {
        let mut part = Part::new(Vec::new(), Some(PartInfo::default()));
        part.unit = Some(Unit {
            group: Uuid::new_v4(),
            number: 2,
            count: 4,
            name: "B".into(),
        });
        let json = serde_json::to_vec(&part).unwrap();
        let back: Part = serde_json::from_slice(&json).unwrap();
        assert_eq!(back, part);
    }

    #[test]
    fn a_multi_unit_library_part_round_trips() {
        let pin = |x| {
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, 0.0)]);
            pin.number = 1;
            pin
        };
        let mut part = Part::new(
            vec![pin(0.0)],
            Some(PartInfo {
                prefix: "U".into(),
                ..PartInfo::default()
            }),
        );
        part.units = vec![
            UnitDrawing {
                name: "A".into(),
                items: vec![pin(0.0)],
            },
            UnitDrawing {
                name: "B".into(),
                items: vec![pin(10.0)],
            },
        ];
        let json = serde_json::to_vec(&part).unwrap();
        let back: Part = serde_json::from_slice(&json).unwrap();
        assert_eq!(back, part);
        assert_eq!(back.unit_count(), 2);
        assert_eq!(back.unit_name(2), "B");
        assert_eq!(back.unit_items(2)[0].points[0], Pt::new(10.0, 0.0));
    }
}
