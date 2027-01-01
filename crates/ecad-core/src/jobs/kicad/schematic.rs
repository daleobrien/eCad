//! A KiCad schematic read as a [`Drawing`]: [`import_schematic`], with a
//! method of [`Import`] for each kind of item on the sheet.

use std::collections::HashSet;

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
    let (pw, ph) = paper_size(&root);
    let mut import = Import::new(&root, ph, name);
    for item in root.items() {
        import.item(item);
    }
    import.no_connects(&root);
    let _ = import.page.tidy_wires();
    import.note_skipped();

    let drawing = Drawing {
        sheet_size: Size::new((pw * SCALE).ceil(), (ph * SCALE).ceil()),
        pages: vec![import.page],
        title_block: title_block(&root),
        view: None,
        hop_overs: false,
        ..Drawing::default()
    };
    Ok(ImportResult {
        drawing,
        notes: import.notes,
    })
}

fn title_block(root: &SExpr) -> Option<TitleBlock> {
    let title = root.child("title_block")?;
    let field = |key: &str| {
        title
            .child(key)
            .and_then(|t| t.atom(1))
            .unwrap_or("")
            .to_string()
    };
    Some(TitleBlock {
        title: field("title"),
        revision: field("rev"),
        date: field("date"),
        company: field("company"),
        ..TitleBlock::default()
    })
}

/// The symbols the schematic keeps a copy of, by name.
fn library(root: &SExpr) -> HashMap<&str, &SExpr> {
    let mut library: HashMap<&str, &SExpr> = HashMap::new();
    if let Some(lib) = root.child("lib_symbols") {
        for symbol in lib.children("symbol") {
            if let Some(id) = symbol.atom(1) {
                library.insert(id, symbol);
            }
        }
    }
    library
}

/// How the power symbol named `name` is drawn here.
fn power_style(name: &str) -> NetStyle {
    let upper = name.to_uppercase();
    if upper.contains("EARTH") || upper.contains("CHASSIS") {
        NetStyle::Chassis
    } else if upper.contains("GND") || upper.contains("VSS") || upper.contains("VEE") {
        if upper == "GND" || upper == "VSS" {
            NetStyle::Ground
        } else {
            NetStyle::SignalGround
        }
    } else {
        NetStyle::PowerBar
    }
}

/// A schematic on its way in: the page so far, and what's needed to add each
/// item to it. Each kind of item has a method.
struct Import<'a> {
    library: HashMap<&'a str, &'a SExpr>,
    /// The sheet's height, in KiCad's millimetres.
    height: f64,
    sheet_placement: Placement,
    page: Page,
    notes: Vec<String>,
    /// What's left out, and how many of each.
    skipped: HashMap<String, usize>,
    /// Units of one multi-unit symbol share a reference in KiCad; give them
    /// one physical-part group.
    unit_groups: HashMap<String, Uuid>,
    noted_units: HashSet<Uuid>,
}

impl<'a> Import<'a> {
    fn new(root: &'a SExpr, height: f64, name: &str) -> Self {
        Self {
            library: library(root),
            height,
            sheet_placement: Placement {
                origin: Pt::new(0.0, height * SCALE),
                rotation: 0.0,
                mirror_x: true,
                mirror_y: false,
            },
            page: Page::new(name.to_string()),
            notes: Vec::new(),
            skipped: HashMap::new(),
            unit_groups: HashMap::new(),
            noted_units: HashSet::new(),
        }
    }

    fn item(&mut self, item: &SExpr) {
        match item.head() {
            Some("symbol") => self.symbol(item),
            Some("wire") => self.wire(item),
            Some("label" | "global_label" | "hierarchical_label") => self.label(item),
            Some("text") => self.text(item),
            Some("polyline") => self.polyline(item),
            Some("bus" | "bus_entry") => self.skip("buses"),
            Some("sheet") => self.skip("hierarchical sheets"),
            Some("image") => self.skip("images"),
            Some(head @ ("rectangle" | "circle" | "arc" | "text_box" | "table")) => {
                self.skip(&format!("drawings ({head})"));
            }
            _ => {}
        }
    }

    /// Count one `what` as left out.
    fn skip(&mut self, what: &str) {
        *self.skipped.entry(what.into()).or_insert(0) += 1;
    }

    /// A KiCad position on our sheet, where y goes up.
    fn place(&self, at: Option<&SExpr>) -> Option<Pt> {
        let at = at?;
        Some(round(Pt::new(
            at.number(1)? * SCALE,
            (self.height - at.number(2)?) * SCALE,
        )))
    }

