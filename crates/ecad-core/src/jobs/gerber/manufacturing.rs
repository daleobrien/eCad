//! The manufacturing files of a board: [`manufacturing`] makes them in
//! order, each kind (copper, mask, silkscreen, drill and so on) by a method
//! of [`Job`].

use super::*;
use crate::board::{Board, FootprintAttributes};
use crate::expand::Expanded;
use crate::model::PartInfo;
use crate::outlines::ring_area;
use crate::poured::Fill;
use crate::reference_spot::drawing_spots;
use crate::silk::{silk_fill, silk_paths, silk_pen, SILK_MARGIN};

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
    let job = Job {
        drawing,
        footprints,
        board,
        name,
        copper: BoardCopper::with_fills(drawing, footprints, Some(&fills)),
    };
    // Lowest priority first, so a higher pour inside a lower one's hole
    // is drawn after that hole is cleared.
    fills.sort_by_key(|fill| fill.priority);
    let mut out = Output {
        files: Vec::new(),
        notes: Vec::new(),
    };
    job.copper_layers(&fills, &expanded, &mut out);
    job.mask(&mut out);
    job.paste(&mut out);
    job.silkscreen(&mut out);
    job.edge(&mut out);
    job.drill(&mut out);
    let assembled = job.assembled();
    job.positions(&assembled, &mut out);
    job.bom(&assembled, &mut out);
    job.unfinished(&mut out);
    job.fabrication(&mut out);
    Some(out)
}

/// The board being made, and its copper. Each method adds one kind of file.
struct Job<'a> {
    drawing: &'a Drawing,
    footprints: &'a HashMap<String, Footprint>,
    board: &'a Board,
    /// What the files are named after.
    name: &'a str,
    copper: BoardCopper,
}

/// The silkscreen of each face, and whether anything's on the bottom.
struct Silk {
    top: GerberWriter,
    bottom: GerberWriter,
    any_bottom: bool,
}

impl Silk {
    fn face(&mut self, bottom: bool) -> &mut GerberWriter {
        if bottom {
            &mut self.bottom
        } else {
            &mut self.top
        }
    }

    /// A face to draw on, which the bottom then needs a file for.
    fn on(&mut self, bottom: bool) -> &mut GerberWriter {
        self.any_bottom |= bottom;
        self.face(bottom)
    }

    /// `words` on a face, in the stroke font.
    fn print(&mut self, words: &str, size: f64, at: Pt, bottom: bool) {
        let width = silk_pen(size);
        for run in silk_strokes(words, size, at, bottom) {
            self.face(bottom).stroke(&run, width);
        }
    }
}

/// A part on the board, as the assembly files need it.
struct Assembled<'a> {
    placement: &'a BoardPlacement,
    info: &'a PartInfo,
    /// Its value in the variant chosen.
    value: String,
    attributes: FootprintAttributes,
    /// Nothing is fitted there.
    unfitted: bool,
}

