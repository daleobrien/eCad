//! eCad's routing put back in the KiCad board it was imported from: the
//! tracks and vias laid since are added to the file's own text and nothing
//! else in it changes, so KiCad's DRC judges the board its designer drew
//! (`ecad-eval kicad`, `docs/evals.md`).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use anyhow::{bail, Context, Result};

use super::{import_board, Nets};
use crate::board::{Board, CopperLayer, Footprint, Track, Via};
use crate::board_copper::BoardCopper;
use crate::geometry::Pt;
use crate::kicad::parse;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::Fill;

/// `original` (a `.kicad_pcb`'s text) with the copper `drawing` has and it
/// doesn't. `drawing` is its import, routed: pads that have moved or changed
/// nets since (a pin swap) are refused, as the file's would be wrong. `fill`
/// is `drawing`'s pours filled, which some copper gets its net from.
pub fn with_copper(
    original: &str,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    fill: &[Fill],
) -> Result<String> {
    let before = import_board(original, "board")?;
    let copper = BoardCopper::with_fills(drawing, footprints, Some(fill));
    let netlist = Netlist::new(drawing);
    let was = BoardCopper::new(&before.drawing, &before.footprints);
    if pads(&copper, &netlist) != pads(&was, &Netlist::new(&before.drawing)) {
        bail!("the board's pads have moved or changed nets since it was imported");
    }
    let start = board_of(&before.drawing)?;

    let root = parse(original)?;
    // Files before KiCad 10 number their nets in a table.
    let numbers: HashMap<String, String> =
        Nets::of(&root).0.into_iter().map(|(n, s)| (s, n)).collect();
    let net = |index: Option<usize>| -> Result<String> {
        let Some(index) = index else {
            return Ok(String::new());
        };
        let name = &netlist.nets[index].name;
        if numbers.is_empty() {
            return Ok(format!(" (net {})", quoted(name)));
        }
        let number = numbers
            .get(name)
            .with_context(|| format!("the KiCad board has no net {name:?}"))?;
        Ok(format!(" (net {number})"))
    };
    let at = |p: Pt| {
        let p = p - before.moved;
        format!("{} {}", number(p.x), number(-p.y))
    };

    let mut added = String::new();
    let nets = copper.net_of_group();
    let group = |i: usize| nets.get(&copper.group[i]).copied();
    for (t, track) in copper.tracks.iter().enumerate() {
        if start.tracks.iter().any(|s| same_track(s, track)) {
            continue;
        }
        let net = net(group(copper.track_base() + t))?;
        for ends in track.points.windows(2) {
            writeln!(
                added,
                "\t(segment (start {}) (end {}) (width {}) (layer \"{}\"){net})",
                at(ends[0]),
                at(ends[1]),
                number(track.width),
                layer_name(track.layer),
            )?;
        }
    }
    let base = copper.track_base() + copper.tracks.len();
    for (v, via) in copper.vias.iter().enumerate() {
        if start.vias.iter().any(|s| same_via(s, via)) {
            continue;
        }
        let [from, to] = via.span.unwrap_or([CopperLayer::Top, CopperLayer::Bottom]);
        writeln!(
            added,
            "\t(via{} (at {}) (size {}) (drill {}) (layers \"{}\" \"{}\"){})",
            if via.span.is_some() { " blind" } else { "" },
            at(via.at),
            number(via.diameter),
            number(via.drill),
            layer_name(from),
            layer_name(to),
            net(group(base + v).or(copper.via_nets[v]))?,
        )?;
    }

    let end = original
        .rfind(')')
        .context("the KiCad board's text has no end")?;
    Ok(format!("{}{added}{}", &original[..end], &original[end..]))
}

fn board_of(drawing: &Drawing) -> Result<&Board> {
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

fn layer_name(layer: CopperLayer) -> String {
    match layer {
        CopperLayer::Top => "F.Cu".to_string(),
        CopperLayer::Bottom => "B.Cu".to_string(),
        CopperLayer::Inner(n) => format!("In{n}.Cu"),
    }
}

/// Millimetres to KiCad's nanometre, with no needless zeros.
fn number(v: f64) -> String {
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_string()
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}
