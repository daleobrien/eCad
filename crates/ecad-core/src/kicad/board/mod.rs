//! KiCad board (`.kicad_pcb`, KiCad 5 to 10) import: the board's footprints
//! back in library form, its outline, tracks, vias, pours and keep-outs, and
//! a stand-in schematic (a box per part, a label on each connected pin) so
//! eCad works its nets out as for any drawing. The conventions (y flipped,
//! angles kept, pad angles absolute, bottom parts mirrored in the file) are
//! set out in `docs/evals.md` (K1).
//!
//! `placed` turns placed footprints back into library ones, `outline` joins
//! `Edge.Cuts` into the outline and cut-outs, `copper` reads tracks, vias,
//! zones and rule areas, `stand_in` makes the schematic, and `rules`
//! brings in the project file's rules (`BoardImport::add_rules`, K3), and
//! `rename` names the footprints after the board for the app's import (K4).
//! `export` puts eCad's routing back in the file.

mod copper;
mod export;
mod outline;
mod placed;
mod rename;
mod rules;
mod stand_in;

pub use self::export::with_copper;

use std::collections::{BTreeMap, HashMap};

use anyhow::{bail, Result};
use uuid::Uuid;

use super::footprint::{atoms, xy};
use super::{parse, SExpr};
use crate::board::{Board, CopperLayer, Footprint, LAYER_COUNTS};
use crate::geometry::{Pt, Rect};
use crate::keepout::Keepout;
use crate::model::Drawing;
use crate::pour::Fill;

/// A board read from a `.kicad_pcb`.
pub struct BoardImport {
    /// The board on its own page, with a stand-in schematic after it.
    pub drawing: Drawing,
    /// The board's footprints by the name its placements use.
    pub footprints: HashMap<String, Footprint>,
    /// What didn't come in exactly, and how many of each.
    pub notes: Vec<String>,
    /// KiCad's own fill of each pour, as the file has it, in board
    /// coordinates: to check the board's connections against
    /// ([`crate::BoardCopper::with_fills`]). Not part of the drawing:
    /// eCad pours its own.
    pub fills: Vec<Fill>,
    /// eCad's rules whose KiCad checks the project sets to warning or
    /// ignore (see [`BoardImport::add_rules`]): the designer's routing may
    /// break them and still pass KiCad's DRC, which counts only errors.
    pub relaxed: Vec<crate::checks::Rule>,
    /// How far everything moved to put the outline's lower left corner at
    /// the origin, once y was flipped ([`with_copper`] moves it back).
    pub moved: Pt,
}

/// Read the KiCad board at `path` as eCad's import does: named after the
/// file, with the rules of the `.kicad_pro` and `.kicad_dru` beside it
/// when there are any (a problem with them goes in the notes), and the
/// footprints named after the board ([`BoardImport::name_footprints_after`]).
pub fn import_board_file(path: &std::path::Path) -> Result<BoardImport> {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported")
        .to_string();
    let text = crate::disk::read_to_string(path)
        .map_err(|error| anyhow::anyhow!("could not read {}: {error}", path.display()))?;
    let mut imported = import_board(&text, &name)?;
    let project = crate::disk::read_to_string(path.with_extension("kicad_pro")).ok();
    let custom = crate::disk::read_to_string(path.with_extension("kicad_dru")).ok();
    if let Some(project) = project {
        if let Err(error) = imported.add_rules(&project, custom.as_deref()) {
            imported
                .notes
                .push(format!("the project file's rules: {error:#}"));
        }
    }
    imported.name_footprints_after(&name);
    Ok(imported)
}

