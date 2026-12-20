//! Each part's shape saved once (drawing version 3; `docs/file-formats.md`).
//!
//! In memory every part keeps its own `items`. Only the saved body changes:
//! [`reduce`] finds components that look the same, turned to any angle,
//! flipped or not, linked to the library or not, saves their shape once in
//! a `shapes` table, and has each copy refer to it (`shape`) with the items
//! that make it different (`changed`, by index) in place of its `items`.
//! [`expand`] puts the items back as a file is read.
//!
//! Where a copy sits (its [`Placement`]) is its first pin's place (or its
//! first item's first point), and the flip and turn, in degrees, that bring
//! it to its shape. Turns of a whole number of quarter turns are made
//! exactly, without sines and cosines; any other turn comes back within
//! [`CLOSE`]. A copy that wouldn't, or that would save little, is saved
//! whole, as before.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};

use crate::geometry::Pt;
use crate::model::{Drawing, Part, Primitive, PrimitiveKind};
use crate::Transform;

/// How close a copy comes back, in millimetres (and radians for angles):
/// a thousandth of the Gerbers' 1e-6 mm.
pub const CLOSE: f64 = 1e-9;

/// The grid a shape's points are saved on, so saving a drawing again
/// gives the same shape, byte for byte.
const SHAPE_GRID: f64 = 1e-10;

/// The grid a copy's turn is saved on, in degrees: fine enough that a
/// point a metre out moves less than [`CLOSE`], coarse enough that working
/// it out again gives the same number.
const DEGREE_GRID: f64 = 1e-12;

/// The grid copies are matched on: copies whose shapes agree to within it
/// share one.
const KEY_GRID: f64 = 1e-6;

/// Where a copy of a shape sits: the shape flipped (left to right about
/// its origin) if `mirrored`, turned `rotation` degrees anticlockwise,
/// then moved by `offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub offset: Pt,
    pub rotation: f64,
    pub mirrored: bool,
}

impl Placement {
    /// A shape's item where this copy has it.
    pub fn apply(&self, item: &Primitive) -> Primitive {
        let mut p = item.clone();
        if self.mirrored {
            p.mirror(0.0);
        }
        turn(&mut p, self.rotation);
        p.move_by(self.offset);
        p
    }

    /// One of this copy's items, taken back to its shape.
    pub fn unapply(&self, item: &Primitive) -> Primitive {
        let mut p = item.clone();
        p.move_by(-self.offset);
        turn(&mut p, -self.rotation);
        if self.mirrored {
            p.mirror(0.0);
        }
        p
    }
}

/// Turn `item` by `degrees` anticlockwise about the origin, as
/// [`Transform::rotate`] would. A whole number of quarter turns moves its
/// points exactly.
fn turn(item: &mut Primitive, degrees: f64) {
    if degrees == 0.0 {
        return;
    }
    let quarters = degrees / 90.0;
    if quarters.fract() != 0.0 {
        item.rotate(degrees.to_radians(), Pt::ORIGIN);
        return;
    }
    for p in &mut item.points {
        *p = match (quarters as i64).rem_euclid(4) {
            0 => *p,
            1 => Pt::new(-p.y, p.x),
            2 => Pt::new(-p.x, -p.y),
            _ => Pt::new(p.y, -p.x),
        };
    }
    let a = degrees.to_radians();
    match item.kind {
        PrimitiveKind::Text | PrimitiveKind::NetLabel => item.angle -= a,
        PrimitiveKind::Pin => item.angle += a,
        _ => {}
    }
}

/// `degrees` as saved: from 0 up to 360, on [`DEGREE_GRID`], and a whole
/// number of quarter turns when it is within a hair of one.
fn tidy_degrees(degrees: f64) -> f64 {
    let d = ((degrees / DEGREE_GRID).round() * DEGREE_GRID).rem_euclid(360.0);
    let quarter = (d / 90.0).round() * 90.0;
    let d = if (d - quarter).abs() < 1e-9 {
        quarter
    } else {
        d
    };
    if d >= 360.0 {
        0.0
    } else {
        d + 0.0
    }
}

