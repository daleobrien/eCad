//! Manufacturing export: Gerber X2 copper, mask, paste, silkscreen and outline
//! layers, an Excellon drill file, and the assembly files (positions + BOM).
//!
//! Silkscreen reference text is not drawn into the Gerber: that needs font
//! glyph outlines, which this crate does not have. Footprint outlines are.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

use uuid::Uuid;

use crate::board::{BoardPlacement, CopperLayer, Footprint, PadShape};
use crate::board_copper::{BoardCopper, PadSite};
use crate::geometry::Pt;
use crate::model::{Drawing, Part, Primitive, PrimitiveKind};
use crate::primitive::Arc;

pub struct Output {
    pub files: Vec<(String, String)>,
    pub notes: Vec<String>,
}

/// Writes one Gerber layer; apertures are collected as they are used.
struct GerberWriter {
    apertures: HashMap<String, usize>,
    definitions: Vec<String>,
    body: Vec<String>,
    current: Option<usize>,
    function: String,
    polarity: &'static str,
}

impl GerberWriter {
    fn new(function: impl Into<String>, negative: bool) -> Self {
        Self {
            apertures: HashMap::new(),
            definitions: Vec::new(),
            body: Vec::new(),
            current: None,
            function: function.into(),
            polarity: if negative { "Negative" } else { "Positive" },
        }
    }

    fn n(v: f64) -> String {
        format!("{:.6}", v.max(0.001))
    }

    fn select(&mut self, template: &str) {
        let d = if let Some(&existing) = self.apertures.get(template) {
            existing
        } else {
            let d = 10 + self.apertures.len();
            self.apertures.insert(template.to_string(), d);
            self.definitions.push(format!("%ADD{d}{template}*%"));
            d
        };
        if self.current != Some(d) {
            self.body.push(format!("D{d}*"));
            self.current = Some(d);
        }
    }

    fn xy(p: Pt) -> String {
        format!(
            "X{}Y{}",
            (p.x * 1_000_000.0).round() as i64,
            (p.y * 1_000_000.0).round() as i64
        )
    }

    fn circle(&mut self, at: Pt, diameter: f64) {
        self.select(&format!("C,{}", Self::n(diameter)));
        self.body.push(format!("{}D03*", Self::xy(at)));
    }

    fn line(&mut self, points: &[Pt], width: f64) {
        if points.len() < 2 {
            return;
        }
        self.select(&format!("C,{}", Self::n(width)));
        self.body.push(format!("{}D02*", Self::xy(points[0])));
        for p in &points[1..] {
            self.body.push(format!("{}D01*", Self::xy(*p)));
        }
    }

    fn region(&mut self, polygon: &[Pt]) {
        if polygon.len() < 3 {
            return;
        }
        self.body.push("G36*".to_string());
        self.body.push(format!("{}D02*", Self::xy(polygon[0])));
        for p in &polygon[1..] {
            self.body.push(format!("{}D01*", Self::xy(*p)));
        }
        self.body.push(format!("{}D01*", Self::xy(polygon[0])));
        self.body.push("G37*".to_string());
    }

    fn clear(&mut self, on: bool) {
        self.body
            .push(if on { "%LPC*%" } else { "%LPD*%" }.to_string());
    }

