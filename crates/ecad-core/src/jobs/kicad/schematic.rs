use super::*;

pub(crate) fn paper_size(root: &SExpr) -> (f64, f64) {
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
    // Units of one multi-unit symbol share a reference in KiCad; give them
    // one physical-part group.
    let mut unit_groups: HashMap<String, Uuid> = HashMap::new();
    let mut noted_units: std::collections::HashSet<Uuid> = std::collections::HashSet::new();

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
                    let style = if upper.contains("EARTH") || upper.contains("CHASSIS") {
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
                    };
                    // Our symbols all point down at angle 0; KiCad's power
                    // symbols point up, so turn those round.
                    let flips = placement.mirror_x != (style == NetStyle::PowerBar);
                    label.net_style = Some(style);
                    label.angle =
                        -placement.rotation + if flips { std::f64::consts::PI } else { 0.0 };
                    page.parts.push(Part::new(vec![label], None));
                    continue;
                }

                let mut items = primitives_of(def, unit, &placement);
                items.extend(labels(item, &sheet_placement));
                let details = info(Some(item), def, &symbol_name);
                let count = unit_count(def);
                let mut part = Part::new(items, Some(details.clone()));
                if count > 1 {
                    // Only numbered units can be matched up: unannotated ones
                    // ("U?") may belong to different parts, so each stands
                    // alone until it is annotated.
                    let group = match details.index {
                        Some(_) => *unit_groups
                            .entry(format!(
                                "{}|{}",
                                details.reference().to_uppercase(),
                                symbol_name
                            ))
                            .or_insert_with(Uuid::new_v4),
                        None => Uuid::new_v4(),
                    };
                    part.unit = Some(Unit {
                        group,
                        number: unit.clamp(1, 255) as u8,
                        count: count.clamp(1, 255) as u8,
                        name: unit_letter(unit as u8),
                    });
                    if noted_units.insert(group) {
                        notes.push(format!(
                            "{} has {count} units; they came in as one part, sharing a \
                             reference and footprint.",
                            details.reference()
                        ));
                    }
                }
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
                let style = stroke_style(item);
                for w in pts.windows(2) {
                    let mut line = Primitive::new(PrimitiveKind::Line, vec![w[0], w[1]]);
                    line.line_width = width;
                    line.line_style = style;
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
        view: None,
        hop_overs: false,
        ..Drawing::default()
    };
    if let Some(title) = root.child("title_block") {
        let field = |key: &str| {
            title
                .child(key)
                .and_then(|t| t.atom(1))
                .unwrap_or("")
                .to_string()
        };
        drawing.title_block = Some(TitleBlock {
            title: field("title"),
            revision: field("rev"),
            date: field("date"),
            company: field("company"),
            ..TitleBlock::default()
        });
    }

    Ok(ImportResult { drawing, notes })
}
