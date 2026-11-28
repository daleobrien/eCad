//! Parts: a group of items with its reference, value and fields, and the
//! link back to the library part it was placed from.

use super::*;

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
}

impl Default for Part {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            items: Vec::new(),
            info: None,
            link: None,
            exploded_from: None,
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
}
