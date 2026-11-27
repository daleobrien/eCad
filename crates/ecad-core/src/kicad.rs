//! KiCad import.
//!
//! A small S-expression reader for KiCad 6+ files, plus a `.kicad_mod`
//! footprint converter (KiCad is y-down millimetres; eCad is y-up). The symbol
//! library and schematic importers build on the same parser.

use std::collections::HashMap;

use anyhow::{bail, Result};

use crate::board::{Footprint, Pad, PadShape};
use crate::geometry::Pt;
use crate::model::{
    Drawing, LabelField, NetStyle, Page, Part, PartField, PartInfo, PinType, Primitive,
    PrimitiveKind, Size, TitleBlock,
};

/// A KiCad S-expression: an atom or a list.
#[derive(Clone, Debug, PartialEq)]
pub enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

impl SExpr {
    fn items(&self) -> &[SExpr] {
        match self {
            SExpr::List(items) => items,
            SExpr::Atom(_) => &[],
        }
    }

    pub fn head(&self) -> Option<&str> {
        match self.items().first() {
            Some(SExpr::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn atom(&self, i: usize) -> Option<&str> {
        match self.items().get(i) {
            Some(SExpr::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn number(&self, i: usize) -> Option<f64> {
        self.atom(i).and_then(|s| s.parse().ok())
    }

    pub fn child(&self, name: &str) -> Option<&SExpr> {
        self.items().iter().find(|e| e.head() == Some(name))
    }

    pub fn children(&self, name: &str) -> Vec<&SExpr> {
        self.items()
            .iter()
            .filter(|e| e.head() == Some(name))
            .collect()
    }

    pub fn is_hidden(&self) -> bool {
        self.items()
            .iter()
            .any(|e| matches!(e, SExpr::Atom(a) if a == "hide"))
    }
}

/// Parse a KiCad file's text into one [`SExpr`] tree.
pub fn parse(text: &str) -> Result<SExpr> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let value = parse_value(bytes, &mut i)?;
    Ok(value)
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn skip_space(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && is_space(bytes[*i]) {
        *i += 1;
    }
}

fn parse_value(bytes: &[u8], i: &mut usize) -> Result<SExpr> {
    skip_space(bytes, i);
    if *i >= bytes.len() {
        bail!("unexpected end of file");
    }
    match bytes[*i] {
        b'(' => {
            *i += 1;
            let mut items = Vec::new();
            loop {
                skip_space(bytes, i);
                if *i >= bytes.len() {
                    bail!("unclosed list");
                }
                if bytes[*i] == b')' {
                    *i += 1;
                    break;
                }
                items.push(parse_value(bytes, i)?);
            }
            Ok(SExpr::List(items))
        }
        b')' => bail!("unexpected ')'"),
        b'"' => {
            *i += 1;
            let mut s = String::new();
            while *i < bytes.len() {
                let c = bytes[*i];
                if c == b'\\' && *i + 1 < bytes.len() {
                    s.push(bytes[*i + 1] as char);
                    *i += 2;
                    continue;
                }
                if c == b'"' {
                    *i += 1;
                    break;
                }
                s.push(c as char);
                *i += 1;
            }
            Ok(SExpr::Atom(s))
        }
        _ => {
            let start = *i;
            while *i < bytes.len() {
                let c = bytes[*i];
                if is_space(c) || c == b'(' || c == b')' || c == b'"' {
                    break;
                }
                *i += 1;
            }
            Ok(SExpr::Atom(
                String::from_utf8_lossy(&bytes[start..*i]).into_owned(),
            ))
        }
    }
}

/// Convert a `.kicad_mod` footprint to an eCad [`Footprint`].
pub fn import_footprint(text: &str) -> Result<Footprint> {
    let root = parse(text)?;
    let head = root.head();
    if head != Some("footprint") && head != Some("module") {
        bail!("this file isn't a KiCad footprint (.kicad_mod)");
    }

    // KiCad y runs down; flip it.
    let xy = |e: Option<&SExpr>| -> Option<Pt> {
        let e = e?;
        Some(Pt::new(e.number(1)?, -e.number(2)?))
    };

    let mut pads: Vec<Pad> = Vec::new();
    let mut silk: Vec<Primitive> = Vec::new();

    for item in root.items() {
        match item.head() {
            Some("pad") => {
                let Some(center) = xy(item.child("at")) else {
                    continue;
                };
                let size = item.child("size");
                let (Some(w), Some(h)) = (
                    size.and_then(|s| s.number(1)),
                    size.and_then(|s| s.number(2)),
                ) else {
                    continue;
                };
                let shape = match item.atom(3) {
                    Some("circle") => PadShape::Circle,
                    Some("oval") => PadShape::Oval,
                    Some("roundrect") => PadShape::RoundRect,
                    _ => PadShape::Rect,
                };
                let kind = item.atom(2).unwrap_or("smd");
                let mut drill = item.child("drill").map(|d| {
                    d.items()
                        .iter()
                        .skip(1)
                        .filter_map(|e| match e {
                            SExpr::Atom(a) => a.parse::<f64>().ok(),
                            _ => None,
                        })
                        .fold(f64::INFINITY, f64::min)
                });
                if drill.map(|v| !v.is_finite()).unwrap_or(false) {
                    drill = None;
                }
                if matches!(kind, "smd" | "connect" | "np_thru_hole") {
                    drill = None;
                }
                let rotation = item
                    .child("at")
                    .and_then(|a| a.number(3))
                    .unwrap_or(0.0)
                    .to_radians();
                pads.push(Pad {
                    number: item
                        .atom(1)
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(0),
                    shape,
                    center,
                    size: Size::new(w, h),
                    rotation,
                    drill,
                });
            }
            Some("fp_line") | Some("fp_circle") | Some("fp_arc") | Some("fp_rect")
            | Some("fp_poly") => {
                if item.child("layer").and_then(|l| l.atom(1)) != Some("F.SilkS") {
                    continue;
                }
                let width = item
                    .child("stroke")
                    .and_then(|s| s.child("width"))
                    .and_then(|w| w.number(1))
                    .or_else(|| item.child("width").and_then(|w| w.number(1)))
                    .unwrap_or(0.12)
                    .max(0.05);
                let make = |kind: PrimitiveKind, points: Vec<Pt>| {
                    let mut p = Primitive::new(kind, points);
                    p.line_width = width;
                    p
                };
                match item.head() {
                    Some("fp_line") => {
                        if let (Some(a), Some(b)) = (xy(item.child("start")), xy(item.child("end")))
                        {
                            silk.push(make(PrimitiveKind::Line, vec![a, b]));
                        }
                    }
                    Some("fp_circle") => {
                        if let (Some(c), Some(e)) =
                            (xy(item.child("center")), xy(item.child("end")))
                        {
                            silk.push(make(PrimitiveKind::Circle2pt, vec![c, e]));
                        }
                    }
                    Some("fp_arc") => {
                        if let (Some(a), Some(m), Some(b)) = (
                            xy(item.child("start")),
                            xy(item.child("mid")),
                            xy(item.child("end")),
                        ) {
                            silk.push(make(PrimitiveKind::Arc3pt, vec![a, m, b]));
                        }
                    }
                    Some("fp_rect") => {
                        if let (Some(a), Some(b)) = (xy(item.child("start")), xy(item.child("end")))
                        {
                            let corners = [a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)];
                            for k in 0..4 {
                                silk.push(make(
                                    PrimitiveKind::Line,
                                    vec![corners[k], corners[(k + 1) % 4]],
                                ));
                            }
                        }
                    }
                    _ => {
                        let pts: Vec<Pt> = item
                            .child("pts")
                            .map(|p| {
                                p.children("xy")
                                    .iter()
                                    .filter_map(|e| xy(Some(e)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        if pts.len() > 1 {
                            for k in 0..pts.len() {
                                silk.push(make(
                                    PrimitiveKind::Line,
                                    vec![pts[k], pts[(k + 1) % pts.len()]],
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let name = root
        .atom(1)
        .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
        .unwrap_or_default();
    let description = root
        .child("descr")
        .and_then(|d| d.atom(1))
        .unwrap_or("")
        .to_string();
    Ok(Footprint {
        name,
        pads,
        silk,
        description,
    })
}

/// eCad units per KiCad millimetre (2.54 mm = ten 100-mil grid steps).
const SCALE: f64 = 10.0 / 2.54;

fn round(p: Pt) -> Pt {
    Pt::new((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6)
}

/// Places symbol-space points (KiCad symbols are y-up) in the drawing.
#[derive(Copy, Clone)]
struct Placement {
    origin: Pt,
    rotation: f64,
    mirror_x: bool,
    mirror_y: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            origin: Pt::ORIGIN,
            rotation: 0.0,
            mirror_x: false,
            mirror_y: false,
        }
    }
}

impl Placement {
    fn point(&self, x: f64, y: f64) -> Pt {
        let (sx, sy) = (x * SCALE, y * SCALE);
        let mut vx = sx * self.rotation.cos() - sy * self.rotation.sin();
        let mut vy = sx * self.rotation.sin() + sy * self.rotation.cos();
        if self.mirror_x {
            vy = -vy;
        }
        if self.mirror_y {
            vx = -vx;
        }
        round(Pt::new(self.origin.x + vx, self.origin.y + vy))
    }

    fn angle(&self, a: f64) -> f64 {
        let mut b = a + self.rotation;
        if self.mirror_x {
            b = -b;
        }
        if self.mirror_y {
            b = std::f64::consts::PI - b;
        }
        b
    }
}

fn point_expr(e: Option<&SExpr>, placement: &Placement) -> Option<Pt> {
    let e = e?;
    Some(placement.point(e.number(1)?, e.number(2)?))
}

fn unit_letter(unit: i32) -> String {
    ((64 + unit.clamp(1, 26)) as u8 as char).to_string()
}

fn pin_type(word: &str) -> PinType {
    match word {
        "input" => PinType::Input,
        "output" | "power_out" => PinType::Output,
        "bidirectional" | "tri_state" => PinType::Bidirectional,
        "power_in" => PinType::Power,
        "open_collector" | "open_emitter" => PinType::OpenCollector,
        "no_connect" => PinType::NoConnect,
        _ => PinType::Passive,
    }
}

fn units(symbol: &SExpr) -> Vec<(i32, i32, &SExpr)> {
    let mut out = Vec::new();
    for sub in symbol.children("symbol") {
        let Some(name) = sub.atom(1) else {
            continue;
        };
        let parts: Vec<&str> = name.split('_').collect();
        if parts.len() < 3 {
            continue;
        }
        let (Ok(unit), Ok(style)) = (
            parts[parts.len() - 2].parse::<i32>(),
            parts[parts.len() - 1].parse::<i32>(),
        ) else {
            continue;
        };
        out.push((unit, style, sub));
    }
    out
}

fn unit_count(symbol: &SExpr) -> i32 {
    units(symbol)
        .iter()
        .map(|(unit, _, _)| *unit)
        .max()
        .unwrap_or(1)
        .max(1)
}

fn stroke_width(shape: &SExpr) -> f64 {
    let w = shape
        .child("stroke")
        .and_then(|s| s.child("width"))
        .and_then(|w| w.number(1))
        .unwrap_or(0.0);
    if w > 0.0 {
        (w * SCALE).max(0.3)
    } else {
        0.5
    }
}

fn filled(shape: &SExpr) -> bool {
    shape
        .child("fill")
        .and_then(|f| f.child("type"))
        .and_then(|t| t.atom(1))
        == Some("outline")
}

fn primitives_of(symbol: &SExpr, unit: i32, placement: &Placement) -> Vec<Primitive> {
    let names_hidden = symbol
        .child("pin_names")
        .map(|p| p.is_hidden())
        .unwrap_or(false);
    let mut items = Vec::new();
    for (u, style, body) in units(symbol) {
        if (u != 0 && u != unit) || style > 1 {
            continue;
        }
        for shape in body.items() {
            items.extend(primitives_from(shape, placement, names_hidden));
        }
    }
    items
}

fn primitives_from(shape: &SExpr, placement: &Placement, names_hidden: bool) -> Vec<Primitive> {
    let width = stroke_width(shape);
    let make = |kind: PrimitiveKind, points: Vec<Pt>| -> Primitive {
        let mut p = Primitive::new(kind, points);
        p.line_width = width;
        p.filled = filled(shape) && p.can_fill();
        p
    };
    let pts: Vec<Pt> = shape
        .child("pts")
        .map(|p| {
            p.children("xy")
                .into_iter()
                .filter_map(|e| point_expr(Some(e), placement))
                .collect()
        })
        .unwrap_or_default();
    match shape.head() {
        Some("rectangle") => {
            if let (Some(a), Some(b)) = (shape.child("start"), shape.child("end")) {
                if let (Some(x0), Some(y0), Some(x1), Some(y1)) =
                    (a.number(1), a.number(2), b.number(1), b.number(2))
                {
                    return vec![make(
                        PrimitiveKind::Rectangle,
                        vec![
                            placement.point(x0, y0),
                            placement.point(x0, y1),
                            placement.point(x1, y1),
                            placement.point(x1, y0),
                        ],
                    )];
                }
            }
            Vec::new()
        }
        Some("polyline") => pts
            .windows(2)
            .map(|w| make(PrimitiveKind::Line, vec![w[0], w[1]]))
            .collect(),
        Some("circle") => {
            if let Some(c) = shape.child("center") {
                if let (Some(cx), Some(cy), Some(r)) = (
                    c.number(1),
                    c.number(2),
                    shape.child("radius").and_then(|r| r.number(1)),
                ) {
                    return vec![make(
                        PrimitiveKind::Circle2pt,
                        vec![placement.point(cx, cy), placement.point(cx + r, cy)],
                    )];
                }
            }
            Vec::new()
        }
        Some("arc") => {
            if let (Some(a), Some(m), Some(b)) = (
                point_expr(shape.child("start"), placement),
                point_expr(shape.child("mid"), placement),
                point_expr(shape.child("end"), placement),
            ) {
                vec![make(PrimitiveKind::Arc3pt, vec![a, m, b])]
            } else {
                Vec::new()
            }
        }
        Some("bezier") => {
            if pts.len() == 4 {
                vec![make(PrimitiveKind::Bezier, pts)]
            } else {
                Vec::new()
            }
        }
        Some("text") => {
            if shape.is_hidden() {
                return Vec::new();
            }
            if let Some(at) = shape.child("at") {
                if let Some(p) = point_expr(Some(at), placement) {
                    let mut t = Primitive::new(PrimitiveKind::Text, vec![p]);
                    t.text = shape.atom(1).unwrap_or("").to_string();
                    t.angle = -placement.angle(at.number(3).unwrap_or(0.0).to_radians());
                    return vec![t];
                }
            }
            Vec::new()
        }
        Some("pin") => {
            let Some(at) = shape.child("at") else {
                return Vec::new();
            };
            let Some(p) = point_expr(Some(at), placement) else {
                return Vec::new();
            };
            let mut pin = Primitive::new(PrimitiveKind::Pin, vec![p]);
            pin.angle = placement.angle(at.number(3).unwrap_or(0.0).to_radians());
            pin.radius = (shape
                .child("length")
                .and_then(|l| l.number(1))
                .unwrap_or(2.54)
                * SCALE)
                .max(1.0);
            let name = shape.child("name").and_then(|n| n.atom(1)).unwrap_or("");
            pin.text = if name == "~" {
                String::new()
            } else {
                name.to_string()
            };
            pin.number = shape
                .child("number")
                .and_then(|n| n.atom(1))
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            pin.pin_type = Some(pin_type(shape.atom(1).unwrap_or("passive")));
            if names_hidden || pin.text.is_empty() {
                pin.name_hidden = Some(true);
            }
            vec![pin]
        }
        _ => Vec::new(),
    }
}

fn property<'a>(symbol: &'a SExpr, name: &str) -> Option<&'a SExpr> {
    symbol
        .children("property")
        .into_iter()
        .find(|p| p.atom(1) == Some(name))
}

fn property_value(symbol: &SExpr, name: &str) -> String {
    let v = property(symbol, name).and_then(|p| p.atom(2)).unwrap_or("");
    if v == "~" {
        String::new()
    } else {
        v.to_string()
    }
}

fn info(instance: Option<&SExpr>, library: &SExpr, symbol_name: &str) -> PartInfo {
    let value = |name: &str| -> String {
        let v = instance
            .map(|i| property_value(i, name))
            .unwrap_or_default();
        if v.is_empty() {
            property_value(library, name)
        } else {
            v
        }
    };
    let mut info = PartInfo::default();
    if let Some((prefix, index)) = PartInfo::parse_reference(&value("Reference")) {
        info.prefix = prefix;
        info.index = if instance.is_some() { index } else { None };
    }
    info.name = symbol_name.to_string();
    info.value = value("Value");
    info.footprint = value("Footprint");
    info.datasheet = value("Datasheet");
    let description = value("Description");
    info.description = if description.is_empty() {
        value("ki_description")
    } else {
        description
    };
    let known = [
        "Reference",
        "Value",
        "Footprint",
        "Datasheet",
        "Description",
        "ki_description",
        "ki_keywords",
        "ki_fp_filters",
        "ki_locked",
    ];
    for prop in instance.unwrap_or(library).children("property") {
        let Some(name) = prop.atom(1) else {
            continue;
        };
        if known.contains(&name) {
            continue;
        }
        let Some(v) = prop.atom(2).filter(|v| !v.is_empty() && *v != "~") else {
            continue;
        };
        if name.eq_ignore_ascii_case("manufacturer") {
            info.manufacturer = v.to_string();
        } else {
            info.fields.push(PartField {
                name: name.to_string(),
                value: v.to_string(),
            });
        }
    }
    info
}

fn labels(owner: &SExpr, placement: &Placement) -> Vec<Primitive> {
    let mut out = Vec::new();
    for (name, field) in [
        ("Reference", LabelField::Reference),
        ("Value", LabelField::Value),
    ] {
        let Some(prop) = property(owner, name) else {
            continue;
        };
        if prop.is_hidden() {
            continue;
        }
        let Some(at) = prop.child("at") else {
            continue;
        };
        let Some(p) = point_expr(Some(at), placement) else {
            continue;
        };
        let mut t = Primitive::new(PrimitiveKind::Text, vec![p]);
        t.field = Some(field);
        t.angle = -at.number(3).unwrap_or(0.0).to_radians();
        out.push(t);
    }
    out
}

/// One part produced by [`import_symbols`], with the file name to save it as.
pub struct ImportedPart {
    pub filename: String,
    pub part: Part,
}

/// Convert every symbol of a `.kicad_sym` library into eCad parts.
pub fn import_symbols(text: &str) -> Result<Vec<ImportedPart>> {
    let root = parse(text)?;
    if root.head() != Some("kicad_symbol_lib") {
        bail!("this file isn't a KiCad symbol library (.kicad_sym)");
    }
    let symbols = root.children("symbol");
    let mut by_name: HashMap<&str, &SExpr> = HashMap::new();
    for s in &symbols {
        if let Some(n) = s.atom(1) {
            by_name.insert(n, *s);
        }
    }
    let placement = Placement::default();
    let mut out = Vec::new();
    for symbol in &symbols {
        let Some(name) = symbol.atom(1) else {
            continue;
        };
        if symbol.child("power").is_some() {
            continue;
        }
        let body: &SExpr = match symbol
            .child("extends")
            .and_then(|e| e.atom(1))
            .and_then(|base| by_name.get(base).copied())
        {
            Some(parent) => parent,
            None => *symbol,
        };
        let count = unit_count(body);
        for unit in 1..=count {
            let mut items = primitives_of(body, unit, &placement);
            items.extend(labels(*symbol, &placement));
            if items.is_empty() {
                continue;
            }
            let mut details = info(None, *symbol, name);
            if count > 1 {
                details.fields.push(PartField {
                    name: "Unit".to_string(),
                    value: unit_letter(unit),
                });
            }
            let mut part = Part::new(items, Some(details));
            part.sync_labels();
            let safe = name.replace(|c: char| c == '/' || c == ':', "-");
            let filename = if count > 1 {
                format!("{safe} unit {}", unit_letter(unit))
            } else {
                safe
            };
            out.push(ImportedPart { filename, part });
        }
    }
    Ok(out)
}

fn paper_size(root: &SExpr) -> (f64, f64) {
    let paper = root.child("paper");
    let mut size = match paper.and_then(|p| p.atom(1)) {
        Some("A5") => (210.0, 148.0),
        Some("A4") => (297.0, 210.0),
        Some("A3") => (420.0, 297.0),
        Some("A2") => (594.0, 420.0),
        Some("A1") => (841.0, 594.0),
        Some("A0") => (1189.0, 841.0),
        Some("A") | Some("USLetter") => (279.4, 215.9),
        Some("B") => (431.8, 279.4),
        Some("USLegal") => (355.6, 215.9),
        Some("C") => (558.8, 431.8),
        Some("D") => (863.6, 558.8),
        Some("E") => (1117.6, 863.6),
        _ => (297.0, 210.0),
    };
    if let Some(p) = paper {
        if p.atom(1) == Some("User") {
            if let (Some(w), Some(h)) = (p.number(2), p.number(3)) {
                size = (w, h);
            }
        }
        if p.items()
            .iter()
            .any(|e| matches!(e, SExpr::Atom(a) if a == "portrait"))
        {
            size = (size.1, size.0);
        }
    }
    size
}

pub struct ImportResult {
    pub drawing: Drawing,
    pub notes: Vec<String>,
}

/// Convert a KiCad 6+ schematic into a one-page [`Drawing`].
pub fn import_schematic(text: &str, name: &str) -> Result<ImportResult> {
    let root = parse(text)?;
    if root.head() != Some("kicad_sch") {
        bail!("this file isn't a KiCad 6 or later schematic (.kicad_sch)");
    }
    let mut notes: Vec<String> = Vec::new();
    let (pw, ph) = paper_size(&root);
    let sheet = Size::new((pw * SCALE).ceil(), (ph * SCALE).ceil());
    let place = |at: Option<&SExpr>| -> Option<Pt> {
        let at = at?;
        Some(round(Pt::new(
            at.number(1)? * SCALE,
            (ph - at.number(2)?) * SCALE,
        )))
    };
    let sheet_placement = Placement {
        origin: Pt::new(0.0, ph * SCALE),
        rotation: 0.0,
        mirror_x: true,
        mirror_y: false,
    };

    let mut library: HashMap<&str, &SExpr> = HashMap::new();
    if let Some(lib) = root.child("lib_symbols") {
        for symbol in lib.children("symbol") {
            if let Some(id) = symbol.atom(1) {
                library.insert(id, symbol);
            }
        }
    }

    let mut page = Page::new(name.to_string());
    let mut skipped: HashMap<String, usize> = HashMap::new();

    for item in root.items() {
        match item.head() {
            Some("symbol") => {
                let Some(id) = item.child("lib_id").and_then(|l| l.atom(1)) else {
                    continue;
                };
                let Some(def) = library.get(id).copied() else {
                    continue;
                };
                let at = item.child("at");
                let Some(origin) = place(at) else {
                    continue;
                };
                let mirror = item.child("mirror").and_then(|m| m.atom(1));
                let placement = Placement {
                    origin,
                    rotation: at.and_then(|a| a.number(3)).unwrap_or(0.0).to_radians(),
                    mirror_x: mirror == Some("x"),
                    mirror_y: mirror == Some("y"),
                };
                let unit = item
                    .child("unit")
                    .and_then(|u| u.atom(1))
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(1);
                let symbol_name = id.rsplit(':').next().unwrap_or(id).to_string();

                if def.child("power").is_some() {
                    let items = primitives_of(def, unit, &placement);
                    let Some(pin) = items.iter().find(|i| i.kind == PrimitiveKind::Pin) else {
                        continue;
                    };
                    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![pin.points[0]]);
                    let given = property_value(item, "Value");
                    let label_name = if given.is_empty() {
                        symbol_name.clone()
                    } else {
                        given
                    };
                    label.text = label_name.clone();
                    let upper = label_name.to_uppercase();
                    label.net_style =
                        Some(if upper.contains("EARTH") || upper.contains("CHASSIS") {
                            NetStyle::Chassis
                        } else if upper.contains("GND")
                            || upper.contains("VSS")
                            || upper.contains("VEE")
                        {
                            if upper == "GND" || upper == "VSS" {
                                NetStyle::Ground
                            } else {
                                NetStyle::SignalGround
                            }
                        } else {
                            NetStyle::PowerBar
                        });
                    label.angle = -placement.rotation
                        + if placement.mirror_x {
                            std::f64::consts::PI
                        } else {
                            0.0
                        };
                    page.parts.push(Part::new(vec![label], None));
                    continue;
                }

                let mut items = primitives_of(def, unit, &placement);
                items.extend(labels(item, &sheet_placement));
                let mut details = info(Some(item), def, &symbol_name);
                if unit_count(def) > 1 {
                    details.fields.push(PartField {
                        name: "Unit".to_string(),
                        value: unit_letter(unit),
                    });
                    notes.push(format!(
                        "{} has several units; each came in as its own part, so Check Design \
                         will report the reference as used more than once.",
                        details.reference()
                    ));
                }
                let mut part = Part::new(items, Some(details));
                part.sync_labels();
                page.parts.push(part);
            }
            Some("wire") => {
                let pts: Vec<Pt> = item
                    .child("pts")
                    .map(|p| {
                        p.children("xy")
                            .into_iter()
                            .filter_map(|e| place(Some(e)))
                            .collect()
                    })
                    .unwrap_or_default();
                if pts.len() >= 2 {
                    page.parts.push(Part::new(
                        vec![Primitive::new(PrimitiveKind::Wire, pts)],
                        None,
                    ));
                }
            }
            Some(h @ ("label" | "global_label" | "hierarchical_label")) => {
                let Some(label_text) = item.atom(1) else {
                    continue;
                };
                let at = item.child("at");
                let Some(p) = place(at) else {
                    continue;
                };
                let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![p]);
                label.text = label_text.to_string();
                label.angle = -at.and_then(|a| a.number(3)).unwrap_or(0.0).to_radians();
                page.parts.push(Part::new(vec![label], None));
                if h == "hierarchical_label" {
                    *skipped
                        .entry("hierarchical labels (imported as net labels)".into())
                        .or_insert(0) += 1;
                }
            }
            Some("text") => {
                let Some(text) = item.atom(1) else {
                    continue;
                };
                let at = item.child("at");
                let Some(p) = place(at) else {
                    continue;
                };
                let mut t = Primitive::new(PrimitiveKind::Text, vec![p]);
                t.text = text.to_string();
                t.angle = -at.and_then(|a| a.number(3)).unwrap_or(0.0).to_radians();
                page.parts.push(Part::new(vec![t], None));
            }
            Some("polyline") => {
                let pts: Vec<Pt> = item
                    .child("pts")
                    .map(|p| {
                        p.children("xy")
                            .into_iter()
                            .filter_map(|e| place(Some(e)))
                            .collect()
                    })
                    .unwrap_or_default();
                let width = stroke_width(item);
                for w in pts.windows(2) {
                    let mut line = Primitive::new(PrimitiveKind::Line, vec![w[0], w[1]]);
                    line.line_width = width;
                    page.parts.push(Part::new(vec![line], None));
                }
            }
            Some("bus") | Some("bus_entry") => {
                *skipped.entry("buses".into()).or_insert(0) += 1;
            }
            Some("sheet") => {
                *skipped.entry("hierarchical sheets".into()).or_insert(0) += 1;
            }
            Some("image") => {
                *skipped.entry("images".into()).or_insert(0) += 1;
            }
            Some("rectangle") | Some("circle") | Some("arc") | Some("text_box") | Some("table") => {
                let key = format!("drawings ({})", item.head().unwrap_or(""));
                *skipped.entry(key).or_insert(0) += 1;
            }
            _ => {}
        }
    }

    // No-connect flags mark the pin they sit on.
    for nc in root.children("no_connect") {
        let Some(p) = place(nc.child("at")) else {
            continue;
        };
        for part in &mut page.parts {
            for item in &mut part.items {
                if item.kind == PrimitiveKind::Pin
                    && item
                        .points
                        .first()
                        .map(|q| q.distance(p) < crate::netlist::TOLERANCE)
                        .unwrap_or(false)
                {
                    item.no_connect = Some(true);
                }
            }
        }
    }
    let _ = page.tidy_wires();

    let mut skipped_list: Vec<(String, usize)> = skipped.into_iter().collect();
    skipped_list.sort_by(|a, b| a.0.cmp(&b.0));
    for (what, count) in skipped_list {
        notes.push(format!("Left out {count} {what}."));
    }

    let mut drawing = Drawing {
        sheet_size: sheet,
        pages: vec![page],
        title_block: None,
    };
    if let Some(title) = root.child("title_block") {
        let mut block = TitleBlock::default();
        block.title = title
            .child("title")
            .and_then(|t| t.atom(1))
            .unwrap_or("")
            .to_string();
        block.revision = title
            .child("rev")
            .and_then(|t| t.atom(1))
            .unwrap_or("")
            .to_string();
        block.date = title
            .child("date")
            .and_then(|t| t.atom(1))
            .unwrap_or("")
            .to_string();
        block.company = title
            .child("company")
            .and_then(|t| t.atom(1))
            .unwrap_or("")
            .to_string();
        drawing.title_block = Some(block);
    }

    Ok(ImportResult { drawing, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lists_and_atoms() {
        let e = parse(r#"(a "hello world" (b 1 2))"#).unwrap();
        assert_eq!(e.head(), Some("a"));
        assert_eq!(e.atom(1), Some("hello world"));
        assert_eq!(e.child("b").and_then(|b| b.number(2)), Some(2.0));
    }

    #[test]
    fn imports_a_footprint() {
        let text = r#"(footprint "Test:0603" (layer "F.Cu") (descr "chip")
            (pad "1" smd rect (at -0.8 0) (size 0.8 0.9) (layers "F.Cu"))
            (pad "2" smd rect (at 0.8 0) (size 0.8 0.9))
            (fp_line (start -1 -0.5) (end 1 -0.5) (layer "F.SilkS") (stroke (width 0.12)))
            (fp_line (start 1 0.5) (end -1 0.5) (layer "F.Fab"))
        )"#;
        let fp = import_footprint(text).unwrap();
        assert_eq!(fp.name, "0603");
        assert_eq!(fp.description, "chip");
        assert_eq!(fp.pads.len(), 2);
        assert_eq!(fp.pads[0].number, 1);
        assert!((fp.pads[0].center.x + 0.8).abs() < 1e-9);
        // y is flipped: KiCad 0 stays 0 here; the size is carried through.
        assert_eq!(fp.pads[0].size, Size::new(0.8, 0.9));
        // Only the F.SilkS line becomes silkscreen.
        assert_eq!(fp.silk.len(), 1);
    }

    #[test]
    fn rejects_a_non_footprint() {
        assert!(import_footprint("(kicad_sch (version 20211123))").is_err());
    }

    #[test]
    fn imports_symbols() {
        let text = r#"(kicad_symbol_lib (version 20211014)
          (symbol "Device:R"
            (property "Reference" "R" (at 0 0 0))
            (property "Value" "R" (at 0 0 0))
            (symbol "R_0_1"
              (rectangle (start -1 -2) (end 1 2) (stroke (width 0.2)) (fill (type none))))
            (symbol "R_1_1"
              (pin passive line (at -3 0 0) (length 2) (name "~" (effects)) (number "1" (effects)))
              (pin passive line (at 3 0 180) (length 2) (name "~" (effects)) (number "2" (effects))))
          )
        )"#;
        let parts = import_symbols(text).unwrap();
        assert_eq!(parts.len(), 1);
        let part = &parts[0].part;
        assert!(part.items.iter().any(|i| i.kind == PrimitiveKind::Pin));
        assert!(part
            .items
            .iter()
            .any(|i| i.kind == PrimitiveKind::Rectangle));
        assert_eq!(part.info.as_ref().unwrap().prefix, "R");
    }

    #[test]
    fn imports_a_schematic() {
        let text = r#"(kicad_sch (version 20211123) (paper "A4")
          (lib_symbols (symbol "Device:R"
            (property "Reference" "R" (at 0 0 0))
            (property "Value" "R" (at 0 0 0))
            (symbol "R_0_1"
              (rectangle (start -1 -2) (end 1 2) (stroke (width 0.2)) (fill (type none))))
            (symbol "R_1_1"
              (pin passive line (at -3 0 0) (length 2) (name "~" (effects)) (number "1" (effects)))
              (pin passive line (at 3 0 180) (length 2) (name "~" (effects)) (number "2" (effects))))))
          (symbol (lib_id "Device:R") (at 100 100 0) (unit 1)
            (property "Reference" "R1" (at 100 95 0))
            (property "Value" "10k" (at 100 105 0)))
          (wire (pts (xy 90 100) (xy 110 100)))
          (label "NET" (at 100 90 0))
        )"#;
        let result = import_schematic(text, "test").unwrap();
        let page = &result.drawing.pages[0];
        assert!(page.parts.iter().any(|p| p
            .info
            .as_ref()
            .map(|i| i.reference() == "R1")
            .unwrap_or(false)));
        assert!(page
            .parts
            .iter()
            .any(|p| p.items.iter().any(|i| i.kind == PrimitiveKind::Wire)));
        assert!(page.parts.iter().any(|p| p
            .items
            .iter()
            .any(|i| i.kind == PrimitiveKind::NetLabel && i.text == "NET")));
        assert!(result.drawing.title_block.is_none());
    }
}