    /// A wire's or line's points.
    fn points(&self, item: &SExpr) -> Vec<Pt> {
        item.child("pts")
            .map(|p| {
                p.children("xy")
                    .into_iter()
                    .filter_map(|e| self.place(Some(e)))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn symbol(&mut self, item: &SExpr) {
        let Some(id) = item.child("lib_id").and_then(|l| l.atom(1)) else {
            return;
        };
        let Some(def) = self.library.get(id).copied() else {
            return;
        };
        let at = item.child("at");
        let Some(origin) = self.place(at) else {
            return;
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
        let symbol_name = id.rsplit(':').next().unwrap_or(id);

        if def.child("power").is_some() {
            self.power(item, def, unit, &placement, symbol_name);
        } else {
            self.part(item, def, unit, &placement, symbol_name);
        }
    }

    /// A power symbol, as a net label.
    fn power(
        &mut self,
        item: &SExpr,
        def: &SExpr,
        unit: i32,
        placement: &Placement,
        symbol_name: &str,
    ) {
        let items = primitives_of(def, unit, placement);
        let Some(pin) = items.iter().find(|i| i.kind == PrimitiveKind::Pin) else {
            return;
        };
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![pin.points[0]]);
        let given = property_value(item, "Value");
        let label_name = if given.is_empty() {
            symbol_name.to_string()
        } else {
            given
        };
        label.text = label_name.clone();
        let style = power_style(&label_name);
        // Our symbols all point down at angle 0; KiCad's power
        // symbols point up, so turn those round.
        let flips = placement.mirror_x != (style == NetStyle::PowerBar);
        label.net_style = Some(style);
        label.angle = -placement.rotation + if flips { std::f64::consts::PI } else { 0.0 };
        self.page.parts.push(Part::new(vec![label], None));
    }

    /// A part, or one unit of one.
    fn part(
        &mut self,
        item: &SExpr,
        def: &SExpr,
        unit: i32,
        placement: &Placement,
        symbol_name: &str,
    ) {
        let mut items = primitives_of(def, unit, placement);
        items.extend(labels(item, &self.sheet_placement));
        let details = info(Some(item), def, symbol_name);
        let count = unit_count(def);
        let mut part = Part::new(items, Some(details.clone()));
        if count > 1 {
            // Only numbered units can be matched up: unannotated ones
            // ("U?") may belong to different parts, so each stands
            // alone until it is annotated.
            let group = match details.index {
                Some(_) => *self
                    .unit_groups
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
            if self.noted_units.insert(group) {
                self.notes.push(format!(
                    "{} has {count} units; they came in as one part, sharing a \
                     reference and footprint.",
                    details.reference()
                ));
            }
        }
        part.sync_labels();
        self.page.parts.push(part);
    }

    fn wire(&mut self, item: &SExpr) {
        let pts = self.points(item);
        if pts.len() >= 2 {
            self.page.parts.push(Part::new(
                vec![Primitive::new(PrimitiveKind::Wire, pts)],
                None,
            ));
        }
    }

    fn label(&mut self, item: &SExpr) {
        let Some(label_text) = item.atom(1) else {
            return;
        };
        let at = item.child("at");
        let Some(p) = self.place(at) else {
            return;
        };
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![p]);
        label.text = label_text.to_string();
        label.angle = -at.and_then(|a| a.number(3)).unwrap_or(0.0).to_radians();
        self.page.parts.push(Part::new(vec![label], None));
        if item.head() == Some("hierarchical_label") {
            self.skip("hierarchical labels (imported as net labels)");
        }
    }

    fn text(&mut self, item: &SExpr) {
        let Some(text) = item.atom(1) else {
            return;
        };
        let at = item.child("at");
        let Some(p) = self.place(at) else {
            return;
        };
        let mut t = Primitive::new(PrimitiveKind::Text, vec![p]);
        t.text = text.to_string();
        t.angle = -at.and_then(|a| a.number(3)).unwrap_or(0.0).to_radians();
        self.page.parts.push(Part::new(vec![t], None));
    }

    fn polyline(&mut self, item: &SExpr) {
        let pts = self.points(item);
        let width = stroke_width(item);
        let style = stroke_style(item);
        for w in pts.windows(2) {
            let mut line = Primitive::new(PrimitiveKind::Line, vec![w[0], w[1]]);
            line.line_width = width;
            line.line_style = style;
            self.page.parts.push(Part::new(vec![line], None));
        }
    }

    /// No-connect flags mark the pin they sit on.
    fn no_connects(&mut self, root: &SExpr) {
        for nc in root.children("no_connect") {
            let Some(p) = self.place(nc.child("at")) else {
                continue;
            };
            for part in &mut self.page.parts {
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
    }

    /// Say what was left out, by name.
    fn note_skipped(&mut self) {
        let mut skipped: Vec<(String, usize)> = self.skipped.drain().collect();
        skipped.sort_by(|a, b| a.0.cmp(&b.0));
        for (what, count) in skipped {
            self.notes.push(format!("Left out {count} {what}."));
        }
    }
}
