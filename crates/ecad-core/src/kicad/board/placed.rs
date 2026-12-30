//! A board file's placed footprints back in library form: each one's pads,
//! drawing and text in its own frame (a bottom one mirrored back to its top
//! form), its pads numbered, one footprint shared by placements of the same
//! shape, and what its part needs (reference, value, pins and their nets).

use std::collections::HashMap;

use super::{turn, Frame, Nets, Notes};
use crate::board::{BoardPlacement, CopperLayer, Footprint, Pad};
use crate::kicad::artwork::drawn_copper;
use crate::kicad::footprint::{attributes, has_copper, placed_pads, version_of, OwnClearance};
use crate::kicad::footprint_graphics::{graphic, layer_of, text};
use crate::kicad::symbol::pin_type;
use crate::kicad::SExpr;
use crate::pin_table::PinRow;

/// One placed footprint, for its stand-in part.
pub(crate) struct PlacedPart {
    pub reference: String,
    pub value: String,
    /// The footprint's name in the import's map.
    pub footprint: String,
    /// The footprint's other properties (Datasheet, Description…), by name.
    pub fields: Vec<(String, String)>,
    /// One per distinct numbered pad.
    pub pins: Vec<PinRow>,
    /// Pins KiCad marks as not to be connected.
    pub no_connect: Vec<i32>,
    /// The net of each pin on one.
    pub nets: Vec<(i32, String)>,
    /// Its place on the board; its part is filled in with the stand-in.
    pub placement: BoardPlacement,
}

pub(crate) struct Placed {
    pub parts: Vec<PlacedPart>,
    pub footprints: HashMap<String, Footprint>,
}

/// A copper pad with what the file says about it beyond its shape.
struct FilePad {
    name: String,
    net: Option<String>,
    function: String,
    kind: String,
    pad: Pad,
}

pub(crate) fn read(root: &SExpr, nets: &Nets, notes: &mut Notes) -> Placed {
    let mut placed = Placed {
        parts: Vec::new(),
        footprints: HashMap::new(),
    };
    // Each library name's shapes so far: the pads as text, and the name used.
    let mut shapes: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let version = version_of(root);
    for item in super::footprints(root) {
        let Some((footprint, mut part)) = one(item, version, nets, notes) else {
            continue;
        };
        let key = serde_json::to_string(&footprint.pads).unwrap_or_default();
        let base = footprint.name.clone();
        let variants = shapes.entry(base.clone()).or_default();
        let name = match variants.iter().find(|(k, _)| *k == key) {
            Some((_, name)) => name.clone(),
            None => {
                let mut n = variants.len() + 1;
                let mut name = if n > 1 {
                    format!("{base}~{n}")
                } else {
                    base.clone()
                };
                while placed.footprints.contains_key(&name) {
                    n += 1;
                    name = format!("{base}~{n}");
                }
                variants.push((key, name.clone()));
                placed.footprints.insert(
                    name.clone(),
                    Footprint {
                        name: name.clone(),
                        ..footprint
                    },
                );
                name
            }
        };
        part.footprint = name.clone();
        part.placement.footprint = name;
        placed.parts.push(part);
    }
    placed
}

