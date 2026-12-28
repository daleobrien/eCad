//! Parts from the lists: a symbol from the pin table (`pin_table`),
//! or drawn as another part is, with its details and datasheet facts. A part
//! that comes in several packages is a file for each. A board's pins can go
//! down the symbol's sides as they do on the board, and its interfaces
//! (I2C, SPI, UART…) are declared, so they connect in one go.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{bail, Context, Result};
use ecad_core::document::load_part;
use ecad_core::geometry::Pt;
use ecad_core::model::{LabelField, Part, PartInfo, Port, PortPin, Primitive, PrimitiveKind};
use ecad_core::pin_table::{self, PinRow};
use ecad_core::plot::label_look;
use ecad_core::primitive::approx_text_size;
use ecad_core::{footprints, interface, knowledge};
use uuid::Uuid;

use crate::list::Block;
use crate::{Content, Made};

/// How far a label is from the box, as on the pin headers.
const LABEL_GAP: f64 = 5.0;
/// How far a name beside a drawing starts from it.
const NAME_GAP: f64 = 1.0;

/// How far out a pad is, as a part of the board's half width, to be in a row
/// down its side rather than under it.
const SIDE: f64 = 0.7;

/// The files `block` makes. What it's drawn like is looked for in `symbols`,
/// and its packages in `made`, then both in `library`.
pub fn make(
    block: &Block,
    symbols: &BTreeMap<String, Part>,
    made: &[Made],
    library: &Path,
) -> Result<Vec<Made>> {
    let once = [
        "description",
        "maker",
        "datasheet",
        "checked",
        "prefix",
        "in",
        "like",
        "layout",
        "ports",
        "value",
    ];
    block.allow(&once, &["pin", "also", "port", "fact", "field"])?;
    let plain = is_plain(block);
    if !plain {
        block.need("maker")?;
    }
    if !plain || block.get("datasheet").is_some() {
        block.need("checked")?;
    }
    let name = block.name.rsplit('/').next().unwrap_or_default();
    let always: Vec<PinRow> = block.all("pin").map(pin).collect::<Result<_>>()?;
    let also: Vec<PinRow> = block.all("also").map(pin).collect::<Result<_>>()?;
    let every: Vec<PinRow> = always.iter().chain(&also).cloned().collect();
    let numbers: BTreeSet<i32> = every.iter().map(|r| r.number).collect();
    if every.is_empty() && block.get("like").is_none() {
        bail!("{name}: a box needs pins");
    }
    if numbers.len() != every.len() {
        bail!("{name}: a number twice");
    }
    let every_info = info(block, name, &every)?;
    let mut unused: BTreeSet<i32> = also.iter().map(|r| r.number).collect();
    let mut parts = Vec::new();
    for package in block.need("in")?.split(',').map(str::trim) {
        let (package, suffix) = match package.split_once(" as ") {
            Some((package, suffix)) => (package.trim(), suffix.trim()),
            None => (package, package),
        };
        let pads = pads(package, made, library)
            .with_context(|| format!("{name}: there's no footprint {package}"))?;
        let in_package = |n: i32| pads.contains_key(&n);
        let extra = also.iter().filter(|r| in_package(r.number));
        let rows: Vec<PinRow> = always.iter().chain(extra).cloned().collect();
        let numbers: BTreeSet<i32> = rows.iter().map(|r| r.number).collect();
        if !pads.keys().eq(numbers.iter()) {
            bail!("{name}: its pins aren't the pads of {package}");
        }
        unused.retain(|n| !in_package(*n));
        let mut part = match (block.get("like"), block.get("layout")) {
            (Some(like), None) => {
                let drawing = match symbols.get(like) {
                    Some(symbol) => symbol.clone(),
                    None => load_part(library.join(format!("{like}.ecadpart")))
                        .with_context(|| format!("like {like}"))?,
                };
                drawn_as(drawing, &rows).with_context(|| format!("{name}, like {like}"))?
            }
            (None, None) => labelled(pin_table::symbol(&rows, name)),
            (None, Some("board")) => labelled(as_the_board(&rows, &pads, name)),
            _ => bail!("{name}: the layout is \"board\", without a like"),
        };
        let mut info = PartInfo {
            footprint: package.to_string(),
            ..every_info.clone()
        };
        for fact in &mut info.facts {
            fact.pins.retain(|n| in_package(*n));
        }
        info.facts.retain(|fact| !fact.pins.is_empty());
        info.ports
            .retain(|port| port.pins.iter().all(|p| in_package(p.pin)));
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
        let path = match suffix {
            "-" => block.name.clone(),
            _ => format!("{}.{suffix}", block.name),
        };
        parts.push(Made::part(format!("{path}.ecadpart"), named(part, &path)));
    }
    if let Some(number) = unused.first() {
        bail!("{name}: no package has the pin {number}");
    }
    Ok(parts)
}

/// Whether `block` is any maker's part of some value, a 100 nF capacitor:
/// it has a value but no maker.
fn is_plain(block: &Block) -> bool {
    block.get("value").is_some() && block.get("maker").is_none()
}

