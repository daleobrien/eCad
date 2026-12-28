//! Parts from `lists/parts.txt`: a symbol from the pin table (`pin_table`),
//! or drawn as another part is, with its details and datasheet facts. A part
//! that comes in several packages is a file for each.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Context, Result};
use ecad_core::document::load_part;
use ecad_core::geometry::Pt;
use ecad_core::model::{LabelField, Part, PartInfo, Primitive, PrimitiveKind};
use ecad_core::pin_table::{self, PinRow};
use ecad_core::plot::label_look;
use ecad_core::primitive::approx_text_size;
use ecad_core::{footprints, knowledge};
use uuid::Uuid;

use crate::list::Block;
use crate::{Content, Made};

/// How far a label is from the box, as on the pin headers.
const LABEL_GAP: f64 = 5.0;
/// How far a name beside a drawing starts from it.
const NAME_GAP: f64 = 1.0;

/// The files `block` makes. Its packages are looked for in `made`, then in
/// `library`.
pub fn make(block: &Block, made: &[Made], library: &Path) -> Result<Vec<Made>> {
    let once = [
        "description",
        "maker",
        "datasheet",
        "checked",
        "prefix",
        "in",
        "like",
    ];
    block.allow(&once, &["pin", "fact", "field"])?;
    block.need("checked")?;
    let name = block.name.rsplit('/').next().unwrap_or_default();
    let rows: Vec<PinRow> = block.all("pin").map(pin).collect::<Result<_>>()?;
    let numbers: BTreeSet<i32> = rows.iter().map(|r| r.number).collect();
    if rows.is_empty() || numbers.len() != rows.len() {
        bail!("{name}: no pins, or a number twice");
    }
    let symbol = match block.get("like") {
        Some(like) => drawn_as(&library.join(format!("{like}.ecadpart")), &rows)?,
        None => labelled(pin_table::symbol(&rows, name)),
    };
    let info = info(block, name, &rows)?;
    let mut parts = Vec::new();
    for package in block.need("in")?.split(',').map(str::trim) {
        let pads = pads(package, made, library)
            .with_context(|| format!("{name}: there's no footprint {package}"))?;
        if pads != numbers {
            bail!("{name}: its pins aren't the pads of {package}");
        }
        let path = format!("{}.{package}", block.name);
        let mut part = symbol.clone();
        let info = PartInfo {
            footprint: package.to_string(),
            ..info.clone()
        };
        let name_from = right_edge(&part) + NAME_GAP;
        for item in &mut part.items {
            if let Some(field) = item.field {
                item.text = info.text_for(field);
                if field == LabelField::Name && block.get("like").is_some() {
                    beside(item, name_from);
                }
            }
        }
        part.info = Some(info);
        parts.push(Made::part(format!("{path}.ecadpart"), named(part, &path)));
    }
    Ok(parts)
}

/// `1 GND ground`.
fn pin(text: &str) -> Result<PinRow> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [number, name, kind] = words[..] else {
        bail!("pin {text}: give its number, name and type");
    };
    let pin_type = pin_table::type_word(kind);
    Ok(PinRow {
        number: number.parse().with_context(|| format!("pin {text}"))?,
        name: name.to_string(),
        pin_type: Some(pin_type.with_context(|| format!("pin {text}: no type {kind}"))?),
    })
}

fn info(block: &Block, name: &str, rows: &[PinRow]) -> Result<PartInfo> {
    let pins: Vec<(i32, String)> = rows.iter().map(|r| (r.number, r.name.clone())).collect();
    let facts = block.all("fact").map(|line| {
        let fact = knowledge::parse(line, &pins);
        fact.map_err(|why| anyhow::anyhow!("{name}: fact {line}: {why}"))
    });
    let mut info = PartInfo {
        prefix: block.get("prefix").unwrap_or("U").to_string(),
        name: name.to_string(),
        manufacturer: block.need("maker")?.to_string(),
        description: block.need("description")?.to_string(),
        datasheet: block.need("datasheet")?.to_string(),
        facts: facts.collect::<Result<_>>()?,
        ..Default::default()
    };
    for field in block.all("field") {
        let (key, value) = field
            .split_once('=')
            .with_context(|| format!("{name}: field {field} has no ="))?;
        info.set_field(key.trim(), value.trim());
    }
    Ok(info)
}

/// `part`, a box with pins down its sides, with its reference above and its
/// name below, clear of the wires.
fn labelled(mut part: Part) -> Part {
    let body = part.items.iter();
    let body = body.filter(|i| i.kind == PrimitiveKind::Rectangle);
    let corners: Vec<Pt> = body.flat_map(|i| i.points.clone()).collect();
    let (low, high) = (corners[0], corners[2]);
    for item in &mut part.items {
        let y = match item.field {
            Some(LabelField::Reference) => high.y + LABEL_GAP,
            Some(_) => low.y - LABEL_GAP,
            None => continue,
        };
        item.points = vec![Pt::new((low.x + high.x) / 2.0, y)];
    }
    part
}

/// How far right the drawing reaches, its labels and pins left out.
fn right_edge(part: &Part) -> f64 {
    let shapes = part.items.iter().filter(|i| i.field.is_none());
    let shapes = shapes.filter(|i| i.kind != PrimitiveKind::Pin);
    let points = shapes.flat_map(|i| &i.points);
    points.map(|p| p.x).fold(f64::NEG_INFINITY, f64::max)
}

/// Slide label `item` right, if it needs it, to start no further left than
/// `x`: its place was right for a shorter name.
fn beside(item: &mut Primitive, x: f64) {
    let size = label_look(item.field, item.color).0.size;
    let half = approx_text_size(&item.text, size).0 / 2.0;
    let at = &mut item.points[0];
    at.x = at.x.max((x + half).ceil());
}

/// The drawing of the part at `path`, its pins numbered and typed as `rows`
/// has the pins of the same names.
fn drawn_as(path: &Path, rows: &[PinRow]) -> Result<Part> {
    let mut part = load_part(path).with_context(|| format!("like {}", path.display()))?;
    let mut left: Vec<&PinRow> = rows.iter().collect();
    let pins = part.items.iter_mut();
    for item in pins.filter(|i| i.kind == PrimitiveKind::Pin) {
        let at = left.iter().position(|r| r.name == item.text);
        let row = left.remove(at.with_context(|| format!("no pin is called {}", item.text))?);
        item.number = row.number;
        item.pin_type = row.pin_type;
    }
    if let Some(row) = left.first() {
        bail!("{} has no pin {}", path.display(), row.name);
    }
    Ok(part)
}

/// The pad numbers of footprint `name`, but for 0, which joins nothing.
fn pads(name: &str, made: &[Made], library: &Path) -> Option<BTreeSet<i32>> {
    let made = made.iter().find_map(|m| match &m.content {
        Content::Footprint(f) if f.name == name => Some(f.clone()),
        _ => None,
    });
    let footprint = made.or_else(|| footprints::find(library, name))?;
    let numbers = footprint.pads.iter().map(|p| p.number);
    Some(numbers.filter(|n| *n != 0).collect())
}

/// `part` with an id that comes from its `path`, so making it again gives
/// the same one (FNV-1a, 128 bits).
pub(crate) fn named(mut part: Part, path: &str) -> Part {
    let hash = path
        .bytes()
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| {
            (h ^ u128::from(b)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)
        });
    part.id = uuid::Builder::from_custom_bytes(hash.to_be_bytes()).into_uuid();
    debug_assert_ne!(part.id, Uuid::nil());
    part
}