/// Whether two items are the same, their points and angle to within
/// [`CLOSE`].
pub fn close(a: &Primitive, b: &Primitive) -> bool {
    if a.points.len() != b.points.len() || (a.angle - b.angle).abs() > CLOSE {
        return false;
    }
    let near = a
        .points
        .iter()
        .zip(&b.points)
        .all(|(p, q)| (p.x - q.x).abs() <= CLOSE && (p.y - q.y).abs() <= CLOSE);
    if !near {
        return false;
    }
    let mut b = b.clone();
    b.points.clone_from(&a.points);
    b.angle = a.angle;
    *a == b
}

/// The point a copy's placement starts from: its first pin's place, else
/// its first item's first point.
fn anchor(part: &Part) -> Pt {
    part.reference_point()
}

/// Which way a copy faces, in degrees: from its anchor to the first point
/// of its drawing (not its labels) that's somewhere else. Copies turned
/// against each other face apart by that turn. 0 for a copy that's all
/// one point.
fn facing(part: &Part, anchor: Pt) -> f64 {
    part.items
        .iter()
        .filter(|item| item.field.is_none())
        .flat_map(|item| item.points.iter())
        .find(|p| p.distance(anchor) > KEY_GRID)
        .map_or(0.0, |p| (p.y - anchor.y).atan2(p.x - anchor.x).to_degrees())
}

/// A copy's shape as `placement` sees it, as text that copies with the
/// same shape share: its items taken back, points and angles on
/// [`KEY_GRID`]. What each copy has of its own is left out: its field
/// labels, and its pins' numbers, names, types and no-connect marks (a
/// swap or a mark); `changed` keeps those.
fn key(part: &Part, placement: &Placement) -> String {
    let grid = |v: f64| (v / KEY_GRID).round() as i64;
    let items: Vec<Value> = part
        .items
        .iter()
        .filter(|item| item.field.is_none())
        .map(|item| {
            let item = placement.unapply(item);
            let mut value = serde_json::to_value(&item).unwrap_or(Value::Null);
            if let Value::Object(map) = &mut value {
                let points: Vec<Value> = item
                    .points
                    .iter()
                    .map(|p| json!([grid(p.x), grid(p.y)]))
                    .collect();
                map.insert("points".into(), Value::Array(points));
                let angle = grid(item.angle.rem_euclid(TAU)) % grid(TAU);
                map.insert("angle".into(), json!(angle));
                if item.kind == PrimitiveKind::Pin {
                    for own in ["number", "text", "pin_type", "no_connect"] {
                        map.remove(own);
                    }
                }
                // In sorted order: with serde_json's `preserve_order` a
                // removal moves the last key, so the order would depend
                // on what was removed.
                let sorted: BTreeMap<String, Value> = std::mem::take(map).into_iter().collect();
                map.extend(sorted);
            }
            value
        })
        .collect();
    serde_json::to_string(&items).unwrap_or_default()
}

/// The placement that brings `part` to its shape. Flipped or not, it is
/// turned so it faces along +x (see [`facing`]), then a further quarter
/// turn or none: of those eight, the one whose key sorts first, so copies
/// turned or flipped against each other, by any angle, pick the same
/// shape.
fn placement_of(part: &Part) -> (Placement, String) {
    let offset = anchor(part);
    let faces = facing(part, offset);
    let mut best: Option<(Placement, String)> = None;
    for mirrored in [false, true] {
        // Flipped, a shape facing +x faces -x before it's turned.
        let base = if mirrored { faces - 180.0 } else { faces };
        for quarter in 0..4 {
            let placement = Placement {
                offset,
                rotation: tidy_degrees(base + 90.0 * f64::from(quarter)),
                mirrored,
            };
            let key = key(part, &placement);
            if best.as_ref().is_none_or(|(_, k)| key < *k) {
                best = Some((placement, key));
            }
        }
    }
    best.expect("eight placements tried")
}