/// One placed footprint as a library footprint (not yet named apart from
/// others of its library name) and its part, from a file of `version`; `None`
/// for one with no pads.
fn one(
    item: &SExpr,
    version: f64,
    nets: &Nets,
    notes: &mut Notes,
) -> Option<(Footprint, PlacedPart)> {
    let lib = item.atom(1).unwrap_or("");
    let base = lib.rsplit(':').next().unwrap_or(lib);
    let bottom = item.child("layer").and_then(|l| l.atom(1)) == Some("B.Cu");
    let frame = Frame::of(item);
    let clearance = OwnClearance::of(item, version);

    let mut footprint = Footprint {
        name: if base.is_empty() { "Footprint" } else { base }.to_string(),
        description: item
            .child("descr")
            .and_then(|d| d.atom(1))
            .unwrap_or("")
            .to_string(),
        attributes: attributes(item),
        ..Footprint::default()
    };
    let mut pads: Vec<FilePad> = Vec::new();
    let mut reference = String::new();
    let mut value = String::new();
    let mut fields: Vec<(String, String)> = Vec::new();
    for child in item.items() {
        match child.head() {
            Some("pad") => {
                let kind = child.atom(2).unwrap_or("smd");
                if kind != "np_thru_hole" && !has_copper(child) {
                    notes.count("pads with no copper (paste or mask windows) left out");
                    continue;
                }
                if child.atom(3) == Some("trapezoid") {
                    notes.count("trapezoid pads came in as rectangles");
                }
                if child.child("chamfer").is_some() {
                    notes.count("chamfered pads came in with their corners square or round");
                }
                let attribute = |name: &str| {
                    child
                        .child(name)
                        .and_then(|e| e.atom(1))
                        .unwrap_or("")
                        .to_string()
                };
                let pieces = clearance.on(child, placed_pads(child, frame.angle));
                if pieces.len() > 1 {
                    notes.count("custom-shaped pads in pieces came in as a pad per piece");
                }
                for mut pad in pieces {
                    pad.center = super::round(pad.center);
                    pad.rotation = turn(pad.rotation);
                    pads.push(FilePad {
                        name: child.atom(1).unwrap_or("").trim().to_string(),
                        net: nets.of_item(child),
                        // KiCad writes "~" for a pin with no name.
                        function: Some(attribute("pinfunction"))
                            .filter(|f| f != "~")
                            .unwrap_or_default(),
                        kind: attribute("pintype"),
                        pad,
                    });
                }
            }
            Some("fp_text") | Some("property") => {
                match (child.head(), child.atom(1), child.atom(2)) {
                    (Some("fp_text"), Some("reference"), Some(v))
                    | (Some("property"), Some("Reference"), Some(v)) => reference = v.to_string(),
                    (Some("fp_text"), Some("value"), Some(v))
                    | (Some("property"), Some("Value"), Some(v)) => value = v.to_string(),
                    (Some("property"), Some(name), Some(v))
                        if name != "Footprint" && !name.starts_with("ki_") && !v.is_empty() =>
                    {
                        fields.push((name.to_string(), v.to_string()))
                    }
                    _ => {}
                }
                if let Some(mut t) = text(child) {
                    t.rotation = turn(t.rotation - frame.angle);
                    t.at = super::round(t.at);
                    footprint.texts.push(t);
                }
            }
            Some("zone") => {}
            Some(_) => {
                if let Some(layer) = child
                    .child("layer")
                    .and_then(|l| l.atom(1))
                    .and_then(layer_of)
                {
                    footprint.graphics.extend(graphic(child, layer));
                }
            }
            None => {}
        }
    }
    let own: Vec<Pad> = pads.iter().map(|p| p.pad.clone()).collect();
    let artwork = drawn_copper(item, &own);
    if !artwork.is_empty() {
        notes.count(
            "footprints with copper drawn in them (a logo, an antenna): it came in as pads on \
             no net, but for what's within 0.5 mm of the footprint's own pads",
        );
    }
    pads.extend(artwork.into_iter().map(|pad| FilePad {
        name: String::new(),
        net: None,
        function: String::new(),
        kind: String::new(),
        pad,
    }));
    if pads.is_empty() {
        notes.count("footprints with no pads (logos and the like) left out");
        return None;
    }

    // Numbers: kept when every copper pad name is a whole number from 1,
    // else the distinct names in natural order.
    let named = |p: &FilePad| !p.name.is_empty() && !p.pad.unplated;
    let mut names: Vec<&str> = pads
        .iter()
        .filter(|p| named(p))
        .map(|p| p.name.as_str())
        .collect();
    let numeric = names.iter().all(|n| n.parse::<i32>().is_ok_and(|n| n >= 1));
    names.sort_by_key(|name| natural(name));
    names.dedup();
    let number_of: HashMap<String, i32> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let number = if numeric {
                name.parse().unwrap_or(0)
            } else {
                i as i32 + 1
            };
            (name.to_string(), number)
        })
        .collect();

    let mut pins: Vec<PinRow> = Vec::new();
    let mut no_connect: Vec<i32> = Vec::new();
    // Each pin's net. Pads that share a name but not a net (a footprint
    // that fits either way round) are a pin per net: the first net keeps
    // the name's number, each other one takes the next free number.
    let mut first_net: HashMap<i32, Option<String>> = HashMap::new();
    let mut split: HashMap<(i32, Option<String>), i32> = HashMap::new();
    let mut next_free = number_of.values().copied().max().unwrap_or(0) + 1;
    for p in &mut pads {
        p.pad.number = if named(p) {
            number_of.get(&p.name).copied().unwrap_or(0)
        } else {
            0
        };
        if p.pad.number == 0 {
            // A pad with no name on a net (a copy of a pin on the other
            // side) is a pin of its own for that net.
            let Some(net) = p.net.clone().filter(|_| !p.pad.unplated) else {
                continue;
            };
            let key = (0, Some(net));
            if let Some(&number) = split.get(&key) {
                p.pad.number = number;
                continue;
            }
            notes.count("pads with no name on a net came in as a pin of their own");
            split.insert(key, next_free);
            p.pad.number = next_free;
            next_free += 1;
        } else if let Some(net) = first_net.get(&p.pad.number) {
            if *net == p.net {
                continue;
            }
            let key = (p.pad.number, p.net.clone());
            if let Some(&number) = split.get(&key) {
                p.pad.number = number;
                continue;
            }
            notes.count(
                "pads share a name but not a net; each other net's pads are a pin of their own",
            );
            split.insert(key, next_free);
            p.pad.number = next_free;
            next_free += 1;
        }
        let number = p.pad.number;
        first_net.insert(number, p.net.clone());
        let name = if numeric {
            p.function.clone()
        } else {
            p.name.clone()
        };
        let word = p.kind.split('+').next().unwrap_or("passive");
        if p.kind.contains("no_connect") {
            no_connect.push(number);
        }
        pins.push(PinRow {
            number,
            pin_type: Some(pin_type(word, &p.function)),
            name,
        });
    }
    pins.sort_by_key(|row| row.number);
    let mut pin_nets: Vec<(i32, String)> = first_net
        .into_iter()
        .filter_map(|(number, net)| Some((number, net?)))
        .collect();
    pin_nets.sort();

    footprint.pads = pads.into_iter().map(|p| p.pad).collect();
    if bottom {
        mirror(&mut footprint);
    }
    let locked = item
        .items()
        .iter()
        .any(|e| matches!(e, SExpr::Atom(a) if a == "locked"))
        || item.child("locked").and_then(|l| l.atom(1)) == Some("yes");
    let placement = BoardPlacement {
        footprint: String::new(),
        offset: super::round(frame.at),
        rotation: turn(frame.angle + if bottom { std::f64::consts::PI } else { 0.0 }),
        side: bottom.then_some(CopperLayer::Bottom),
        locked,
        ..BoardPlacement::default()
    };
    let part = PlacedPart {
        reference,
        value,
        footprint: String::new(),
        fields,
        pins,
        no_connect,
        nets: pin_nets,
        placement,
    };
    Some((footprint, part))
}

