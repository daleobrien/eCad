//! Copper pours, always right: each pour fills its outline (the board's,
//! when it has none of its own) on its layer, less every other net's copper
//! grown by the gap between the nets, less a strip along the board's edge
//! and room round higher-priority pours, with thermal spokes joining its
//! own net's pads. Necks too thin to make are taken out and sharp corners
//! rounded ([`rounding`], [`necks`], [`smooth`]), then islands (fill that
//! leads to no pad of its net, [`dead`]) are taken out unless kept.
//!
//! Pours fill in priority order: a pour's own, else by its net's kind,
//! signal above power above ground, so a ground pour fills round the
//! others. Filling is plain data in, plain data out, so the app can run it
//! away from the screen ([`fill_board`]).

pub(crate) mod cutout;
mod dead;
mod fill;
mod necks;
pub(crate) mod outlines;
mod rounding;
mod smooth;
pub use fill::FillMemo;
pub mod stitch;
#[cfg(test)]
mod tests;
mod unite;

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::{Board, CopperLayer, Zone};
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::net_props::BaseClass;
use crate::netlist::Netlist;
use crate::rules::{class_of, guessed_base, NetLimits};

/// The least thermal spoke, millimetres.
pub const SPOKE: f64 = 0.3;

/// A pour's copper, as filled.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    /// The pour's id.
    pub zone: Uuid,
    pub layer: CopperLayer,
    /// Its net, as an index into [`Netlist::nets`].
    pub net: Option<usize>,
    /// Its priority: higher fills first.
    pub priority: i32,
    /// Its pieces, each an outline then its holes, board millimetres.
    pub shapes: Vec<Vec<Vec<Pt>>>,
    /// How many islands were taken out.
    pub islands: usize,
    /// The copper's area, square millimetres.
    pub area: f64,
}

impl Fill {
    /// Whether `p` (board millimetres) is in its copper.
    pub fn contains(&self, p: Pt) -> bool {
        self.shapes.iter().any(|shape| piece_contains(shape, p))
    }
}

/// Whether `p` is in a piece of fill: inside its outline (the first
/// contour) and none of its holes.
pub fn piece_contains(piece: &[Vec<Pt>], p: Pt) -> bool {
    match piece.split_first() {
        Some((outline, holes)) => ring_holds(outline, p) && !holes.iter().any(|h| ring_holds(h, p)),
        None => false,
    }
}

/// The area of a piece of fill: its outline's less its holes'.
fn piece_area(piece: &[Vec<Pt>]) -> f64 {
    piece.iter().map(|c| ring_area(c)).sum::<f64>().abs()
}

/// The area inside `ring`, less than 0 when it goes clockwise.
pub(crate) fn ring_area(ring: &[Pt]) -> f64 {
    let side = |i: usize| (ring[i], ring[(i + 1) % ring.len()]);
    let twice = (0..ring.len())
        .map(side)
        .map(|(a, b)| a.x * b.y - b.x * a.y);
    twice.sum::<f64>() / 2.0
}