/// Read a KiCad 5 to 10 board. `name` names the drawing's pages.
pub fn import_board(text: &str, name: &str) -> Result<BoardImport> {
    let root = parse(text)?;
    if root.head() != Some("kicad_pcb") {
        bail!("this file isn't a KiCad board (.kicad_pcb)");
    }
    let mut notes = Notes::default();
    let layers = Layers::of(&root)?;
    let nets = Nets::of(&root);

    let placed = placed::read(&root, &nets, &mut notes);
    // A footprint's or pad's own clearance comes before its net's in
    // KiCad; eCad has no place for it yet.
    let own_clearance = |item: &SExpr| {
        ["clearance", "local_clearance"]
            .iter()
            .any(|key| item.child(key).and_then(|c| c.number(1)).is_some())
    };
    for footprint in footprints(&root) {
        if own_clearance(footprint) || footprint.children("pad").into_iter().any(own_clearance) {
            notes.count("footprints with a clearance of their own, over their nets': eCad keeps to the nets'");
        }
    }
    let mut board = Board {
        layer_count: layers.count,
        placements: Vec::new(),
        auto_place: false,
        ..Board::default()
    };
    if let Some(thickness) = root
        .child("general")
        .and_then(|g| g.child("thickness"))
        .and_then(|t| t.number(1))
    {
        board.thickness = thickness;
    }
    let mut fills = Vec::new();
    copper::read(&root, &layers, &nets, &mut board, &mut fills, &mut notes);

    match outline::read(&root, &mut notes) {
        Some(edges) => {
            board.outline = edges.outline;
            for cut in edges.cutouts {
                board.keepouts.push(Keepout {
                    id: Uuid::new_v4(),
                    name: "Cut-out".to_string(),
                    outline: cut,
                    layer: None,
                    tracks: true,
                    vias: true,
                    pours: true,
                    parts: true,
                    extra: Default::default(),
                });
            }
        }
        None => {
            notes.line("The board has no closed outline on Edge.Cuts; it came in as a rectangle round everything, 1 mm out.".to_string());
            let mut points: Vec<Pt> = placed.parts.iter().map(|p| p.placement.offset).collect();
            points.extend(board.tracks.iter().flat_map(|t| t.points.iter().copied()));
            points.extend(board.vias.iter().map(|v| v.at));
            let r = bounds_of(&points).unwrap_or(Rect::new(0.0, 0.0, 10.0, 10.0));
            board.outline = Board::rectangle(
                crate::model::Size::new(r.w + 2.0, r.h + 2.0),
                Pt::new(r.x - 1.0, r.y - 1.0),
            );
        }
    }

    // The outline's lower left corner to the board's origin.
    let corner = bounds_of(&board.outline).map_or(Pt::ORIGIN, |r| Pt::new(r.x, r.y));
    let shift = Pt::ORIGIN - corner;
    let mut parts = placed.parts;
    move_board(&mut board, &mut parts, shift);
    for fill in &mut fills {
        for contour in fill.shapes.iter_mut().flatten() {
            contour.iter_mut().for_each(|p| *p = round(*p + shift));
        }
    }

    let title = root.child("title_block");
    let mut drawing = stand_in::build(name, parts, board, title);
    let mut notes = notes.finish();
    // Before KiCad 6 the net classes were in the board file; later ones
    // are in the project file (`BoardImport::add_rules`).
    if is_legacy(&root) {
        rules::from_file(&root, &mut drawing, &mut notes);
    }
    Ok(BoardImport {
        drawing,
        footprints: placed.footprints,
        notes,
        fills,
        relaxed: Vec::new(),
        moved: shift,
    })
}

/// A footprint: `footprint`, or KiCad 5's `module`.
pub(crate) fn is_footprint(item: &SExpr) -> bool {
    matches!(item.head(), Some("footprint" | "module"))
}

/// The board's placed footprints.
pub(crate) fn footprints(root: &SExpr) -> impl Iterator<Item = &SExpr> {
    root.items().iter().filter(|item| is_footprint(item))
}

/// A board from before KiCad 6 (file version before 20211014), or with
/// `module`s: its net classes and minimums are in the file, not a project.
fn is_legacy(root: &SExpr) -> bool {
    let version = root
        .child("version")
        .and_then(|v| v.number(1))
        .unwrap_or(f64::MAX);
    version < 20_211_014.0 || root.child("module").is_some()
}

/// Move everything on the board by `d`.
fn move_board(board: &mut Board, parts: &mut [placed::PlacedPart], d: Pt) {
    let shift = |points: &mut Vec<Pt>| points.iter_mut().for_each(|p| *p = round(*p + d));
    shift(&mut board.outline);
    for keepout in &mut board.keepouts {
        shift(&mut keepout.outline);
    }
    for zone in &mut board.zones {
        shift(&mut zone.outline);
    }
    for track in &mut board.tracks {
        shift(&mut track.points);
    }
    for via in &mut board.vias {
        via.at = round(via.at + d);
    }
    for part in parts {
        part.placement.offset = round(part.placement.offset + d);
    }
}

