//! eCad's routing put back in the KiCad board it was imported from: the
//! tracks and vias laid since are added to the file's own text and nothing
//! else in it changes, so KiCad's DRC judges the board its designer drew
//! (`ecad-eval kicad`, `docs/evals.md`). [`added_copper`] is that copper by
//! itself, for the KiCad plugin (`ecad-kicad`).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use anyhow::{bail, Context, Result};

use super::{import_board, BoardImport, Nets};
use crate::board::{Board, CopperLayer, Footprint, Track, Via};
use crate::board_copper::BoardCopper;
use crate::geometry::Pt;
use crate::kicad::parse;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::Fill;

/// Copper a routed import has and its KiCad board doesn't, in KiCad's own
/// coordinates (millimetres, y down) and names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddedCopper {
    pub tracks: Vec<AddedTrack>,
    pub vias: Vec<AddedVia>,
    /// How many of the board's own tracks and vias the drawing no longer has
    /// as they were.
    pub gone: usize,
}

/// A straight piece of track to add to a KiCad board.
#[derive(Clone, Debug, PartialEq)]
pub struct AddedTrack {
    pub start: Pt,
    pub end: Pt,
    pub width: f64,
    pub layer: String,
    pub net: Option<String>,
}

/// A via to add to a KiCad board.
#[derive(Clone, Debug, PartialEq)]
pub struct AddedVia {
    pub at: Pt,
    pub diameter: f64,
    pub drill: f64,
    /// The layers it runs between.
    pub layers: [String; 2],
    /// Whether it stops short of a side of the board.
    pub blind: bool,
    pub net: Option<String>,
}

/// The copper `drawing` has and `before`, the import it was routed from,
/// doesn't. Pads that have moved or changed nets since (a pin swap) are
/// refused, as the file's would be wrong. `fill` is `drawing`'s pours filled,
/// which some copper gets its net from.
pub fn added_copper(
    before: &BoardImport,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    fill: &[Fill],
) -> Result<AddedCopper> {
    let copper = BoardCopper::with_fills(drawing, footprints, Some(fill));
    let netlist = Netlist::new(drawing);
    let was = BoardCopper::new(&before.drawing, &before.footprints);
    if pads(&copper, &netlist) != pads(&was, &Netlist::new(&before.drawing)) {
        bail!("the board's pads have moved or changed nets since it was imported");
    }
    let start = board_of(&before.drawing)?;
    let at = |p: Pt| {
        let p = p - before.moved;
        Pt::new(p.x, -p.y)
    };
    let name = |index: Option<usize>| index.map(|i| netlist.nets[i].name.clone());
    let nets = copper.net_of_group();
    let group = |i: usize| nets.get(&copper.group[i]).copied();

    let mut added = AddedCopper::default();
    for (t, track) in copper.tracks.iter().enumerate() {
        if start.tracks.iter().any(|s| same_track(s, track)) {
            continue;
        }
        let net = name(group(copper.track_base() + t));
        for ends in track.points.windows(2) {
            added.tracks.push(AddedTrack {
                start: at(ends[0]),
                end: at(ends[1]),
                width: track.width,
                layer: layer_name(track.layer),
                net: net.clone(),
            });
        }
    }
    let base = copper.track_base() + copper.tracks.len();
    for (v, via) in copper.vias.iter().enumerate() {
        if start.vias.iter().any(|s| same_via(s, via)) {
            continue;
        }
        let span = via.span.unwrap_or([CopperLayer::Top, CopperLayer::Bottom]);
        added.vias.push(AddedVia {
            at: at(via.at),
            diameter: via.diameter,
            drill: via.drill,
            layers: span.map(layer_name),
            blind: via.span.is_some(),
            net: name(group(base + v).or(copper.via_nets[v])),
        });
    }
    let now = board_of(drawing)?;
    let lost = |s: &&Track| !now.tracks.iter().any(|t| same_track(s, t));
    added.gone = start.tracks.iter().filter(lost).count();
    let lost = |s: &&Via| !now.vias.iter().any(|v| same_via(s, v));
    added.gone += start.vias.iter().filter(lost).count();
    Ok(added)
}