/// Whether `p` is inside `ring` (even-odd), worked out just as
/// [`outlines::shape_contains`] does.
pub(crate) fn ring_holds(ring: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Every pour on the board in `drawing`, filled, in the board's order.
pub fn fill_board(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<Fill> {
    fill_board_as(drawing, footprints, &Netlist::new(drawing), None, true)
}

/// [`fill_board`] with the schematic's nets, `netlist`, already worked out,
/// and with `memo`, the last fills, to keep those whose pours nothing has
/// come near since. For working with, not to look at: its edges aren't made
/// smooth ([`smooth`]), which joins nothing and takes time.
pub fn fill_board_with(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    memo: Option<&mut FillMemo>,
) -> Vec<Fill> {
    fill_board_as(drawing, footprints, netlist, memo, false)
}

fn fill_board_as(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    memo: Option<&mut FillMemo>,
    smooth: bool,
) -> Vec<Fill> {
    let Some(page) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return Vec::new();
    };
    if board.zones.is_empty() {
        return Vec::new();
    }
    let copper = BoardCopper::with_netlist(drawing, footprints, None, netlist);
    let limits = NetLimits::new(drawing, netlist, board);
    let priorities: Vec<i32> = board
        .zones
        .iter()
        .zip(&copper.zone_nets)
        .map(|(zone, net)| priority(drawing, netlist, zone, *net))
        .collect();
    fill_zones_with(board, &copper, &limits, &priorities, memo, smooth)
}

/// The pours of `board`, filled with `copper` and `limits`, each with its
/// priority.
pub fn fill_zones(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    priorities: &[i32],
) -> Vec<Fill> {
    fill_zones_with(board, copper, limits, priorities, None, true)
}

/// [`fill_zones`] keeping what it can of `memo`'s last fills.
fn fill_zones_with(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    priorities: &[i32],
    mut memo: Option<&mut FillMemo>,
    smooth: bool,
) -> Vec<Fill> {
    let rounded = crate::corners::for_board(board, copper, limits);
    let copper = rounded.as_ref().map_or(copper, |f| &f.copper);
    let drops = crate::teardrop::for_board(board, copper, limits);
    let nets = copper.net_of_group();
    let mut fills: Vec<Fill> = board
        .zones
        .iter()
        .enumerate()
        .map(|(z, zone)| {
            // Pours on the same layer that fill before this one.
            let above: Vec<&Zone> = board
                .zones
                .iter()
                .enumerate()
                .filter(|(o, other)| {
                    *o != z
                        && other.layer == zone.layer
                        && (priorities[*o], z) > (priorities[z], *o)
                })
                .map(|(_, other)| other)
                .collect();
            let net = copper.zone_nets.get(z).copied().flatten();
            let mut fill = fill::fill_zone(
                board,
                copper,
                &nets,
                limits,
                zone,
                net,
                &above,
                &drops,
                memo.as_deref_mut(),
                smooth,
            );
            fill.priority = priorities[z];
            fill
        })
        .collect();
    dead::take_out_floating(&mut fills, &board.zones, copper, &nets);
    fills
}

/// `contours` (outlines anticlockwise, holes clockwise) grown by `by` and
/// rounded by it, as a pour is ([`rounding`]): pieces, each an outline then its
/// holes.
pub(crate) fn grown(contours: Vec<Vec<Pt>>, by: f64) -> Vec<Vec<Vec<Pt>>> {
    let flat = |c: Vec<Pt>| c.into_iter().map(|p| [p.x, p.y]).collect();
    let shapes = cutout::in_shapes(contours.into_iter().map(flat).collect());
    let boxes = shapes.iter().flatten().map(cutout::bounds);
    let grid = cutout::steady_grid(boxes.map(|b| rounding::wider(b, by)));
    let points = |c: outlines::Contour| c.into_iter().map(|[x, y]| Pt::new(x, y)).collect();
    rounding::grown_back(grid, shapes, by)
        .into_iter()
        .map(|shape| shape.into_iter().map(points).collect())
        .collect()
}

/// A pour's priority: its own, else from its net's kind.
pub fn priority(drawing: &Drawing, netlist: &Netlist, zone: &Zone, net: Option<usize>) -> i32 {
    if let Some(own) = zone.priority {
        return own;
    }
    let base = net
        .and_then(|n| netlist.nets.get(n))
        .map(|net| class_of(drawing, &net.name, guessed_base(drawing, net)).1)
        .unwrap_or_default();
    kind_priority(base)
}

/// Signal above power above ground.
pub fn kind_priority(base: BaseClass) -> i32 {
    match base {
        BaseClass::Ground => 0,
        BaseClass::Power => 1,
        _ => 2,
    }
}

/// The outline a pour fills: its own, else the board's.
pub fn outline_of<'a>(zone: &'a Zone, board: &'a Board) -> &'a [Pt] {
    if zone.outline.len() >= 3 {
        &zone.outline
    } else {
        &board.outline
    }
}