fn round(p: Pt) -> Pt {
    super::round(p)
}

fn bounds_of(points: &[Pt]) -> Option<Rect> {
    let first = points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// Where a footprint's own drawing sits on the board: `at + R(angle) · local`,
/// with `at` and `local` already y-flipped. KiCad's angles turn
/// anticlockwise on screen, as eCad's do once y is flipped, so `angle` is
/// the file's as it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub at: Pt,
    pub angle: f64,
}

impl Frame {
    pub const BOARD: Frame = Frame {
        at: Pt::ORIGIN,
        angle: 0.0,
    };

    /// A footprint's frame, from its `(at x y angle)`.
    pub fn of(footprint: &SExpr) -> Frame {
        let at = footprint.child("at");
        Frame {
            at: xy(at).unwrap_or(Pt::ORIGIN),
            angle: at.and_then(|a| a.number(3)).unwrap_or(0.0).to_radians(),
        }
    }

    pub fn place(&self, p: Pt) -> Pt {
        p.rotated(self.angle, Pt::ORIGIN) + self.at
    }
}

/// An angle in radians brought into [0, 2π), to a millionth of a degree, so
/// equal turns compare equal.
pub(crate) fn turn(angle: f64) -> f64 {
    let degrees = (angle.to_degrees().rem_euclid(360.0) * 1e6).round() / 1e6;
    if degrees >= 360.0 {
        0.0
    } else {
        degrees.to_radians()
    }
}

/// The copper layers of the board, by KiCad name.
pub(crate) struct Layers {
    pub count: u32,
    names: HashMap<String, CopperLayer>,
}

impl Layers {
    /// From the board's `(layers …)` table, by name: newer files number
    /// them differently (`F.Cu` 0, `B.Cu` 2, `In1.Cu` 4).
    fn of(root: &SExpr) -> Result<Layers> {
        let copper: Vec<String> = root
            .child("layers")
            .map(|table| {
                table
                    .items()
                    .iter()
                    .skip(1)
                    .filter_map(|layer| layer.atom(1))
                    .filter(|name| name.ends_with(".Cu"))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let count = copper.len() as u32;
        if !LAYER_COUNTS.contains(&count) {
            bail!("the board has {count} copper layers; eCad takes {LAYER_COUNTS:?}");
        }
        let mut names = HashMap::new();
        for name in copper {
            let layer = match name.as_str() {
                "F.Cu" => CopperLayer::Top,
                "B.Cu" if count > 1 => CopperLayer::Bottom,
                other => {
                    let n = other
                        .strip_prefix("In")
                        .and_then(|n| n.strip_suffix(".Cu"))
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| *n >= 1 && *n + 1 < count);
                    match n {
                        Some(n) => CopperLayer::Inner(n as u8),
                        None => {
                            bail!("the board's copper layer {other} doesn't fit its {count} layers")
                        }
                    }
                }
            };
            names.insert(name, layer);
        }
        Ok(Layers { count, names })
    }

    pub fn get(&self, name: &str) -> Option<CopperLayer> {
        self.names.get(name).copied()
    }

    pub fn all(&self) -> Vec<CopperLayer> {
        CopperLayer::stack(self.count)
    }

    /// The copper layers a zone or rule area is on: its `layer` or `layers`,
    /// where `*.Cu` is all of them and `F&B.Cu` the two faces.
    pub fn of_item(&self, item: &SExpr) -> Vec<CopperLayer> {
        let mut words: Vec<&str> = Vec::new();
        for key in ["layer", "layers"] {
            if let Some(list) = item.child(key) {
                words.extend(atoms(list));
            }
        }
        let mut out: Vec<CopperLayer> = Vec::new();
        for word in words {
            let these = match word {
                "*.Cu" => self.all(),
                "F&B.Cu" => vec![CopperLayer::Top, CopperLayer::Bottom],
                other => self.get(other).into_iter().collect(),
            };
            for layer in these {
                if !out.contains(&layer) {
                    out.push(layer);
                }
            }
        }
        out
    }
}

/// Net names by number, for files before KiCad 10.
pub(crate) struct Nets(HashMap<String, String>);

impl Nets {
    fn of(root: &SExpr) -> Nets {
        Nets(
            root.children("net")
                .into_iter()
                .filter_map(|net| Some((net.atom(1)?.to_string(), net.atom(2)?.to_string())))
                .collect(),
        )
    }