/// `original` (a `.kicad_pcb`'s text) with the copper `drawing` has and it
/// doesn't ([`added_copper`]). `drawing` is its import, routed.
pub fn with_copper(
    original: &str,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    fill: &[Fill],
) -> Result<String> {
    let before = import_board(original, "board")?;
    let copper = added_copper(&before, drawing, footprints, fill)?;

    let root = parse(original)?;
    // Files before KiCad 10 number their nets in a table.
    let numbers: HashMap<String, String> =
        Nets::of(&root).0.into_iter().map(|(n, s)| (s, n)).collect();
    let net = |name: &Option<String>| -> Result<String> {
        let Some(name) = name else {
            return Ok(String::new());
        };
        if numbers.is_empty() {
            return Ok(format!(" (net {})", quoted(name)));
        }
        let number = numbers
            .get(name)
            .with_context(|| format!("the KiCad board has no net {name:?}"))?;
        Ok(format!(" (net {number})"))
    };
    let at = |p: Pt| format!("{} {}", number(p.x), number(p.y));

    let mut added = String::new();
    for track in &copper.tracks {
        writeln!(
            added,
            "\t(segment (start {}) (end {}) (width {}) (layer \"{}\"){})",
            at(track.start),
            at(track.end),
            number(track.width),
            track.layer,
            net(&track.net)?,
        )?;
    }
    for via in &copper.vias {
        writeln!(
            added,
            "\t(via{} (at {}) (size {}) (drill {}) (layers \"{}\" \"{}\"){})",
            if via.blind { " blind" } else { "" },
            at(via.at),
            number(via.diameter),
            number(via.drill),
            via.layers[0],
            via.layers[1],
            net(&via.net)?,
        )?;
    }

    let end = original
        .rfind(')')
        .context("the KiCad board's text has no end")?;
    Ok(format!("{}{added}{}", &original[..end], &original[end..]))
}

pub(super) fn board_of(drawing: &Drawing) -> Result<&Board> {
    drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
        .context("the drawing has no board")
}

/// How many pads there are of each number, place (to a micron) and net.
fn pads(copper: &BoardCopper, netlist: &Netlist) -> BTreeMap<(i32, i64, i64, String), usize> {
    let mut out = BTreeMap::new();
    let micron = |v: f64| (v * 1e3).round() as i64;
    for pad in &copper.pads {
        let net = pad.net.map_or("", |n| netlist.nets[n].name.as_str());
        let key = (
            pad.number,
            micron(pad.center.x),
            micron(pad.center.y),
            net.to_string(),
        );
        *out.entry(key).or_default() += 1;
    }
    out
}

fn same_track(a: &Track, b: &Track) -> bool {
    a.layer == b.layer
        && a.width == b.width
        && a.points.len() == b.points.len()
        && a.points
            .iter()
            .zip(&b.points)
            .all(|(p, q)| p.distance(*q) < 1e-6)
}

fn same_via(a: &Via, b: &Via) -> bool {
    a.at.distance(b.at) < 1e-6 && a.diameter == b.diameter && a.span == b.span
}

pub(super) fn layer_name(layer: CopperLayer) -> String {
    match layer {
        CopperLayer::Top => "F.Cu".to_string(),
        CopperLayer::Bottom => "B.Cu".to_string(),
        CopperLayer::Inner(n) => format!("In{n}.Cu"),
    }
}

/// Millimetres to KiCad's nanometre, with no needless zeros.
pub(super) fn number(v: f64) -> String {
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_string()
}

pub(super) fn quoted(name: &str) -> String {
    let name = name.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", name.replace('\n', "\\n"))
}