/// `1 GND ground`, or `1 ~ passive` for a pin with no name.
fn pin(text: &str) -> Result<PinRow> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [number, name, kind] = words[..] else {
        bail!("pin {text}: give its number, name and type");
    };
    let pin_type = pin_table::type_word(kind);
    Ok(PinRow {
        number: number.parse().with_context(|| format!("pin {text}"))?,
        name: name.trim_start_matches('~').to_string(),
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
        name: if is_plain(block) { "" } else { name }.to_string(),
        value: block.get("value").unwrap_or_default().to_string(),
        manufacturer: block.get("maker").unwrap_or_default().to_string(),
        description: block.need("description")?.to_string(),
        datasheet: match is_plain(block) {
            true => block.get("datasheet").unwrap_or_default().to_string(),
            false => block.need("datasheet")?.to_string(),
        },
        facts: facts.collect::<Result<_>>()?,
        ports: ports(block, name, &pins)?,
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

/// The interfaces: those the `port` lines give, then with `ports named` the
/// ones the pins' names show, but for names already taken.
fn ports(block: &Block, name: &str, pins: &[(i32, String)]) -> Result<Vec<Port>> {
    let given = block.all("port").map(|line| port(line, pins));
    let mut ports: Vec<Port> = given
        .collect::<Result<_>>()
        .with_context(|| name.to_string())?;
    match block.get("ports") {
        Some("named") => {
            for port in interface::suggest(pins) {
                if ports.iter().all(|p| p.name != port.name) {
                    ports.push(port);
                }
            }
        }
        Some(other) => bail!("{name}: ports is \"named\", not {other}"),
        None => {}
    }
    Ok(ports)
}

/// `I2C0 I2C SDA=GP4 SCL=GP5`: its name, its kind and each role's pin, by
/// name or number.
fn port(line: &str, pins: &[(i32, String)]) -> Result<Port> {
    let mut words = line.split_whitespace();
    let (Some(name), Some(kind)) = (words.next(), words.next()) else {
        bail!("port {line}: give its name, kind and pins");
    };
    let known = interface::kind(kind).with_context(|| format!("port {line}: no kind {kind}"))?;
    let mut found = Vec::new();
    for word in words {
        let (role, pin) = word
            .split_once('=')
            .with_context(|| format!("port {line}: {word} has no ="))?;
        if known.roles.iter().all(|r| r.name != role) {
            bail!("port {line}: {kind} has no {role}");
        }
        let named: Vec<i32> = pins
            .iter()
            .filter(|(n, name)| name == pin || n.to_string() == pin)
            .map(|(n, _)| *n)
            .collect();
        let [pin] = named[..] else {
            bail!("port {line}: {} pins are {pin}", named.len());
        };
        found.push(PortPin {
            role: role.to_string(),
            pin,
        });
    }
    let has = |role: &str| found.iter().any(|p| p.role == role);
    if known.roles.iter().any(|r| r.required && !has(r.name)) {
        bail!("port {line}: a role it needs is missing");
    }
    Ok(Port {
        name: name.to_string(),
        kind: kind.to_string(),
        pins: found,
    })
}

/// A symbol with the pins down its sides as they are on the board, from the
/// top. Those under the board go below them, on the side with fewer.
fn as_the_board(rows: &[PinRow], pads: &BTreeMap<i32, Pt>, name: &str) -> Part {
    let xs = || pads.values().map(|p| p.x);
    let (low, high) = (
        xs().fold(f64::INFINITY, f64::min),
        xs().fold(f64::NEG_INFINITY, f64::max),
    );
    let (middle, half) = ((low + high) / 2.0, (high - low) / 2.0);
    // From the top, then from the left.
    let mut order: Vec<&PinRow> = rows.iter().collect();
    order.sort_by(|a, b| {
        let (a, b) = (pads[&a.number], pads[&b.number]);
        b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x))
    });
    let out = |r: &PinRow| pads[&r.number].x - middle;
    let (side, mut under): (Vec<&PinRow>, Vec<&PinRow>) =
        order.into_iter().partition(|r| out(r).abs() >= SIDE * half);
    let (mut left, mut right): (Vec<&PinRow>, Vec<&PinRow>) =
        side.into_iter().partition(|r| out(r) < 0.0);
    under.sort_by_key(|r| r.number);
    for row in under {
        if left.len() <= right.len() {
            left.push(row);
        } else {
            right.push(row);
        }
    }
    pin_table::symbol_with_sides(&left, &right, name)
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

/// `part`'s drawing, its pins numbered and typed as `rows` has the pins of
/// the same names.
fn drawn_as(mut part: Part, rows: &[PinRow]) -> Result<Part> {
    let mut left: Vec<&PinRow> = rows.iter().collect();
    let pins = part.items.iter_mut();
    for item in pins.filter(|i| i.kind == PrimitiveKind::Pin) {
        let at = left.iter().position(|r| r.name == item.text);
        let row = left.remove(at.with_context(|| format!("no pin is called {}", item.text))?);
        item.number = row.number;
        item.pin_type = row.pin_type;
    }
    if let Some(row) = left.first() {
        bail!("it has no pin {}", row.name);
    }
    Ok(part)
}

/// Where the first pad of each number is on footprint `name`, but for 0,
/// which joins nothing.
fn pads(name: &str, made: &[Made], library: &Path) -> Option<BTreeMap<i32, Pt>> {
    let made = made.iter().find_map(|m| match &m.content {
        Content::Footprint(f) if f.name == name => Some(f.clone()),
        _ => None,
    });
    let footprint = made.or_else(|| footprints::find(library, name))?;
    let mut places = BTreeMap::new();
    for pad in footprint.pads.iter().filter(|p| p.number != 0) {
        places.entry(pad.number).or_insert(pad.center);
    }
    Some(places)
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