    /// The net an item is on, by name: KiCad 10's `(net "GND")`, or an
    /// older file's `(net 3 "GND")` or `(net 3)`. `None` for no net.
    pub fn of_item(&self, item: &SExpr) -> Option<String> {
        let net = item.child("net")?;
        let name = match (net.atom(1), net.atom(2)) {
            (_, Some(name)) => name.to_string(),
            (Some(first), None) if !self.0.is_empty() && first.parse::<i64>().is_ok() => {
                self.0.get(first)?.clone()
            }
            (Some(name), None) => name.to_string(),
            _ => return None,
        };
        (!name.is_empty()).then_some(name)
    }
}

/// What didn't come in exactly: counted kinds of loss, and lines of their own.
#[derive(Default)]
pub(crate) struct Notes {
    counts: BTreeMap<&'static str, usize>,
    lines: Vec<String>,
}

impl Notes {
    /// One more of `what`, which reads after a number ("3 …").
    pub fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    pub fn line(&mut self, line: String) {
        self.lines.push(line);
    }

    fn finish(self) -> Vec<String> {
        let mut out = self.lines;
        out.extend(
            self.counts
                .into_iter()
                .map(|(what, n)| format!("{n} {what}.")),
        );
        out
    }
}

/// Most a flattened arc or circle strays from the curve, millimetres.
pub(crate) const ARC_TOLERANCE: f64 = 0.05;

/// The angle each straight piece of a curve of radius `r` may turn through to
/// stray no more than `within` from it.
fn arc_step(r: f64, within: f64) -> f64 {
    if r <= within {
        std::f64::consts::FRAC_PI_2
    } else {
        2.0 * (1.0 - within / r).acos()
    }
}

/// An arc through `[start, mid, end]` as short straight lines, from start to
/// end, none more than `within` from the curve.
pub(crate) fn arc_line([a, m, b]: [Pt; 3], within: f64) -> Vec<Pt> {
    let d = 2.0 * (a.x * (m.y - b.y) + m.x * (b.y - a.y) + b.x * (a.y - m.y));
    if d.abs() < 1e-12 {
        return vec![a, b];
    }
    let (aa, mm, bb) = (
        a.x * a.x + a.y * a.y,
        m.x * m.x + m.y * m.y,
        b.x * b.x + b.y * b.y,
    );
    let c = Pt::new(
        (aa * (m.y - b.y) + mm * (b.y - a.y) + bb * (a.y - m.y)) / d,
        (aa * (b.x - m.x) + mm * (a.x - b.x) + bb * (m.x - a.x)) / d,
    );
    let r = c.distance(a);
    let angle = |p: Pt| (p.y - c.y).atan2(p.x - c.x);
    let tau = std::f64::consts::TAU;
    let (from, through) = (angle(a), (angle(m) - angle(a)).rem_euclid(tau));
    let mut sweep = (angle(b) - from).rem_euclid(tau);
    if through > sweep {
        sweep -= tau;
    }
    let n = (sweep.abs() / arc_step(r, within)).ceil().max(1.0) as usize;
    let mut out = vec![a];
    for i in 1..n {
        let t = from + sweep * i as f64 / n as f64;
        out.push(Pt::new(c.x + r * t.cos(), c.y + r * t.sin()));
    }
    out.push(b);
    out
}

/// A circle as a closed polygon (the first corner not repeated).
pub(crate) fn circle_line(c: Pt, r: f64, within: f64) -> Vec<Pt> {
    let tau = std::f64::consts::TAU;
    let n = (tau / arc_step(r, within)).ceil().max(8.0) as usize;
    (0..n)
        .map(|i| {
            let t = tau * i as f64 / n as f64;
            Pt::new(c.x + r * t.cos(), c.y + r * t.sin())
        })
        .collect()
}

/// A `(pts …)` list: its `xy` corners and, in KiCad 7+, `arc`s along the way.
pub(crate) fn pts_of(pts: &SExpr, within: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for item in pts.items().iter().skip(1) {
        match item.head() {
            Some("xy") => out.extend(xy(Some(item))),
            Some("arc") => {
                if let Some(arc) = super::footprint_graphics::arc_points(item) {
                    let line = arc_line(arc, within);
                    let skip = usize::from(out.last().is_some_and(|p| p.distance(line[0]) < 1e-9));
                    out.extend(line.into_iter().skip(skip));
                }
            }
            _ => {}
        }
    }
    out
}

/// A polygon's corners without the first repeated at the end.
pub(crate) fn open_polygon(mut points: Vec<Pt>) -> Vec<Pt> {
    if points.len() > 1 && points[0].distance(points[points.len() - 1]) < 1e-9 {
        points.pop();
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_circle_arc_bends_the_way_its_middle_goes() {
        let up = arc_line(
            [Pt::new(-1.0, 0.0), Pt::new(0.0, 1.0), Pt::new(1.0, 0.0)],
            ARC_TOLERANCE,
        );
        assert!(up.iter().all(|p| p.y >= -1e-9));
        let down = arc_line(
            [Pt::new(-1.0, 0.0), Pt::new(0.0, -1.0), Pt::new(1.0, 0.0)],
            ARC_TOLERANCE,
        );
        assert!(down.iter().all(|p| p.y <= 1e-9));
        // Every corner is on the circle, and the chords stay close to it.
        assert!(up
            .iter()
            .all(|p| (p.distance(Pt::ORIGIN) - 1.0).abs() < 1e-9));
        assert!(up.len() > 4);
        assert_eq!(
            (up[0], *up.last().unwrap()),
            (Pt::new(-1.0, 0.0), Pt::new(1.0, 0.0))
        );
    }

    #[test]
    fn turns_compare_equal_whichever_way_round_they_came() {
        assert_eq!(turn(2.0 * std::f64::consts::PI), 0.0);
        assert_eq!(turn((270.0f64).to_radians() - (-90.0f64).to_radians()), 0.0);
        assert_eq!(
            turn(-std::f64::consts::FRAC_PI_2),
            turn((270.0f64).to_radians())
        );
    }

    #[test]
    fn nets_come_by_name_or_by_number() {
        let old = parse(
            r#"(kicad_pcb (net 0 "") (net 3 "/SDA") (pad "1" (net 3 "/SDA")) (segment (net 3)))"#,
        )
        .unwrap();
        let nets = Nets::of(&old);
        assert_eq!(
            nets.of_item(old.child("pad").unwrap()).as_deref(),
            Some("/SDA")
        );
        assert_eq!(
            nets.of_item(old.child("segment").unwrap()).as_deref(),
            Some("/SDA")
        );
        let new = parse(r#"(kicad_pcb (pad "1" (net "GND")) (pad "2" (net "")))"#).unwrap();
        let nets = Nets::of(&new);
        let pads = new.children("pad");
        assert_eq!(nets.of_item(pads[0]).as_deref(), Some("GND"));
        assert_eq!(nets.of_item(pads[1]), None);
    }

    #[test]
    fn copper_layers_come_by_name_in_any_numbering() {
        let root = parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal)
                (2 "B.Cu" signal) (5 "F.SilkS" user)))"#,
        )
        .unwrap();
        let layers = Layers::of(&root).unwrap();
        assert_eq!(layers.count, 4);
        assert_eq!(layers.get("In2.Cu"), Some(CopperLayer::Inner(2)));
        let zone = parse(r#"(zone (layers "F&B.Cu"))"#).unwrap();
        assert_eq!(
            layers.of_item(&zone),
            vec![CopperLayer::Top, CopperLayer::Bottom]
        );
        let zone = parse(r#"(zone (layers "*.Cu"))"#).unwrap();
        assert_eq!(layers.of_item(&zone).len(), 4);
        let three = parse(
            r#"(kicad_pcb (layers (0 "F.Cu" signal) (1 "In1.Cu" signal) (31 "B.Cu" signal)))"#,
        )
        .unwrap();
        assert!(Layers::of(&three).is_err());
    }
}