/// A 64-bit FNV-1a fingerprint of `text`, in hex.
fn fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Where a part sits in the saved body: `[("pages", 0), ("parts", 3)]`.
type Path = Vec<(&'static str, usize)>;

/// Every component in the drawing with where it sits in the body: the
/// pages' parts, the parts groups were made from, and blocks' parts.
fn components(drawing: &Drawing) -> Vec<(Path, &Part)> {
    fn walk<'a>(
        parts: &'a [Part],
        path: &Path,
        key: &'static str,
        out: &mut Vec<(Path, &'a Part)>,
    ) {
        for (index, part) in parts.iter().enumerate() {
            let mut here = path.clone();
            here.push((key, index));
            if part.info.is_some() && !part.items.is_empty() {
                out.push((here.clone(), part));
            }
            walk(&part.grouped_from, &here, "grouped_from", out);
        }
    }
    let mut out = Vec::new();
    for (index, page) in drawing.pages.iter().enumerate() {
        walk(&page.parts, &vec![("pages", index)], "parts", &mut out);
    }
    for (index, block) in drawing.blocks.iter().enumerate() {
        walk(&block.parts, &vec![("blocks", index)], "parts", &mut out);
    }
    out
}

/// The part object at `path` in `body`.
fn at<'a>(body: &'a mut Value, path: &Path) -> Option<&'a mut Map<String, Value>> {
    let mut value = body;
    for (key, index) in path {
        value = value.get_mut(*key)?.get_mut(*index)?;
    }
    value.as_object_mut()
}

/// A copy redrawn from `shape` at `placement`, with `part`'s own details
/// on its labels and its `changed` items put in.
fn rebuild(
    part: &Part,
    shape: &[Primitive],
    placement: &Placement,
    changed: &[(usize, Primitive)],
) -> Result<Vec<Primitive>> {
    let mut copy = part.clone();
    copy.items = shape.iter().map(|item| placement.apply(item)).collect();
    copy.sync_labels();
    for (index, item) in changed {
        let Some(slot) = copy.items.get_mut(*index) else {
            bail!("a changed item past the end of its shape");
        };
        *slot = item.clone();
    }
    Ok(copy.items)
}

/// Save each shape that two or more copies share once: `body` is
/// `drawing` as saved, and gains `shapes`, with each such copy's `items`
/// replaced by `shape` and `changed`.
pub fn reduce(drawing: &Drawing, body: &mut Value) -> Result<()> {
    let found = components(drawing);
    // Copies by the shape they'd share.
    let mut by_key: BTreeMap<String, Vec<(usize, Placement)>> = BTreeMap::new();
    for (index, (_, part)) in found.iter().enumerate() {
        let (placement, key) = placement_of(part);
        by_key.entry(key).or_default().push((index, placement));
    }
    let on_grid = |v: f64| (v / SHAPE_GRID).round() * SHAPE_GRID + 0.0;
    let mut shapes: BTreeMap<String, Value> = BTreeMap::new();
    for (key, copies) in by_key {
        if copies.len() < 2 {
            continue;
        }
        // The shape: the first copy taken back, labels and all.
        let (first, first_placement) = copies[0];
        let first_part = found[first].1;
        let shape: Vec<Primitive> = first_part
            .items
            .iter()
            .map(|item| {
                let mut item = first_placement.unapply(item);
                for p in &mut item.points {
                    *p = Pt::new(on_grid(p.x), on_grid(p.y));
                }
                item
            })
            .collect();
        let mut id = fingerprint(&key);
        while shapes.contains_key(&id) {
            id = fingerprint(&format!("{id}{key}"));
        }
        // Each copy: what differs from the shape, or whole if that's most.
        let mut reduced = Vec::new();
        for (index, placement) in copies {
            let part = found[index].1;
            let Ok(rebuilt) = rebuild(part, &shape, &placement, &[]) else {
                continue;
            };
            if rebuilt.len() != part.items.len() {
                continue;
            }
            let changed: Vec<(usize, Primitive)> = rebuilt
                .iter()
                .zip(&part.items)
                .enumerate()
                .filter(|(_, (a, b))| !close(a, b))
                .map(|(i, (_, b))| (i, b.clone()))
                .collect();
            let changed_size = serde_json::to_vec(&changed)?.len();
            let items_size = serde_json::to_vec(&part.items)?.len();
            if changed_size >= items_size {
                continue;
            }
            // Checked as it's written: it comes back as it was.
            let back = rebuild(part, &shape, &placement, &changed)?;
            if back.len() != part.items.len()
                || !back.iter().zip(&part.items).all(|(a, b)| close(a, b))
            {
                continue;
            }
            reduced.push((index, placement, changed));
        }
        // A shape only one copy uses saves nothing.
        if reduced.len() < 2 {
            continue;
        }
        for (index, placement, changed) in reduced {
            let Some(object) = at(body, &found[index].0) else {
                continue;
            };
            object.remove("items");
            let mut shape_ref = json!({"of": id, "offset": placement.offset});
            if placement.rotation != 0.0 {
                shape_ref["rotation"] = json!(placement.rotation);
            }
            if placement.mirrored {
                shape_ref["mirrored"] = json!(true);
            }
            object.insert("shape".into(), shape_ref);
            if !changed.is_empty() {
                object.insert("changed".into(), serde_json::to_value(&changed)?);
            }
        }
        let mut entry = json!({"items": shape});
        if let Some(link) = first_part.link.as_ref() {
            entry["from"] = json!(link.path);
        }
        shapes.insert(id, entry);
    }
    if !shapes.is_empty() {
        if let Value::Object(map) = body {
            map.insert("shapes".into(), Value::Object(shapes.into_iter().collect()));
        }
    }
    Ok(())
}

