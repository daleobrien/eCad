//! Routes laid by the new router (P4): plain tracks and vias on the board,
//! as other tools and the Gerbers see them, plus a record of each route's
//! topology, so that when its parts move it can be laid again the same way
//! round (a re-flow, [`reflow`]).
//!
//! The record keeps, for each layer the route is on, the obstacles it
//! wraps in order: each a pad, via or track of another net (or a fixed
//! point), with where the bend is from it. Its tracks and vias carry a
//! fingerprint: once any is changed by hand, the route is pinned (it no
//! longer re-flows) and its record is dropped.

mod board;
mod record;
mod reflow;
#[cfg(test)]
mod tests;

pub use board::{reflow_routes, Reflowed};
pub use record::{lay, lay_drawn, lay_points, record_again, Ends, Laying};
pub use reflow::{reflow, Relaid};

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::band::Style;
use crate::board::{Board, CopperLayer, Track, Via};
use crate::geometry::Pt;

/// A pad of a placed footprint: the placement, and the pad's index in its
/// footprint.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PadRef {
    pub placement: Uuid,
    pub pad: usize,
}

/// What a bend is measured from.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Anchor {
    /// A pad's centre.
    Pad { placement: Uuid, pad: usize },
    /// A via's centre.
    Via { id: Uuid },
    /// A track's first corner.
    Track { id: Uuid },
    /// The board's origin: a bend that stays where it is.
    Board,
}

/// A bend round an obstacle: what it's measured from, and how far.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wrap {
    pub around: Anchor,
    pub offset: Pt,
}

/// The route on one layer: the bends it makes, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaidLeg {
    pub layer: CopperLayer,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wraps: Vec<Wrap>,
}

/// A route the new router laid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaidRoute {
    pub id: Uuid,
    pub style: Style,
    pub width: f64,
    /// Where it starts and ends: a pad, when it's on one (it moves with
    /// it), and the point as laid.
    pub from: Pt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_pad: Option<PadRef>,
    pub to: Pt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_pad: Option<PadRef>,
    pub legs: Vec<LaidLeg>,
    /// Its copper on the board, by id: a track for each leg with length,
    /// and a via between each leg and the next.
    pub tracks: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vias: Vec<Uuid>,
    /// Its copper's [`fingerprint`] as laid.
    pub fingerprint: u64,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

/// FNV-1a, which (unlike std's hasher) gives the same number on every
/// build, so fingerprints saved in a file stay true.
struct Fnv(u64);

impl Fnv {
    fn eat(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }

    /// A length or coordinate, to the micron's thousandth.
    fn eat_mm(&mut self, value: f64) {
        self.eat((value * 1e6).round() as i64 as u64);
    }
}

/// A number standing for `tracks` and `vias` as they are: any change to
/// their layers, widths, corners or places changes it.
pub fn fingerprint<'a>(
    tracks: impl IntoIterator<Item = &'a Track>,
    vias: impl IntoIterator<Item = &'a Via>,
) -> u64 {
    let mut hash = Fnv(0xcbf2_9ce4_8422_2325);
    for track in tracks {
        hash.eat(u64::from(track.layer.depth()));
        hash.eat_mm(track.width);
        for p in &track.points {
            hash.eat_mm(p.x);
            hash.eat_mm(p.y);
        }
        hash.eat(u64::MAX);
    }
    for via in vias {
        hash.eat_mm(via.at.x);
        hash.eat_mm(via.at.y);
        hash.eat_mm(via.diameter);
    }
    hash.0
}

impl LaidRoute {
    /// Whether its copper is on `board` just as it was laid.
    pub fn intact(&self, board: &Board) -> bool {
        let tracks: Option<Vec<&Track>> = self
            .tracks
            .iter()
            .map(|id| board.tracks.iter().find(|t| t.id == *id))
            .collect();
        let vias: Option<Vec<&Via>> = self
            .vias
            .iter()
            .map(|id| board.vias.iter().find(|v| v.id == *id))
            .collect();
        match (tracks, vias) {
            (Some(tracks), Some(vias)) => fingerprint(tracks, vias) == self.fingerprint,
            _ => false,
        }
    }
}

impl Board {
    /// The tracks of routes that can still re-flow: tidying leaves them be.
    pub fn routed_tracks(&self) -> HashSet<Uuid> {
        self.routes
            .iter()
            .filter(|route| route.intact(self))
            .flat_map(|route| route.tracks.iter().copied())
            .collect()
    }

    /// Drop the records of routes whose copper was changed by hand: they're
    /// pinned now, plain tracks.
    pub fn forget_pinned_routes(&mut self) {
        let keep: Vec<bool> = self.routes.iter().map(|r| r.intact(self)).collect();
        let mut keep = keep.into_iter();
        self.routes.retain(|_| keep.next().unwrap_or(false));
    }
}