/// A bottom footprint as KiCad stores it, flipped about its own x axis, back
/// to its top form: y negated, angles negated, faces swapped. eCad's bottom
/// placement mirrors x and turns it half round, which puts it back.
fn mirror(footprint: &mut Footprint) {
    for pad in &mut footprint.pads {
        pad.center.y = -pad.center.y;
        pad.rotation = turn(-pad.rotation);
        if let Some(offset) = &mut pad.drill_offset {
            offset.y = -offset.y;
        }
        for p in &mut pad.polygon {
            p.y = -p.y;
        }
        if pad.drill.is_none() {
            pad.back = !pad.back;
        }
    }
    for g in &mut footprint.graphics {
        for p in &mut g.item.points {
            p.y = -p.y;
        }
        g.back = !g.back;
    }
    for t in &mut footprint.texts {
        t.at.y = -t.at.y;
        t.rotation = turn(-t.rotation);
        t.back = !t.back;
    }
}

/// A name for natural order: runs of digits compare as numbers (A2 before
/// A10).
pub(crate) fn natural(name: &str) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut text = String::new();
    let mut digits = String::new();
    for c in name.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            if !digits.is_empty() {
                out.push((
                    std::mem::take(&mut text),
                    digits.parse().unwrap_or(u64::MAX),
                ));
                digits.clear();
            }
            text.push(c);
        }
    }
    out.push((text, digits.parse().unwrap_or(0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_puts_a10_after_a2_and_before_b1() {
        let mut names = vec!["B1", "A10", "A2", "A1", "EP"];
        names.sort_by_key(|name| natural(name));
        assert_eq!(names, vec!["A1", "A2", "A10", "B1", "EP"]);
    }
}
