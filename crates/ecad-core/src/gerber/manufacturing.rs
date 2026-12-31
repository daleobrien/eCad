use super::*;
use crate::pour::ring_area;
use crate::reference_spot::{drawing_spots, silk_pen};

/// How far silkscreen keeps from a solder-mask opening, millimetres, so a mask
/// or print a little out of line puts none on the pad.
pub(crate) const SILK_MARGIN: f64 = 0.1;

pub struct Output {
    pub files: Vec<(String, String)>,
    pub notes: Vec<String>,
}

pub(crate) struct BomLine {
    comment: String,
    footprint: String,
    lcsc: String,
    refs: Vec<String>,
}

/// The pads the solder mask leaves open on the face `layer` is on, and how
/// far each opening reaches past its pad.
fn mask_openings(
    copper: &BoardCopper,
    layer: CopperLayer,
) -> impl Iterator<Item = (&PadSite, f64)> {
    copper
        .pads
        .iter()
        .filter(move |site| site.has_layer(layer) || site.unplated)
        .filter_map(|site| Some((site, site.mask_grow?)))
}

/// Build the manufacturing files for the drawing's board, named after `name`.
pub fn manufacturing(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    name: &str,
) -> Option<Output> {
    let index = drawing.board_page_index()?;
    let board = drawing.pages.get(index)?.board.as_ref()?;
    // The pours, filled now, and the copper they join.
    let mut fills = crate::pour::fill_board(drawing, footprints);
    let expanded = crate::expand::for_drawing(drawing, footprints, &fills);
    let copper = BoardCopper::with_fills(drawing, footprints, Some(&fills));
    // Lowest priority first, so a higher pour inside a lower one's hole
    // is drawn after that hole is cleared.
    fills.sort_by_key(|fill| fill.priority);
    let mut files: Vec<(String, String)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let (rounded, drops) = {
        let netlist = crate::netlist::Netlist::new(drawing);
        let limits = crate::rules::NetLimits::new(drawing, &netlist, board);
        let bare = BoardCopper::new(drawing, footprints);
        let finished = crate::corners::for_board(board, &bare, &limits);
        let made = finished.as_ref().map_or(&bare, |f| &f.copper);
        let drops = crate::teardrop::for_board(board, made, &limits);
        (finished.map(|f| f.paths).unwrap_or_default(), drops)
    };

    // Copper, with any fill.
    for layer in board.layers() {
        let (file, function) = layer.gerber(board.layer_count);
        let mut g = GerberWriter::new(function, false);
        let poured = fills.iter().filter(|fill| fill.layer == layer);
        let grown = expanded.iter().filter(|grown| grown.layer == layer);
        let mut pieces: Vec<&Vec<Vec<Pt>>> = poured.flat_map(|fill| &fill.shapes).collect();
        let pours = pieces.len();
        pieces.extend(grown.flat_map(|grown| &grown.shapes));
        // Tracks' expanded copper can be in a pour's hole, and a pour in its:
        // the larger is drawn first, so clearing its hole takes nothing.
        if pieces.len() > pours {
            let size = |piece: &[Vec<Pt>]| piece.first().map_or(0.0, |o| ring_area(o).abs());
            pieces.sort_by(|a, b| size(b).total_cmp(&size(a)));
        }
        for piece in pieces {
            let Some((outline, holes)) = piece.split_first() else {
                continue;
            };
            g.region(outline);
            if !holes.is_empty() {
                g.clear(true);
                for hole in holes {
                    g.region(hole);
                }
                g.clear(false);
            }
        }
        for site in &copper.pads {
            if site.has_layer(layer) {
                g.pad(site, 0.0);
            }
        }
        for (t, track) in copper.tracks.iter().enumerate() {
            if track.layer != layer {
                continue;
            }
            match rounded.get(&t) {
                Some(path) => g.stroke(path, track.width),
                None => g.line(&track.points, track.width),
            }
        }
        for via in copper.vias.iter().filter(|via| via.on(layer)) {
            g.circle(via.at, via.diameter);
        }
        for drop in drops.iter().filter(|d| d.layer == layer) {
            g.region(&drop.outline);
        }
        files.push((format!("{name}-{file}.gbr"), g.text()));
    }

    // Solder-mask openings (pads only; vias are covered).
    for (layer, file, function) in [
        (CopperLayer::Top, "F_Mask", "Soldermask,Top"),
        (CopperLayer::Bottom, "B_Mask", "Soldermask,Bot"),
    ] {
        let mut g = GerberWriter::new(function, true);
        for (site, grow) in mask_openings(&copper, layer) {
            g.pad(site, grow);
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
            if let Some(grow) = site.paste_grow.filter(|_| site.bottom == bottom) {
                // Never shrink a pad's paste away to nothing.
                let least = -(site.size.0.min(site.size.1) / 2.0) * 0.9;
                g.pad(site, grow.max(least));
            }
        }
        if bottom && !copper.pads.iter().any(|s| s.bottom) {
            continue;
        }
        files.push((format!("{name}-{file}.gbr"), g.text()));
    }

    // Silkscreen: the footprints' drawing and text, the text drawn with a
    // small stroke font.
    let mut top_silk = GerberWriter::new("Legend,Top", false);
    let mut bottom_silk = GerberWriter::new("Legend,Bot", false);
    let mut any_bottom_silk = false;
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        // Each face's silkscreen goes on the board face it lands on.
        for graphic in &footprint.graphics {
            if graphic.layer != FootprintLayer::Silk {
                continue;
            }
            let bottom = placement.is_bottom() != graphic.back;
            any_bottom_silk |= bottom;
            let silk = if bottom {
                &mut bottom_silk
            } else {
                &mut top_silk
            };
            if let Some(edge) = silk_fill(&graphic.item) {
                silk.fill(&edge.placed(|p| placement.world(p)));
            }
            for path in silk_paths(&graphic.item) {
                let path = path.placed(|p| placement.world(p));
                silk.stroke(&path, graphic.item.line_width);
            }
        }
    }
    // The footprints' silk text, as the board view draws it: at its place
    // and size, on the face it lands on (mirrored there on the bottom).
    // A footprint that places no reference gets one clear of the pads.
    let spots = drawing_spots(drawing, board, footprints);
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let info = drawing
            .placement_part(placement)
            .and_then(|part| part.info.as_ref());
        let labels = info.map(|info| (info.reference(), info.value.clone()));
        let labels = labels.as_ref().map(|l| (l.0.as_str(), l.1.as_str()));
        let mut silk = |words: &str, size: f64, at: Pt, bottom: bool| {
            let width = silk_pen(size);
            for run in silk_strokes(words, size, at, bottom) {
                if bottom {
                    bottom_silk.stroke(&run, width);
                } else {
                    top_silk.stroke(&run, width);
                }
            }
        };
        for text in &footprint.texts {
            if text.layer != FootprintLayer::Silk || text.hidden {
                continue;
            }
            let Some(words) = placement.shown_text(text, labels) else {
                continue;
            };
            let bottom = placement.is_bottom() != text.back;
            any_bottom_silk |= bottom;
            silk(&words, text.size, placement.world(text.at), bottom);
        }
        if let (Some((reference, _)), Some(spot)) = (labels, spots.get(&placement.id)) {
            silk(reference, spot.size, spot.at, placement.is_bottom());
        }
    }
    // The user's own text on the board.
    for text in &board.texts {
        if text.layer != FootprintLayer::Silk {
            continue;
        }
        any_bottom_silk |= text.back;
        let silk = if text.back {
            &mut bottom_silk
        } else {
            &mut top_silk
        };
        for run in text.strokes() {
            silk.stroke(&run, text.pen());
        }
    }
    // None of it on bare copper: the mask's openings are cleared from it, and
    // a margin round them.
    for (silk, layer) in [
        (&mut top_silk, CopperLayer::Top),
        (&mut bottom_silk, CopperLayer::Bottom),
    ] {
        if !silk.is_empty() {
            let openings = mask_openings(&copper, layer);
            silk.clear_pads(openings.map(|(site, grow)| (site, grow + SILK_MARGIN)));
        }
    }
    files.push((format!("{name}-F_SilkS.gbr"), top_silk.text()));
    if any_bottom_silk || board.placements.iter().any(|p| p.is_bottom()) {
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

    // Drill: plated holes in through-hole pads and vias, then bare holes in
    // a file of their own.
    let mut plated: BTreeMap<i64, Vec<(Pt, Pt)>> = BTreeMap::new();
    let mut bare: BTreeMap<i64, Vec<(Pt, Pt)>> = BTreeMap::new();
    let size = |d: f64| (d * 1000.0).round() as i64;
    for site in &copper.pads {
        if let Some(d) = site.drill {
            let holes = if site.unplated {
                &mut bare
            } else {
                &mut plated
            };
            let run = site.slot.unwrap_or((site.hole, site.hole));
            holes.entry(size(d)).or_default().push(run);
        }
    }
    // Blind and buried vias are drilled from layer to layer, each span a
    // file of its own, its layers numbered from 1 at the top.
    let stack = CopperLayer::stack(board.layer_count);
    let number = |layer: CopperLayer| stack.iter().position(|l| *l == layer).map_or(0, |i| i + 1);
    let mut spans: BTreeMap<(usize, usize), Holes> = BTreeMap::new();
    for via in &copper.vias {
        let holes = match via.kind() {
            crate::board::ViaKind::Through => &mut plated,
            _ => {
                let (a, b) = via.ends(board.layer_count);
                spans.entry((number(a), number(b))).or_default()
            }
        };
        holes
            .entry(size(via.drill))
            .or_default()
            .push((via.at, via.at));
    }
    files.push((format!("{name}.drl"), excellon("plated holes", &plated)));
    for ((a, b), holes) in &spans {
        let count: usize = holes.values().map(Vec::len).sum();
        files.push((
            format!("{name}-L{a}-L{b}.drl"),
            excellon(&format!("vias from layer {a} to layer {b}"), holes),
        ));
        notes.push(format!(
            "{count} blind or buried via{} from layer {a} to layer {b}, drilled from {name}-L{a}-L{b}.drl.",
            if count == 1 { "" } else { "s" }
        ));
    }
    if !bare.is_empty() {
        files.push((
            format!("{name}-NPTH.drl"),
            excellon("unplated holes", &bare),
        ));
    }

    // Assembly: positions and a bill of materials, as JLCPCB lays them out.
    let reference = |placement: &BoardPlacement| -> String {
        drawing
            .placement_part(placement)
            .and_then(|part| part.info.as_ref())
            .map(|info| info.reference())
            .unwrap_or_default()
    };
    let mut placements: Vec<&BoardPlacement> = board.placements.iter().collect();
    placements.sort_by_cached_key(|placement| reference(placement));

    let mut positions = vec!["Designator,Mid X,Mid Y,Layer,Rotation".to_string()];
    let mut bom: BTreeMap<String, BomLine> = BTreeMap::new();
    for placement in &placements {
        let Some(part) = drawing.placement_part(placement) else {
            continue;
        };
        let Some(info) = part.info.as_ref() else {
            continue;
        };
        // The variant chosen says what's fitted, and its values.
        let fitted = crate::variants::fitted(drawing, part);
        let value = crate::variants::value(drawing, part);
        let attributes = footprints
            .get(&placement.footprint)
            .map(|f| f.attributes.clone())
            .unwrap_or_default();
        let unfitted = attributes.board_only || attributes.not_fitted || !fitted;
        let mut degrees = (placement.rotation * 180.0 / PI) % 360.0;
        if degrees < 0.0 {
            degrees += 360.0;
        }
        let layer = if placement.is_bottom() {
            "Bottom"
        } else {
            "Top"
        };
        if !(unfitted || attributes.exclude_from_positions) {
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
        }
        if unfitted || attributes.exclude_from_bom {
            continue;
        }
        let comment = if value.is_empty() {
            info.name.clone()
        } else {
            value
        };
        let lcsc = lcsc::number(info, &comment);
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
    let total = drawing.board_components().len();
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
        format!(
            "Copper thickness: {} ({} oz)",
            board.copper_thickness(),
            (board.copper_ounces() * 100.0).round() / 100.0
        ),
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

pub(crate) fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// A primitive as runs of straight lines (arcs/curves flattened).
/// The runs [`primitive_polylines`] gives, split into dashes or dots for a
/// dashed, dotted or dash-dotted line or shape.
pub fn styled_polylines(p: &Primitive, steps: usize) -> Vec<Vec<Pt>> {
    let runs = primitive_polylines(p, steps);
    if !p.can_style() || p.line_style.is_solid() {
        return runs;
    }
    let pattern = p.line_style.pattern(p.line_width);
    runs.iter()
        .flat_map(|run| crate::line_style::dash(run, false, &pattern))
        .collect()
}

pub(crate) fn primitive_polylines(p: &Primitive, steps: usize) -> Vec<Vec<Pt>> {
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

pub(crate) fn sample_arc(a: &Arc, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let ang = a.start + a.sweep * (k as f64 / steps as f64);
            a.center + Pt::polar(a.radius, ang)
        })
        .collect()
}

pub(crate) fn sample_cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, steps: usize) -> Vec<Pt> {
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

/// Holes by diameter in microns, each as its two ends.
type Holes = BTreeMap<i64, Vec<(Pt, Pt)>>;

/// An Excellon drill file for `holes`: by diameter in microns, each hole's
/// two ends (the same point for a round hole; a slot is routed between them).
fn excellon(what: &str, holes: &BTreeMap<i64, Vec<(Pt, Pt)>>) -> String {
    let mut drill = vec![
        "M48".to_string(),
        format!("; eCad drill file, {what}"),
        "FMAT,2".to_string(),
        "METRIC,TZ".to_string(),
    ];
    for (i, d) in holes.keys().enumerate() {
        drill.push(format!("T{}C{:.3}", i + 1, *d as f64 / 1000.0));
    }
    drill.push("%".to_string());
    drill.push("G90".to_string());
    drill.push("G05".to_string());
    for (i, points) in holes.values().enumerate() {
        drill.push(format!("T{}", i + 1));
        for (a, b) in points {
            if a.distance(*b) < 1e-6 {
                drill.push(format!("X{:.3}Y{:.3}", a.x, a.y));
            } else {
                drill.push(format!("X{:.3}Y{:.3}G85X{:.3}Y{:.3}", a.x, a.y, b.x, b.y));
            }
        }
    }
    drill.push("T0".to_string());
    drill.push("M30".to_string());
    drill.join("\n") + "\n"
}
