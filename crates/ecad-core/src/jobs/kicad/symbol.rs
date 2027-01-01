use super::*;

/// Places symbol-space points (KiCad symbols are y-up) in the drawing.
#[derive(Copy, Clone)]
pub(crate) struct Placement {
    pub(crate) origin: Pt,
    pub(crate) rotation: f64,
    pub(crate) mirror_x: bool,
    pub(crate) mirror_y: bool,
}

impl Placement {
    pub(crate) fn point(&self, x: f64, y: f64) -> Pt {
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

    pub(crate) fn angle(&self, a: f64) -> f64 {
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

pub(crate) fn point_expr(e: Option<&SExpr>, placement: &Placement) -> Option<Pt> {
    let e = e?;
    Some(placement.point(e.number(1)?, e.number(2)?))
}

pub(crate) use crate::model::unit_letter;

/// The type of a pin whose KiCad electrical type is `word` and whose name is
/// `name`: a power input named like a ground (GND, AGND, VSS…) is a ground.
pub(crate) fn pin_type(word: &str, name: &str) -> PinType {
    match word {
        "input" => PinType::Input,
        "output" | "power_out" => PinType::Output,
        "bidirectional" | "tri_state" => PinType::Bidirectional,
        "power_in" if is_ground_name(name) => PinType::Ground,
        "power_in" => PinType::Power,
        "open_collector" | "open_emitter" => PinType::OpenCollector,
        "no_connect" => PinType::NoConnect,
        _ => PinType::Passive,
    }
}

/// Whether a pin called `name` is a ground: GND in any form (AGND, GNDA,
/// GND2), VSS in any form (VSSA, AVSS) or 0V.
fn is_ground_name(name: &str) -> bool {
    let name = name.trim().to_uppercase();
    name.contains("GND") || name.starts_with("VSS") || name.ends_with("VSS") || name == "0V"
}

pub(crate) fn units(symbol: &SExpr) -> Vec<(i32, i32, &SExpr)> {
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

pub(crate) fn unit_count(symbol: &SExpr) -> i32 {
    units(symbol)
        .iter()
        .map(|(unit, _, _)| *unit)
        .max()
        .unwrap_or(1)
        .max(1)
}

/// The line style of a KiCad `(stroke (type …))`: dash, dot, dash_dot (and
/// dash_dot_dot, drawn as dash-dot); anything else is solid.
pub(crate) fn stroke_style(shape: &SExpr) -> LineStyle {
    match shape
        .child("stroke")
        .and_then(|s| s.child("type"))
        .and_then(|t| t.atom(1))
    {
        Some("dash") => LineStyle::Dashed,
        Some("dot") => LineStyle::Dotted,
        Some("dash_dot") | Some("dash_dot_dot") => LineStyle::DashDot,
        _ => LineStyle::Solid,
    }
}

pub(crate) fn stroke_width(shape: &SExpr) -> f64 {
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

pub(crate) fn filled(shape: &SExpr) -> bool {
    shape
        .child("fill")
        .and_then(|f| f.child("type"))
        .and_then(|t| t.atom(1))
        == Some("outline")
}

pub(crate) fn primitives_of(symbol: &SExpr, unit: i32, placement: &Placement) -> Vec<Primitive> {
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

pub(crate) fn primitives_from(
    shape: &SExpr,
    placement: &Placement,
    names_hidden: bool,
) -> Vec<Primitive> {
    let width = stroke_width(shape);
    let style = stroke_style(shape);
    let make = |kind: PrimitiveKind, points: Vec<Pt>| -> Primitive {
        let mut p = Primitive::new(kind, points);
        p.line_width = width;
        if p.can_style() {
            p.line_style = style;
        }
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
            pin.pin_type = Some(pin_type(shape.atom(1).unwrap_or("passive"), name));
            if names_hidden || pin.text.is_empty() {
                pin.name_hidden = Some(true);
            }
            vec![pin]
        }
        _ => Vec::new(),
    }
}

pub(crate) fn property<'a>(symbol: &'a SExpr, name: &str) -> Option<&'a SExpr> {
    symbol
        .children("property")
        .into_iter()
        .find(|p| p.atom(1) == Some(name))
}

pub(crate) fn property_value(symbol: &SExpr, name: &str) -> String {
    let v = property(symbol, name).and_then(|p| p.atom(2)).unwrap_or("");
    if v == "~" {
        String::new()
    } else {
        v.to_string()
    }
}

pub(crate) fn info(instance: Option<&SExpr>, library: &SExpr, symbol_name: &str) -> PartInfo {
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

pub(crate) fn labels(owner: &SExpr, placement: &Placement) -> Vec<Primitive> {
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
            None => symbol,
        };
        let count = unit_count(body);
        let mut unit_drawings: Vec<crate::model::UnitDrawing> = Vec::new();
        for unit in 1..=count {
            let mut items = primitives_of(body, unit, &placement);
            items.extend(labels(symbol, &placement));
            unit_drawings.push(crate::model::UnitDrawing {
                name: unit_letter(unit as u8),
                items,
            });
        }
        if unit_drawings.iter().all(|unit| unit.items.is_empty()) {
            continue;
        }
        let details = info(None, symbol, name);
        let mut part = if count > 1 {
            Part {
                items: unit_drawings[0].items.clone(),
                info: Some(details),
                units: unit_drawings,
                ..Part::default()
            }
        } else {
            Part::new(unit_drawings.remove(0).items, Some(details))
        };
        part.sync_labels();
        let filename = name.replace(['/', ':'], "-");
        out.push(ImportedPart { filename, part });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::pin_type;
    use crate::model::PinType;

    #[test]
    fn power_inputs_named_like_ground_are_grounds() {
        for name in ["GND", "AGND", "GNDA", "gnd2", "VSS", "AVSS", "VSSA", "0V"] {
            assert_eq!(pin_type("power_in", name), PinType::Ground, "{name}");
        }
        for name in ["VCC", "3V3", "VDD", "VBUS"] {
            assert_eq!(pin_type("power_in", name), PinType::Power, "{name}");
        }
        assert_eq!(pin_type("passive", "GND"), PinType::Passive);
        assert_eq!(pin_type("input", "D0"), PinType::Input);
    }
}