    /// A pad, grown by `grow` on every side (mask openings and fill gaps).
    fn pad(&mut self, site: &PadSite, grow: f64) {
        let mut w = site.size.0 + 2.0 * grow;
        let mut h = site.size.1 + 2.0 * grow;
        let turns = site.rotation / (PI / 2.0);
        let square = (turns - turns.round()).abs() < 0.001;
        if site.shape == PadShape::Circle || (site.shape == PadShape::Oval && (w - h).abs() < 0.001)
        {
            self.circle(site.center, w.min(h));
        } else if site.shape == PadShape::RoundRect || (site.shape == PadShape::Oval && !square) {
            let radius = if site.shape == PadShape::Oval {
                w.min(h) / 2.0
            } else {
                site.size.0.min(site.size.1) * 0.25 + grow
            };
            let poly = rounded_rectangle(site.center, w, h, radius, site.rotation);
            self.region(&poly);
        } else if square {
            if (turns.round() as i64) % 2 != 0 {
                std::mem::swap(&mut w, &mut h);
            }
            let prefix = if site.shape == PadShape::Oval {
                "O"
            } else {
                "R"
            };
            self.select(&format!("{},{}X{}", prefix, Self::n(w), Self::n(h)));
            self.body.push(format!("{}D03*", Self::xy(site.center)));
        } else if let Some(corners) = &site.corners {
            let c = site.center;
            let poly: Vec<Pt> = corners
                .iter()
                .map(|q| {
                    Pt::new(
                        c.x + (q.x - c.x) * w / site.size.0,
                        c.y + (q.y - c.y) * h / site.size.1,
                    )
                })
                .collect();
            self.region(&poly);
        }
    }

    fn text(&self) -> String {
        let mut lines = vec![
            "%TF.GenerationSoftware,eCad,,1*%".to_string(),
            format!("%TF.FileFunction,{}*%", self.function),
            format!("%TF.FilePolarity,{}*%", self.polarity),
            "%FSLAX46Y46*%".to_string(),
            "%MOMM*%".to_string(),
            "%LPD*%".to_string(),
        ];
        lines.extend(self.definitions.iter().cloned());
        lines.push("G01*".to_string());
        lines.extend(self.body.iter().cloned());
        lines.push("M02*".to_string());
        lines.join("\n") + "\n"
    }
}

fn rounded_rectangle(center: Pt, width: f64, height: f64, radius: f64, rotation: f64) -> Vec<Pt> {
    let r = radius.min(width / 2.0).min(height / 2.0);
    let hx = width / 2.0 - r;
    let hy = height / 2.0 - r;
    let corners = [
        Pt::new(hx, hy),
        Pt::new(-hx, hy),
        Pt::new(-hx, -hy),
        Pt::new(hx, -hy),
    ];
    let mut points = Vec::new();
    for (i, corner) in corners.iter().enumerate() {
        for step in 0..=6 {
            let a = i as f64 * PI / 2.0 + step as f64 * PI / 12.0;
            points.push(Pt::new(corner.x + r * a.cos(), corner.y + r * a.sin()));
        }
    }
    points
        .into_iter()
        .map(|p| {
            Pt::new(
                center.x + p.x * rotation.cos() - p.y * rotation.sin(),
                center.y + p.x * rotation.sin() + p.y * rotation.cos(),
            )
        })
        .collect()
}

struct BomLine {
    comment: String,
    footprint: String,
    lcsc: String,
    refs: Vec<String>,
}

