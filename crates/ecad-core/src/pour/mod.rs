//! Copper pours, always right: each pour fills its outline (the board's,
//! when it has none of its own) on its layer, less every other net's copper
//! grown by the gap between the nets, less a strip along the board's edge
//! and room round higher-priority pours, with thermal spokes joining its
//! own net's pads, and with islands (fill that reaches none of its net)
//! taken out unless kept.
//!
//! Pours fill in priority order: a pour's own, else by its net's kind,
//! signal above power above ground, so a ground pour fills round the
//! others. Filling is plain data in, plain data out, so the app can run it
//! away from the screen ([`fill_board`]).

mod fill;
pub(crate) mod outlines;
pub mod stitch;
#[cfg(test)]
mod tests;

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
    let contours: Vec<outlines::Contour> = piece
        .iter()
        .map(|c| c.iter().map(|q| [q.x, q.y]).collect())
        .collect();
    outlines::shape_contains(&contours, p)
}

/// Every pour on the board in `drawing`, filled, in the board's order.
pub fn fill_board(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<Fill> {
    let Some(page) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return Vec::new();
    };
    if board.zones.is_empty() {
        return Vec::new();
    }
    let copper = BoardCopper::new(drawing, footprints);
    let netlist = Netlist::new(drawing);
    let limits = NetLimits::new(drawing, &netlist, board);
    let priorities: Vec<i32> = board
        .zones
        .iter()
        .zip(&copper.zone_nets)
        .map(|(zone, net)| priority(drawing, &netlist, zone, *net))
        .collect();
    fill_zones(board, &copper, &limits, &priorities)
}

/// The pours of `board`, filled with `copper` and `limits`, each with its
/// priority.
pub fn fill_zones(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    priorities: &[i32],
) -> Vec<Fill> {
    let drops = crate::teardrop::for_board(board, copper, limits);
    board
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
            let mut fill = fill::fill_zone(board, copper, limits, zone, net, &above, &drops);
            fill.priority = priorities[z];
            fill
        })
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