/// Put back the `items` of every copy saved by [`reduce`], and take the
/// `shapes` table away, so `body` reads as a drawing.
pub fn expand(body: &mut Value) -> Result<()> {
    let Value::Object(map) = body else {
        return Ok(());
    };
    let shapes: BTreeMap<String, Vec<Primitive>> = match map.remove("shapes") {
        Some(Value::Object(shapes)) => shapes
            .into_iter()
            .map(|(id, entry)| {
                let items = entry
                    .get("items")
                    .cloned()
                    .unwrap_or(Value::Array(Vec::new()));
                Ok((id, serde_json::from_value(items)?))
            })
            .collect::<Result<_>>()?,
        _ => BTreeMap::new(),
    };
    for list in ["pages", "blocks"] {
        if let Some(Value::Array(holders)) = map.get_mut(list) {
            for holder in holders {
                if let Some(Value::Array(parts)) = holder.get_mut("parts") {
                    for part in parts {
                        expand_part(part, &shapes)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// [`expand`] for one part and the parts its group was made from.
fn expand_part(value: &mut Value, shapes: &BTreeMap<String, Vec<Primitive>>) -> Result<()> {
    if let Some(Value::Array(inner)) = value.get_mut("grouped_from") {
        for part in inner {
            expand_part(part, shapes)?;
        }
    }
    let Some(object) = value.as_object_mut() else {
        return Ok(());
    };
    let Some(shape_ref) = object.remove("shape") else {
        return Ok(());
    };
    let changed: Vec<(usize, Primitive)> = match object.remove("changed") {
        Some(changed) => serde_json::from_value(changed)?,
        None => Vec::new(),
    };
    let id = shape_ref
        .get("of")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name = object
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("?")
        .to_string();
    let Some(shape) = shapes.get(id) else {
        bail!("part {name} is drawn from shape {id}, which the file doesn't have");
    };
    let placement = Placement {
        offset: serde_json::from_value(shape_ref.get("offset").cloned().unwrap_or(json!([0, 0])))
            .with_context(|| format!("part {name}'s shape offset"))?,
        rotation: shape_ref
            .get("rotation")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        mirrored: shape_ref
            .get("mirrored")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    let part: Part = serde_json::from_value(Value::Object(object.clone()))
        .with_context(|| format!("part {name}"))?;
    let items =
        rebuild(&part, shape, &placement, &changed).with_context(|| format!("part {name}"))?;
    object.insert("items".into(), serde_json::to_value(items)?);
    Ok(())
}