/// Build the manufacturing files for the drawing's board, named after `name`.
pub fn manufacturing(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    name: &str,
) -> Option<Output> {
    let index = drawing.board_page_index()?;
    let board = drawing.pages.get(index)?.board.as_ref()?;
    let copper = BoardCopper::new(drawing, footprints);
    let mut files: Vec<(String, String)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    // Copper, with any fill.
    for layer in board.layers() {
        let (file, function) = layer.gerber(board.layer_count);
        let mut g = GerberWriter::new(function, false);
        for (z, zone) in board.zones.iter().enumerate() {
            if zone.layer != layer {
                continue;
            }
            let net = copper.zone_nets.get(z).copied().flatten();
            g.region(&board.outline);
            g.clear(true);
            for site in &copper.pads {
                if site.has_layer(layer) && (site.net.is_none() || site.net != net) {
                    g.pad(site, board.clearance);
                }
            }
            for (t, track) in copper.tracks.iter().enumerate() {
                if track.layer == layer && (net.is_none() || copper.net_of_track(t) != net) {
                    g.line(&track.points, track.width + 2.0 * board.clearance);
                }
            }
            for (v, via) in copper.vias.iter().enumerate() {
                if net.is_none() || copper.net_of_via(v) != net {
                    g.circle(via.at, via.diameter + 2.0 * board.clearance);
                }
            }
            g.clear(false);
        }
        for site in &copper.pads {
            if site.has_layer(layer) {
                g.pad(site, 0.0);
            }
        }
        for track in &copper.tracks {
            if track.layer == layer {
                g.line(&track.points, track.width);
            }
        }
        for via in &copper.vias {
            g.circle(via.at, via.diameter);
        }
        files.push((format!("{name}-{file}.gbr"), g.text()));
    }

    // Solder-mask openings (pads only; vias are covered).
    for (layer, file, function) in [
        (CopperLayer::Top, "F_Mask", "Soldermask,Top"),
        (CopperLayer::Bottom, "B_Mask", "Soldermask,Bot"),
    ] {
        let mut g = GerberWriter::new(function, true);
        for site in &copper.pads {
            if site.has_layer(layer) {
                g.pad(site, 0.05);
            }
        }
        files.push((format!("{name}-{file}.gbr"), g.text()));
    }

    // Paste for SMD pads, one file per side.
    for (bottom, file, function) in [
        (false, "F_Paste", "Paste,Top"),
        (true, "B_Paste", "Paste,Bot"),
    ] {
        let mut g = GerberWriter::new(function, false);
        for site in &copper.pads {
            if site.drill.is_none() && site.bottom == bottom {
                g.pad(site, 0.0);
            }
        }
        if bottom && !copper.pads.iter().any(|s| s.bottom) {
            continue;
        }
        files.push((format!("{name}-{file}.gbr"), g.text()));
    }

    // Silkscreen: the footprints' outlines plus the references, drawn with a
    // small stroke font.
    let mut top_silk = GerberWriter::new("Legend,Top", false);
    let mut bottom_silk = GerberWriter::new("Legend,Bot", false);
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        for item in &footprint.silk {
            for run in primitive_polylines(item, 24) {
                let pts: Vec<Pt> = run.iter().map(|p| placement.world(*p)).collect();
                if placement.is_bottom() {
                    bottom_silk.line(&pts, item.line_width);
                } else {
                    top_silk.line(&pts, item.line_width);
                }
            }
        }
    }
    // Reference designators, as stroked silk text.
    let mut refs: HashMap<Uuid, &Part> = HashMap::new();
    for part in drawing.board_parts() {
        refs.insert(part.id, part);
    }
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let Some(reference) = refs
            .get(&placement.part)
            .and_then(|part| part.info.as_ref())
            .map(|info| info.reference())
        else {
            continue;
        };
        let b = footprint.placed_bounds(placement);
        let size = (b.w.min(b.h) * 0.45).clamp(0.8, 1.5);
        let width = (size * 0.14).max(0.1);
        for run in ref_polylines(&reference, size, b.center(), placement.is_bottom()) {
            if placement.is_bottom() {
                bottom_silk.line(&run, width);
            } else {
                top_silk.line(&run, width);
            }
        }
    }
    files.push((format!("{name}-F_SilkS.gbr"), top_silk.text()));
    if board.placements.iter().any(|p| p.is_bottom()) {
        files.push((format!("{name}-B_SilkS.gbr"), bottom_silk.text()));
    }

    // Board outline.
    let mut edge = GerberWriter::new("Profile,NP", false);
    let mut outline = board.outline.clone();
    if let Some(first) = outline.first().copied() {
        outline.push(first);
    }
    edge.line(&outline, 0.1);
    files.push((format!("{name}-Edge_Cuts.gbr"), edge.text()));

    // Drill: plated holes in through-hole pads and vias.
    let mut holes: BTreeMap<i64, Vec<Pt>> = BTreeMap::new();
    for site in &copper.pads {
        if let Some(d) = site.drill {
            holes
                .entry((d * 1000.0).round() as i64)
                .or_default()
                .push(site.center);
        }
    }
    for via in &copper.vias {
        holes
            .entry((via.drill * 1000.0).round() as i64)
            .or_default()
            .push(via.at);
    }
    let sizes: Vec<i64> = holes.keys().copied().collect();
    let mut drill = vec![
        "M48".to_string(),
        "; eCad drill file, plated holes".to_string(),
        "FMAT,2".to_string(),
        "METRIC,TZ".to_string(),
    ];
    for (i, d) in sizes.iter().enumerate() {
        drill.push(format!("T{}C{:.3}", i + 1, *d as f64 / 1000.0));
    }
    drill.push("%".to_string());
    drill.push("G90".to_string());
    drill.push("G05".to_string());
    for (i, d) in sizes.iter().enumerate() {
        drill.push(format!("T{}", i + 1));
        for p in &holes[d] {
            drill.push(format!("X{:.3}Y{:.3}", p.x, p.y));
        }
    }
    drill.push("T0".to_string());
    drill.push("M30".to_string());
    files.push((format!("{name}.drl"), drill.join("\n") + "\n"));

    // Assembly: positions and a bill of materials, as JLCPCB lays them out.
    let mut parts: HashMap<Uuid, &Part> = HashMap::new();
    for part in drawing.board_parts() {
        parts.insert(part.id, part);
    }
    let reference = |placement: &BoardPlacement| -> String {
        parts
            .get(&placement.part)
            .and_then(|part| part.info.as_ref())
            .map(|info| info.reference())
            .unwrap_or_default()
    };
    let mut placements: Vec<&BoardPlacement> = board.placements.iter().collect();
    placements.sort_by(|a, b| reference(a).cmp(&reference(b)));

    let mut positions = vec!["Designator,Mid X,Mid Y,Layer,Rotation".to_string()];
    let mut bom: BTreeMap<String, BomLine> = BTreeMap::new();
    for placement in &placements {
        let Some(info) = parts
            .get(&placement.part)
            .and_then(|part| part.info.as_ref())
        else {
            continue;
        };
        let mut degrees = (placement.rotation * 180.0 / PI) % 360.0;
        if degrees < 0.0 {
            degrees += 360.0;
        }
        let layer = if placement.is_bottom() {
            "Bottom"
        } else {
            "Top"
        };
        positions.push(
            [
                csv(&info.reference()),
                csv(&format!("{:.3}mm", placement.offset.x)),
                csv(&format!("{:.3}mm", placement.offset.y)),
                csv(layer),
                csv(&format!("{:.0}", degrees)),
            ]
            .join(","),
        );
        let comment = if info.value.is_empty() {
            info.name.clone()
        } else {
            info.value.clone()
        };
        let lcsc = info
            .fields
            .iter()
            .find(|f| {
                matches!(
                    f.name.to_lowercase().as_str(),
                    "lcsc" | "lcsc part #" | "lcsc part"
                )
            })
            .map(|f| f.value.clone())
            .unwrap_or_default();
        let key = format!("{comment}|{}|{lcsc}", info.footprint);
        bom.entry(key)
            .or_insert_with(|| BomLine {
                comment,
                footprint: info.footprint.clone(),
                lcsc,
                refs: Vec::new(),
            })
            .refs
            .push(info.reference());
    }
    files.push((format!("{name}-positions.csv"), positions.join("\n") + "\n"));

    let mut bom_lines = vec!["Comment,Designator,Footprint,LCSC Part #".to_string()];
    let mut bom_values: Vec<BomLine> = bom.into_values().collect();
    bom_values.sort_by(|a, b| {
        a.refs
            .first()
            .cloned()
            .unwrap_or_default()
            .cmp(&b.refs.first().cloned().unwrap_or_default())
    });
    for line in bom_values {
        let mut refs = line.refs;
        refs.sort();
        bom_lines.push(
            [
                csv(&line.comment),
                csv(&refs.join(",")),
                csv(&line.footprint),
                csv(&line.lcsc),
            ]
            .join(","),
        );
    }
    files.push((format!("{name}-bom.csv"), bom_lines.join("\n") + "\n"));

    let placed = board.placements.len();
    let total = drawing.board_parts().len();
    if total > placed {
        let missing = total - placed;
        notes.push(if missing == 1 {
            "1 part has no footprint on the PCB and isn't in these files.".to_string()
        } else {
            format!("{missing} parts have no footprint on the PCB and aren't in these files.")
        });
    }
    let unrouted = copper.unrouted().len();
    if unrouted > 0 {
        notes.push(if unrouted == 1 {
            "1 connection is not routed yet.".to_string()
        } else {
            format!("{unrouted} connections are not routed yet.")
        });
    }

    let smallest = board
        .tracks
        .iter()
        .map(|t| t.width)
        .fold(board.track_width, f64::min);
    let area = board.outline_bounds();
    let fabrication = [
        format!("Board: {name}"),
        format!("Size: {:.1} × {:.1} mm", area.w, area.h),
        format!(
            "Copper layers: {} ({})",
            board.layer_count,
            board
                .layers()
                .iter()
                .map(|l| l.title())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!("Thickness: {} mm", board.thickness),
        format!("Copper weight: {}", board.copper_weight),
        format!("Solder mask: {}", board.mask_colour),
        format!("Surface finish: {}", board.finish),
        format!("Smallest track: {} mm", smallest),
        format!("Clearance: {} mm", board.clearance),
    ]
    .join("\n")
        + "\n";
    files.push((format!("{name}-fabrication.txt"), fabrication));

    Some(Output { files, notes })
}

fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// A primitive as runs of straight lines (arcs/curves flattened).
fn primitive_polylines(p: &Primitive, steps: usize) -> Vec<Vec<Pt>> {
    match p.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            if p.points.len() >= 2 {
                vec![p.points.clone()]
            } else {
                Vec::new()
            }
        }
        PrimitiveKind::Rectangle => {
            if p.points.len() >= 2 {
                let mut run = p.points.clone();
                run.push(p.points[0]);
                vec![run]
            } else {
                Vec::new()
            }
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => match p.arc() {
            Some(a) => vec![sample_arc(&a, 48)],
            None => {
                if p.points.len() >= 2 {
                    vec![p.points.clone()]
                } else {
                    Vec::new()
                }
            }
        },
        PrimitiveKind::Bezier => {
            if p.points.len() >= 4 {
                vec![sample_cubic(
                    p.points[0],
                    p.points[1],
                    p.points[2],
                    p.points[3],
                    steps.max(8),
                )]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

fn sample_arc(a: &Arc, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let ang = a.start + a.sweep * (k as f64 / steps as f64);
            a.center + Pt::polar(a.radius, ang)
        })
        .collect()
}

fn sample_cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let t = k as f64 / steps as f64;
            let u = 1.0 - t;
            Pt::new(
                u * u * u * p0.x
                    + 3.0 * u * u * t * p1.x
                    + 3.0 * u * t * t * p2.x
                    + t * t * t * p3.x,
                u * u * u * p0.y
                    + 3.0 * u * u * t * p1.y
                    + 3.0 * u * t * t * p2.y
                    + t * t * t * p3.y,
            )
        })
        .collect()
}

