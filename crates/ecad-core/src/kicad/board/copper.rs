//! A board file's copper: tracks (`segment`s, and `arc`s as short lines),
//! vias with the layers they span, pours (`zone`) by net and layer, and rule
//! areas as keep-outs. Fills in the file are left: eCad pours its own.

use uuid::Uuid;

use super::{arc_line, open_polygon, pts_of, Layers, Nets, Notes};
use crate::board::{Board, CopperLayer, Track, Via, Zone};
use crate::keepout::Keepout;
use crate::kicad::footprint::{atoms, xy};
use crate::kicad::footprint_graphics::arc_points;
use crate::kicad::SExpr;

pub(crate) fn read(
    root: &SExpr,
    layers: &Layers,
    nets: &Nets,
    board: &mut Board,
    notes: &mut Notes,
) {
    for item in root.items() {
        match item.head() {
            Some("segment") => {
                let (Some(a), Some(b)) = (xy(item.child("start")), xy(item.child("end"))) else {
                    continue;
                };
                let Some(layer) = layer_of(item, layers) else {
                    continue;
                };
                if a.distance(b) < 1e-9 {
                    notes.count("tracks of no length left out");
                    continue;
                }
                board
                    .tracks
                    .push(Track::new(layer, width(item, board), vec![a, b]));
            }
            Some("arc") => {
                let (Some(arc), Some(layer)) = (arc_points(item), layer_of(item, layers)) else {
                    continue;
                };
                notes.count("track arcs came in as short straight lines");
                board
                    .tracks
                    .push(Track::new(layer, width(item, board), arc_line(arc)));
            }
            Some("via") => {
                if let Some(via) = via(item, layers, nets) {
                    board.vias.push(via);
                }
            }
            Some("zone") => zone(item, layers, nets, board, notes),
            // A footprint's zones (an antenna's keep-out) are in board
            // coordinates already.
            Some("footprint") => {
                for z in item.children("zone") {
                    zone(z, layers, nets, board, notes);
                }
            }
            _ => {}
        }
    }
}

fn layer_of(item: &SExpr, layers: &Layers) -> Option<CopperLayer> {
    layers.get(item.child("layer")?.atom(1)?)
}

fn width(item: &SExpr, board: &Board) -> f64 {
    item.child("width")
        .and_then(|w| w.number(1))
        .filter(|w| *w > 0.0)
        .unwrap_or(board.track_width)
}

fn via(item: &SExpr, layers: &Layers, nets: &Nets) -> Option<Via> {
    let at = xy(item.child("at"))?;
    let diameter = item.child("size").and_then(|s| s.number(1)).unwrap_or(0.6);
    let drill = item.child("drill").and_then(|d| d.number(1)).unwrap_or(0.3);
    let ends: Vec<CopperLayer> = item
        .child("layers")
        .map(atoms)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|name| layers.get(name))
        .collect();
    let through = |l: &CopperLayer| matches!(l, CopperLayer::Top | CopperLayer::Bottom);
    let span = match ends[..] {
        [a, b] if !(through(&a) && through(&b)) && a != b => Some([a, b]),
        _ => None,
    };
    Some(Via {
        id: Uuid::new_v4(),
        at,
        diameter,
        drill,
        span,
        // Kept, so a stitching via only a pour reaches stays on its net.
        net: nets.of_item(item),
    })
}

fn zone(item: &SExpr, layers: &Layers, nets: &Nets, board: &mut Board, notes: &mut Notes) {
    let polygons = item.children("polygon");
    let Some(outline) = polygons
        .first()
        .and_then(|p| p.child("pts"))
        .map(|pts| open_polygon(pts_of(pts)))
        .filter(|o| o.len() >= 3)
    else {
        return;
    };
    if polygons.len() > 1 {
        notes.count("holes in zones left out (the zone fills them)");
    }
    let on = layers.of_item(item);
    if on.is_empty() {
        return;
    }
    if let Some(rules) = item.child("keepout") {
        keepout(item, rules, outline, &on, layers, board, notes);
        return;
    }
    let net = item
        .child("net_name")
        .and_then(|n| n.atom(1))
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .or_else(|| nets.of_item(item));
    let Some(net) = net else {
        notes.count("pours with no net left out");
        return;
    };
    let connect = item.child("connect_pads");
    match connect.and_then(|c| c.atom(1)) {
        Some("yes") => notes.count("pours joining pads solidly came in with thermal spokes"),
        Some("no") => notes.count("pours not joining pads came in with thermal spokes"),
        Some("thru_hole_only") => {
            notes.count("pours joining only through-hole pads came in joining every pad")
        }
        _ => {}
    }
    let fill = item.child("fill");
    for layer in on {
        let mut z = Zone::new(&net, layer);
        z.outline = outline.clone();
        z.priority = item
            .child("priority")
            .and_then(|p| p.number(1))
            .map(|p| p as i32);
        z.gap = connect
            .and_then(|c| c.child("clearance"))
            .and_then(|c| c.number(1));
        z.spoke = fill
            .and_then(|f| f.child("thermal_bridge_width"))
            .and_then(|w| w.number(1));
        z.keep_islands = fill
            .and_then(|f| f.child("island_removal_mode"))
            .and_then(|m| m.number(1))
            == Some(1.0);
        board.zones.push(z);
    }
}

/// A rule area: a keep-out per layer, or one for every layer.
fn keepout(
    item: &SExpr,
    rules: &SExpr,
    outline: Vec<crate::geometry::Pt>,
    on: &[CopperLayer],
    layers: &Layers,
    board: &mut Board,
    notes: &mut Notes,
) {
    let barred = |what: &str| rules.child(what).and_then(|c| c.atom(1)) == Some("not_allowed");
    let (tracks, vias, pours, parts) = (
        barred("tracks"),
        barred("vias"),
        barred("copperpour"),
        barred("footprints"),
    );
    if barred("pads") {
        notes.count("rule areas keep out pads, which eCad's keep-outs don't");
    }
    if !(tracks || vias || pours || parts) {
        notes.count("rule areas that keep nothing out left out");
        return;
    }
    let every = layers.all().iter().all(|l| on.contains(l));
    let each: Vec<Option<CopperLayer>> = if every {
        vec![None]
    } else {
        on.iter().copied().map(Some).collect()
    };
    let name = item
        .child("name")
        .and_then(|n| n.atom(1))
        .unwrap_or("")
        .to_string();
    for layer in each {
        board.keepouts.push(Keepout {
            id: Uuid::new_v4(),
            name: name.clone(),
            outline: outline.clone(),
            layer,
            tracks,
            vias,
            pours,
            parts,
            extra: Default::default(),
        });
    }
}