impl<'a> Job<'a> {
    /// Copper, with any fill.
    fn copper_layers(&self, fills: &[Fill], expanded: &[Expanded], out: &mut Output) {
        let name = self.name;
        let (drawing, footprints, board) = (self.drawing, self.footprints, self.board);
        let (rounded, drops) = {
            let netlist = crate::netlist::Netlist::new(drawing);
            let limits = crate::rules::NetLimits::new(drawing, &netlist, board);
            let bare = BoardCopper::new(drawing, footprints);
            let finished = crate::corners::for_board(board, &bare, &limits);
            let made = finished.as_ref().map_or(&bare, |f| &f.copper);
            let drops = crate::teardrop::for_board(board, made, &limits);
            (finished.map(|f| f.paths).unwrap_or_default(), drops)
        };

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
            for site in &self.copper.pads {
                if site.has_layer(layer) {
                    g.pad(site, 0.0);
                }
            }
            for (t, track) in self.copper.tracks.iter().enumerate() {
                if track.layer != layer {
                    continue;
                }
                match rounded.get(&t) {
                    Some(path) => g.stroke(path, track.width),
                    None => g.line(&track.points, track.width),
                }
            }
            for via in self.copper.vias.iter().filter(|via| via.on(layer)) {
                g.circle(via.at, via.diameter);
            }
            for drop in drops.iter().filter(|d| d.layer == layer) {
                g.region(&drop.outline);
            }
            out.files.push((format!("{name}-{file}.gbr"), g.text()));
        }
    }

    /// Solder-mask openings (pads only; vias are covered).
    fn mask(&self, out: &mut Output) {
        let name = self.name;
        for (layer, file, function) in [
            (CopperLayer::Top, "F_Mask", "Soldermask,Top"),
            (CopperLayer::Bottom, "B_Mask", "Soldermask,Bot"),
        ] {
            let mut g = GerberWriter::new(function, true);
            for (site, grow) in mask_openings(&self.copper, layer) {
                g.pad(site, grow);
            }
            out.files.push((format!("{name}-{file}.gbr"), g.text()));
        }
    }

    /// Paste for SMD pads, one file per side.
    fn paste(&self, out: &mut Output) {
        let name = self.name;
        for (bottom, file, function) in [
            (false, "F_Paste", "Paste,Top"),
            (true, "B_Paste", "Paste,Bot"),
        ] {
            let mut g = GerberWriter::new(function, false);
            for site in &self.copper.pads {
                if let Some(grow) = site.paste_grow.filter(|_| site.bottom == bottom) {
                    // Never shrink a pad's paste away to nothing.
                    let least = -(site.size.0.min(site.size.1) / 2.0) * 0.9;
                    g.pad(site, grow.max(least));
                }
            }
            if bottom && !self.copper.pads.iter().any(|s| s.bottom) {
                continue;
            }
            out.files.push((format!("{name}-{file}.gbr"), g.text()));
        }
    }

    /// Silkscreen: the footprints' drawing and text, the text drawn with a
    /// small stroke font, and the user's own text.
    fn silkscreen(&self, out: &mut Output) {
        let name = self.name;
        let mut silk = Silk {
            top: GerberWriter::new("Legend,Top", false),
            bottom: GerberWriter::new("Legend,Bot", false),
            any_bottom: false,
        };
        self.silk_drawings(&mut silk);
        self.silk_texts(&mut silk);
        self.silk_board_texts(&mut silk);
        // None of it on bare copper: the mask's openings are cleared from it, and
        // a margin round them.
        for (silk, layer) in [
            (&mut silk.top, CopperLayer::Top),
            (&mut silk.bottom, CopperLayer::Bottom),
        ] {
            if !silk.is_empty() {
                let openings = mask_openings(&self.copper, layer);
                silk.clear_pads(openings.map(|(site, grow)| (site, grow + SILK_MARGIN)));
            }
        }
        out.files
            .push((format!("{name}-F_SilkS.gbr"), silk.top.text()));
        if silk.any_bottom || self.board.placements.iter().any(|p| p.is_bottom()) {
            out.files
                .push((format!("{name}-B_SilkS.gbr"), silk.bottom.text()));
        }
    }

    /// The footprints' drawing.
    fn silk_drawings(&self, silk: &mut Silk) {
        for placement in &self.board.placements {
            let Some(footprint) = self.footprints.get(&placement.footprint) else {
                continue;
            };
            // Each face's silkscreen goes on the board face it lands on.
            for graphic in &footprint.graphics {
                if graphic.layer != FootprintLayer::Silk {
                    continue;
                }
                let bottom = placement.is_bottom() != graphic.back;
                let silk = silk.on(bottom);
                if let Some(edge) = silk_fill(&graphic.item) {
                    silk.fill(&edge.placed(|p| placement.world(p)));
                }
                for path in silk_paths(&graphic.item) {
                    let path = path.placed(|p| placement.world(p));
                    silk.stroke(&path, graphic.item.line_width);
                }
            }
        }
    }

    /// The footprints' silk text, as the board view draws it: at its place
    /// and size, on the face it lands on (mirrored there on the bottom).
    /// A footprint that places no reference gets one clear of the pads.
    fn silk_texts(&self, silk: &mut Silk) {
        let spots = drawing_spots(self.drawing, self.board, self.footprints);
        for placement in &self.board.placements {
            let Some(footprint) = self.footprints.get(&placement.footprint) else {
                continue;
            };
            let info = self
                .drawing
                .placement_part(placement)
                .and_then(|part| part.info.as_ref());
            let labels = info.map(|info| (info.reference(), info.value.clone()));
            let labels = labels.as_ref().map(|l| (l.0.as_str(), l.1.as_str()));
            for text in &footprint.texts {
                if text.layer != FootprintLayer::Silk || text.hidden {
                    continue;
                }
                let Some(words) = placement.shown_text(text, labels) else {
                    continue;
                };
                let bottom = placement.is_bottom() != text.back;
                silk.any_bottom |= bottom;
                silk.print(&words, text.size, placement.world(text.at), bottom);
            }
            if let (Some((reference, _)), Some(spot)) = (labels, spots.get(&placement.id)) {
                silk.print(reference, spot.size, spot.at, placement.is_bottom());
            }
        }
    }

    /// The user's own text on the board.
    fn silk_board_texts(&self, silk: &mut Silk) {
        for text in &self.board.texts {
            if text.layer != FootprintLayer::Silk {
                continue;
            }
            let silk = silk.on(text.back);
            for run in text.strokes() {
                silk.stroke(&run, text.pen());
            }
        }
    }

    /// Board outline.
    fn edge(&self, out: &mut Output) {
        let name = self.name;
        let mut edge = GerberWriter::new("Profile,NP", false);
        let mut outline = self.board.outline.clone();
        if let Some(first) = outline.first().copied() {
            outline.push(first);
        }
        edge.line(&outline, 0.1);
        out.files
            .push((format!("{name}-Edge_Cuts.gbr"), edge.text()));
    }

    /// Drill: plated holes in through-hole pads and vias, then bare holes in
    /// a file of their own.
    fn drill(&self, out: &mut Output) {
        let (name, board) = (self.name, self.board);
        let mut plated: BTreeMap<i64, Vec<(Pt, Pt)>> = BTreeMap::new();
        let mut bare: BTreeMap<i64, Vec<(Pt, Pt)>> = BTreeMap::new();
        let size = |d: f64| (d * 1000.0).round() as i64;
        for site in &self.copper.pads {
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
        let number =
            |layer: CopperLayer| stack.iter().position(|l| *l == layer).map_or(0, |i| i + 1);
        let mut spans: BTreeMap<(usize, usize), Holes> = BTreeMap::new();
        for via in &self.copper.vias {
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
        out.files
            .push((format!("{name}.drl"), excellon("plated holes", &plated)));
        for ((a, b), holes) in &spans {
            let count: usize = holes.values().map(Vec::len).sum();
            out.files.push((
                format!("{name}-L{a}-L{b}.drl"),
                excellon(&format!("vias from layer {a} to layer {b}"), holes),
            ));
            out.notes.push(format!(
                "{count} blind or buried via{} from layer {a} to layer {b}, drilled from {name}-L{a}-L{b}.drl.",
                if count == 1 { "" } else { "s" }
            ));
        }
        if !bare.is_empty() {
            out.files.push((
                format!("{name}-NPTH.drl"),
                excellon("unplated holes", &bare),
            ));
        }
    }

    /// The parts on the board with their details, by reference.
    fn assembled(&self) -> Vec<Assembled<'a>> {
        let drawing = self.drawing;
        let reference = |placement: &BoardPlacement| -> String {
            drawing
                .placement_part(placement)
                .and_then(|part| part.info.as_ref())
                .map(|info| info.reference())
                .unwrap_or_default()
        };
        let mut placements: Vec<&BoardPlacement> = self.board.placements.iter().collect();
        placements.sort_by_cached_key(|placement| reference(placement));
        placements
            .into_iter()
            .filter_map(|placement| {
                let part = drawing.placement_part(placement)?;
                let info = part.info.as_ref()?;
                // The variant chosen says what's fitted, and its values.
                let fitted = crate::variants::fitted(drawing, part);
                let value = crate::variants::value(drawing, part);
                let attributes = self
                    .footprints
                    .get(&placement.footprint)
                    .map(|f| f.attributes.clone())
                    .unwrap_or_default();
                let unfitted = attributes.board_only || attributes.not_fitted || !fitted;
                Some(Assembled {
                    placement,
                    info,
                    value,
                    attributes,
                    unfitted,
                })
            })
            .collect()
    }

    /// Assembly: where each part goes, as JLCPCB lays it out.
    fn positions(&self, assembled: &[Assembled], out: &mut Output) {
        let name = self.name;
        let mut positions = vec!["Designator,Mid X,Mid Y,Layer,Rotation".to_string()];
        for part in assembled {
            if part.unfitted || part.attributes.exclude_from_positions {
                continue;
            }
            let placement = part.placement;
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
                    csv(&part.info.reference()),
                    csv(&format!("{:.3}mm", placement.offset.x)),
                    csv(&format!("{:.3}mm", placement.offset.y)),
                    csv(layer),
                    csv(&format!("{:.0}", degrees)),
                ]
                .join(","),
            );
        }
        out.files
            .push((format!("{name}-positions.csv"), positions.join("\n") + "\n"));
    }

    /// Assembly: the bill of materials, as JLCPCB lays it out.
    fn bom(&self, assembled: &[Assembled], out: &mut Output) {
        let name = self.name;
        let mut bom: BTreeMap<String, BomLine> = BTreeMap::new();
        for part in assembled {
            if part.unfitted || part.attributes.exclude_from_bom {
                continue;
            }
            let info = part.info;
            let comment = if part.value.is_empty() {
                info.name.clone()
            } else {
                part.value.clone()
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
        out.files
            .push((format!("{name}-bom.csv"), bom_lines.join("\n") + "\n"));
    }

    /// Notes on what isn't on the board yet, or isn't routed.
    fn unfinished(&self, out: &mut Output) {
        let placed = self.board.placements.len();
        let total = self.drawing.board_components().len();
        if total > placed {
            let missing = total - placed;
            out.notes.push(if missing == 1 {
                "1 part has no footprint on the PCB and isn't in these files.".to_string()
            } else {
                format!("{missing} parts have no footprint on the PCB and aren't in these files.")
            });
        }
        let unrouted = self.copper.unrouted().len();
        if unrouted > 0 {
            out.notes.push(if unrouted == 1 {
                "1 connection is not routed yet.".to_string()
            } else {
                format!("{unrouted} connections are not routed yet.")
            });
        }
    }

    /// What to ask the fab for.
    fn fabrication(&self, out: &mut Output) {
        let (name, board) = (self.name, self.board);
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
        out.files
            .push((format!("{name}-fabrication.txt"), fabrication));
    }
}

pub(crate) fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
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