/// A character as polylines on a 4×6 grid (y up), for silkscreen strokes.
fn glyph(c: char) -> Vec<Vec<(f64, f64)>> {
    match c.to_ascii_uppercase() {
        '0' => vec![vec![
            (0.0, 0.0),
            (3.0, 0.0),
            (3.0, 6.0),
            (0.0, 6.0),
            (0.0, 0.0),
        ]],
        '1' => vec![
            vec![(1.0, 5.0), (2.0, 6.0), (2.0, 0.0)],
            vec![(1.0, 0.0), (3.0, 0.0)],
        ],
        '2' => vec![vec![
            (0.0, 5.0),
            (1.0, 6.0),
            (3.0, 6.0),
            (3.0, 4.0),
            (0.0, 2.0),
            (0.0, 0.0),
            (3.0, 0.0),
        ]],
        '3' => vec![vec![
            (0.0, 6.0),
            (3.0, 6.0),
            (1.5, 3.5),
            (3.0, 2.0),
            (3.0, 1.0),
            (2.0, 0.0),
            (0.0, 0.0),
        ]],
        '4' => vec![vec![(2.5, 0.0), (2.5, 6.0), (0.0, 2.0), (3.5, 2.0)]],
        '5' => vec![vec![
            (3.0, 6.0),
            (0.0, 6.0),
            (0.0, 3.5),
            (3.0, 3.5),
            (3.0, 1.0),
            (2.0, 0.0),
            (0.0, 0.0),
        ]],
        '6' => vec![vec![
            (3.0, 6.0),
            (0.0, 5.0),
            (0.0, 1.0),
            (1.0, 0.0),
            (2.0, 0.0),
            (3.0, 1.0),
            (3.0, 2.5),
            (2.0, 3.5),
            (0.0, 3.5),
        ]],
        '7' => vec![vec![(0.0, 6.0), (3.0, 6.0), (1.0, 0.0)]],
        '8' => vec![
            vec![
                (0.0, 1.0),
                (1.0, 0.0),
                (2.0, 0.0),
                (3.0, 1.0),
                (3.0, 2.0),
                (2.0, 3.0),
                (1.0, 3.0),
                (0.0, 2.0),
                (0.0, 1.0),
            ],
            vec![
                (1.0, 3.0),
                (3.0, 4.0),
                (3.0, 5.0),
                (2.0, 6.0),
                (1.0, 6.0),
                (0.0, 5.0),
                (0.0, 4.0),
                (1.0, 3.0),
            ],
        ],
        '9' => vec![
            vec![
                (3.0, 5.0),
                (2.0, 6.0),
                (1.0, 6.0),
                (0.0, 5.0),
                (0.0, 4.0),
                (1.0, 3.0),
                (3.0, 3.0),
            ],
            vec![(3.0, 3.0), (3.0, 0.0)],
        ],
        'A' => vec![
            vec![(0.0, 0.0), (0.0, 4.0), (2.0, 6.0), (4.0, 4.0), (4.0, 0.0)],
            vec![(0.0, 2.0), (4.0, 2.0)],
        ],
        'B' => vec![
            vec![
                (0.0, 0.0),
                (0.0, 6.0),
                (2.5, 6.0),
                (3.5, 5.0),
                (3.5, 4.0),
                (2.5, 3.0),
                (0.0, 3.0),
            ],
            vec![(2.5, 3.0), (3.5, 2.0), (3.5, 1.0), (2.5, 0.0), (0.0, 0.0)],
        ],
        'C' => vec![vec![
            (4.0, 5.0),
            (3.0, 6.0),
            (1.0, 6.0),
            (0.0, 5.0),
            (0.0, 1.0),
            (1.0, 0.0),
            (3.0, 0.0),
            (4.0, 1.0),
        ]],
        'D' => vec![vec![
            (0.0, 0.0),
            (0.0, 6.0),
            (2.0, 6.0),
            (4.0, 4.0),
            (4.0, 2.0),
            (2.0, 0.0),
            (0.0, 0.0),
        ]],
        'E' => vec![
            vec![(4.0, 6.0), (0.0, 6.0), (0.0, 0.0), (4.0, 0.0)],
            vec![(0.0, 3.0), (3.0, 3.0)],
        ],
        'F' => vec![
            vec![(0.0, 0.0), (0.0, 6.0), (4.0, 6.0)],
            vec![(0.0, 3.0), (3.0, 3.0)],
        ],
        'G' => vec![vec![
            (4.0, 5.0),
            (3.0, 6.0),
            (1.0, 6.0),
            (0.0, 5.0),
            (0.0, 1.0),
            (1.0, 0.0),
            (3.0, 0.0),
            (4.0, 1.0),
            (4.0, 3.0),
            (2.0, 3.0),
        ]],
        'H' => vec![
            vec![(0.0, 0.0), (0.0, 6.0)],
            vec![(4.0, 0.0), (4.0, 6.0)],
            vec![(0.0, 3.0), (4.0, 3.0)],
        ],
        'I' => vec![
            vec![(1.0, 0.0), (3.0, 0.0)],
            vec![(2.0, 0.0), (2.0, 6.0)],
            vec![(1.0, 6.0), (3.0, 6.0)],
        ],
        'J' => vec![vec![
            (3.0, 6.0),
            (3.0, 1.0),
            (2.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
        ]],
        'K' => vec![
            vec![(0.0, 0.0), (0.0, 6.0)],
            vec![(4.0, 6.0), (0.0, 2.0)],
            vec![(1.5, 3.5), (4.0, 0.0)],
        ],
        'L' => vec![vec![(0.0, 6.0), (0.0, 0.0), (4.0, 0.0)]],
        'M' => vec![vec![
            (0.0, 0.0),
            (0.0, 6.0),
            (2.0, 3.0),
            (4.0, 6.0),
            (4.0, 0.0),
        ]],
        'N' => vec![vec![(0.0, 0.0), (0.0, 6.0), (4.0, 0.0), (4.0, 6.0)]],
        'O' => vec![vec![
            (0.0, 1.0),
            (1.0, 0.0),
            (3.0, 0.0),
            (4.0, 1.0),
            (4.0, 5.0),
            (3.0, 6.0),
            (1.0, 6.0),
            (0.0, 5.0),
            (0.0, 1.0),
        ]],
        'P' => vec![vec![
            (0.0, 0.0),
            (0.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
            (4.0, 4.0),
            (3.0, 3.0),
            (0.0, 3.0),
        ]],
        'Q' => vec![
            vec![
                (0.0, 1.0),
                (1.0, 0.0),
                (3.0, 0.0),
                (4.0, 1.0),
                (4.0, 5.0),
                (3.0, 6.0),
                (1.0, 6.0),
                (0.0, 5.0),
                (0.0, 1.0),
            ],
            vec![(2.0, 2.0), (4.0, 0.0)],
        ],
        'R' => vec![
            vec![
                (0.0, 0.0),
                (0.0, 6.0),
                (3.0, 6.0),
                (4.0, 5.0),
                (4.0, 4.0),
                (3.0, 3.0),
                (0.0, 3.0),
            ],
            vec![(2.0, 3.0), (4.0, 0.0)],
        ],
        'S' => vec![vec![
            (4.0, 5.0),
            (3.0, 6.0),
            (1.0, 6.0),
            (0.0, 5.0),
            (0.0, 4.0),
            (1.0, 3.0),
            (3.0, 3.0),
            (4.0, 2.0),
            (4.0, 1.0),
            (3.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
        ]],
        'T' => vec![vec![(0.0, 6.0), (4.0, 6.0)], vec![(2.0, 6.0), (2.0, 0.0)]],
        'U' => vec![vec![
            (0.0, 6.0),
            (0.0, 1.0),
            (1.0, 0.0),
            (3.0, 0.0),
            (4.0, 1.0),
            (4.0, 6.0),
        ]],
        'V' => vec![vec![(0.0, 6.0), (2.0, 0.0), (4.0, 6.0)]],
        'W' => vec![vec![
            (0.0, 6.0),
            (1.0, 0.0),
            (2.0, 3.0),
            (3.0, 0.0),
            (4.0, 6.0),
        ]],
        'X' => vec![vec![(0.0, 0.0), (4.0, 6.0)], vec![(0.0, 6.0), (4.0, 0.0)]],
        'Y' => vec![
            vec![(0.0, 6.0), (2.0, 3.0), (4.0, 6.0)],
            vec![(2.0, 3.0), (2.0, 0.0)],
        ],
        'Z' => vec![vec![(0.0, 6.0), (4.0, 6.0), (0.0, 0.0), (4.0, 0.0)]],
        '-' => vec![vec![(1.0, 3.0), (3.0, 3.0)]],
        '.' => vec![vec![(2.0, 0.0), (2.0, 1.0)]],
        _ => Vec::new(),
    }
}

/// `text` as silk polylines, centred on `center`, `size` millimetres tall.
fn ref_polylines(text: &str, size: f64, center: Pt, mirrored: bool) -> Vec<Vec<Pt>> {
    let scale = size / 6.0;
    let advance = 5.5 * scale;
    let chars: Vec<char> = text.chars().collect();
    let width = if chars.is_empty() {
        0.0
    } else {
        (chars.len() - 1) as f64 * advance + 4.0 * scale
    };
    let start_x = center.x - width / 2.0;
    let base_y = center.y - size / 2.0;
    let mut out = Vec::new();
    for (i, ch) in chars.iter().enumerate() {
        let gx = start_x + i as f64 * advance;
        for line in glyph(*ch) {
            let pts: Vec<Pt> = line
                .iter()
                .map(|(x, y)| {
                    let mut px = gx + x * scale;
                    if mirrored {
                        px = 2.0 * center.x - px;
                    }
                    Pt::new(px, base_y + y * scale)
                })
                .collect();
            if pts.len() >= 2 {
                out.push(pts);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, Pad, Track};
    use crate::model::{Page, Size};

    fn sample_drawing() -> Drawing {
        let mut board = Board::default();
        board.placements.push(BoardPlacement {
            id: Uuid::nil(),
            part: Uuid::nil(),
            footprint: "TEST".to_string(),
            offset: Pt::new(10.0, 10.0),
            rotation: 0.0,
            side: None,
        });
        board.tracks.push(Track::new(
            CopperLayer::Top,
            0.25,
            vec![Pt::new(0.0, 0.0), Pt::new(5.0, 0.0)],
        ));
        Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: Vec::new(),
                board: Some(board),
            }],
            ..Drawing::default()
        }
    }

    fn sample_footprint() -> Footprint {
        let mut footprint = Footprint::default();
        footprint.name = "TEST".to_string();
        footprint.pads = vec![
            Pad {
                number: 1,
                shape: PadShape::Rect,
                center: Pt::new(-1.0, 0.0),
                size: Size::new(1.0, 0.6),
                rotation: 0.0,
                drill: None,
            },
            Pad {
                number: 2,
                shape: PadShape::Rect,
                center: Pt::new(1.0, 0.0),
                size: Size::new(1.0, 0.6),
                rotation: 0.0,
                drill: None,
            },
        ];
        footprint
    }

    #[test]
    fn manufacturing_writes_the_expected_files() {
        let drawing = sample_drawing();
        let mut footprints = HashMap::new();
        footprints.insert("TEST".to_string(), sample_footprint());
        let output = manufacturing(&drawing, &footprints, "test").expect("output");
        let names: Vec<&str> = output.files.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"test-F_Cu.gbr"));
        assert!(names.contains(&"test-B_Cu.gbr"));
        assert!(names.contains(&"test-F_Mask.gbr"));
        assert!(names.contains(&"test-Edge_Cuts.gbr"));
        assert!(names.contains(&"test.drl"));
        assert!(names.contains(&"test-bom.csv"));
        assert!(names.contains(&"test-positions.csv"));
        assert!(names.contains(&"test-fabrication.txt"));

        let copper = &output
            .files
            .iter()
            .find(|(n, _)| n == "test-F_Cu.gbr")
            .unwrap()
            .1;
        assert!(copper.contains("%TF.FileFunction,Copper,L1,Top*%"));
        assert!(copper.contains("%FSLAX46Y46*%"));
        assert!(copper.contains("M02*"));
        assert!(copper.contains("D03*") || copper.contains("D01*"));

        let drill = &output
            .files
            .iter()
            .find(|(n, _)| n == "test.drl")
            .unwrap()
            .1;
        assert!(drill.contains("M48"));
        assert!(drill.contains("M30"));
    }

    #[test]
    fn reference_strokes_are_lines() {
        let strokes = ref_polylines("R1", 1.0, Pt::ORIGIN, false);
        assert!(!strokes.is_empty());
        assert!(strokes.iter().all(|run| run.len() >= 2));
    }
}
