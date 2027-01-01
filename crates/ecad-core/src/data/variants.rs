//! Variants (S6): versions of one design that fit different parts, or
//! give some a different value (a cheaper board without the USB port, a
//! 5 V build). Each variant says, per physical part, whether it's fitted
//! and any value of its own; the drawing chooses one (`Drawing.variant`),
//! or none for the design as drawn. The BOM and placement files follow the
//! variant chosen; the sheet and board show unfitted parts faded.
//!
//! A variant changes nothing on the sheet or board: every part is still
//! there, wired and placed as before.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{Drawing, Part};
use crate::units::group_id;

/// One variant: its name and what it changes, by physical part (a part's
/// id, or its units' shared group).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<Uuid, VariantPart>,
}

/// What a variant changes about one part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VariantPart {
    /// Whether it's fitted in this variant.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub fitted: bool,
    /// Its value in this variant, if not its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl Default for VariantPart {
    fn default() -> Self {
        Self {
            fitted: true,
            value: None,
        }
    }
}

impl VariantPart {
    /// Whether it changes nothing.
    fn is_plain(&self) -> bool {
        self.fitted && self.value.is_none()
    }
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// The variant `drawing` has chosen, if any.
pub fn active(drawing: &Drawing) -> Option<&Variant> {
    let name = drawing.variant.as_deref()?;
    drawing.variants.iter().find(|v| v.name == name)
}

/// What the chosen variant says of `part`.
fn change<'a>(drawing: &'a Drawing, part: &Part) -> Option<&'a VariantPart> {
    active(drawing)?.parts.get(&group_id(part))
}

/// Whether `part` is fitted in the variant chosen.
pub fn fitted(drawing: &Drawing, part: &Part) -> bool {
    change(drawing, part).is_none_or(|c| c.fitted)
}

/// `part`'s value in the variant chosen (its own, if the variant gives it
/// none).
pub fn value(drawing: &Drawing, part: &Part) -> String {
    change(drawing, part)
        .and_then(|c| c.value.clone())
        .or_else(|| part.info.as_ref().map(|i| i.value.clone()))
        .unwrap_or_default()
}

/// The parts on every page not fitted in the variant chosen (each unit of
/// a multi-unit part), by id.
pub fn unfitted(drawing: &Drawing) -> HashSet<Uuid> {
    if active(drawing).is_none() {
        return HashSet::new();
    }
    drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .filter(|p| p.info.is_some() && !fitted(drawing, p))
        .map(|p| p.id)
        .collect()
}

/// The values the variant chosen gives parts in place of their own, by
/// part id.
pub fn values(drawing: &Drawing) -> HashMap<Uuid, String> {
    let Some(variant) = active(drawing) else {
        return HashMap::new();
    };
    drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .filter_map(|p| {
            let value = variant.parts.get(&group_id(p))?.value.clone()?;
            Some((p.id, value))
        })
        .collect()
}

/// Choose variant `name`, or `None` for the design as drawn. Returns
/// whether that changed anything.
pub fn choose(drawing: &mut Drawing, name: Option<&str>) -> bool {
    let name = name.filter(|n| drawing.variants.iter().any(|v| v.name == *n));
    if drawing.variant.as_deref() == name {
        return false;
    }
    drawing.variant = name.map(str::to_string);
    true
}

/// Add a variant, named "Variant n", and choose it. Returns its name.
pub fn add(drawing: &mut Drawing) -> String {
    let n = (1..)
        .find(|n| {
            let name = format!("Variant {n}");
            !drawing.variants.iter().any(|v| v.name == name)
        })
        .unwrap_or(1);
    let name = format!("Variant {n}");
    drawing.variants.push(Variant {
        name: name.clone(),
        parts: BTreeMap::new(),
    });
    drawing.variant = Some(name.clone());
    name
}

/// Rename variant `old` to `new` (trimmed; not empty nor another's name).
pub fn rename(drawing: &mut Drawing, old: &str, new: &str) -> bool {
    let new = new.trim();
    if new.is_empty() || new == old || drawing.variants.iter().any(|v| v.name == new) {
        return false;
    }
    let Some(variant) = drawing.variants.iter_mut().find(|v| v.name == old) else {
        return false;
    };
    variant.name = new.to_string();
    if drawing.variant.as_deref() == Some(old) {
        drawing.variant = Some(new.to_string());
    }
    true
}

/// Take variant `name` away; if it was chosen, the design as drawn is.
pub fn remove(drawing: &mut Drawing, name: &str) -> bool {
    let before = drawing.variants.len();
    drawing.variants.retain(|v| v.name != name);
    if drawing.variant.as_deref() == Some(name) {
        drawing.variant = None;
    }
    drawing.variants.len() != before
}

/// Change what the chosen variant says of physical part `group`. Returns
/// whether anything changed; false with no variant chosen.
fn edit(drawing: &mut Drawing, group: Uuid, f: impl FnOnce(&mut VariantPart)) -> bool {
    let Some(name) = drawing.variant.clone() else {
        return false;
    };
    let Some(variant) = drawing.variants.iter_mut().find(|v| v.name == name) else {
        return false;
    };
    let mut part = variant.parts.get(&group).cloned().unwrap_or_default();
    let before = part.clone();
    f(&mut part);
    if part == before {
        return false;
    }
    if part.is_plain() {
        variant.parts.remove(&group);
    } else {
        variant.parts.insert(group, part);
    }
    true
}

/// Fit physical part `group` in the variant chosen, or leave it off.
pub fn set_fitted(drawing: &mut Drawing, group: Uuid, fitted: bool) -> bool {
    edit(drawing, group, |p| p.fitted = fitted)
}

/// Give physical part `group` a value of its own in the variant chosen
/// (trimmed; empty, or its own value, to take its own).
pub fn set_value(drawing: &mut Drawing, group: Uuid, value: &str) -> bool {
    let value = value.trim();
    let own = drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .find(|p| group_id(p) == group)
        .and_then(|p| p.info.as_ref())
        .map(|i| i.value.clone());
    let value = (!value.is_empty() && own.as_deref() != Some(value)).then(|| value.to_string());
    edit(drawing, group, |p| p.value = value)
}
