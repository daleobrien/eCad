//! The topological router's map (the P4 spike): each copper layer's free
//! space triangulated ([`FreeSpace`]), searched for a corridor of triangles
//! from one point to another, changing layer by a via where one fits.
//!
//! The corridor is the route's topology: which side of each obstacle it
//! passes, on which layer. It isn't copper yet; [`crate::band`] pulls it
//! tight into the shortest path that keeps every clearance.

mod guide;
mod search;
mod space;
#[cfg(test)]
mod tests;

pub use guide::{Guide, LayerPaint, Steer};
pub use search::NoWay;
pub(crate) use search::{via_fits, OUTER};
pub(crate) use space::SpaceMemo;
pub use space::{Face, FreeSpace};

use crate::board::CopperLayer;
use crate::geometry::Pt;
use crate::route::{Router, Start};

/// What a via costs, as millimetres of track: enough that a route only
/// changes layer when it saves going a long way round.
pub const VIA_COST: f64 = 3.0;

/// The most triangles a search looks at before giving up.
const SEARCH_LIMIT: usize = 200_000;

/// One route's map of the board: each layer's free space, for a route
/// that started on `start`, `half` its width either side.
pub struct Map {
    pub layers: Vec<FreeSpace>,
    start: Start,
    half: f64,
    via_radius: f64,
    outline: Vec<Pt>,
}

/// A piece of a route on one layer: from where it starts, across the sides
/// of each triangle it passes through (left and right ends, as seen going
/// across), to where it ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    pub layer: CopperLayer,
    pub from: Pt,
    pub to: Pt,
    pub portals: Vec<(Pt, Pt)>,
}

/// A route's topology: its legs, with a via where each meets the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub legs: Vec<Leg>,
}

impl Plan {
    /// Where its vias go.
    pub fn vias(&self) -> Vec<Pt> {
        let n = self.legs.len().saturating_sub(1);
        self.legs[..n].iter().map(|leg| leg.to).collect()
    }
}

impl Map {
    /// The map of the board with `outline` and copper layers `stack`, for a
    /// route started on `start`, `half` its width either side, whose vias
    /// are `via_diameter` across.
    pub fn new(
        router: &Router,
        start: Start,
        half: f64,
        via_diameter: f64,
        outline: &[Pt],
        stack: &[CopperLayer],
    ) -> Self {
        let room = space::Room { start, half };
        // Each layer's free space on a thread of its own.
        let layers = std::thread::scope(|scope| {
            let building: Vec<_> = stack
                .iter()
                .map(|layer| scope.spawn(move || FreeSpace::new(router, room, outline, *layer)))
                .collect();
            building
                .into_iter()
                .map(|b| b.join().expect("building a layer's free space"))
                .collect()
        });
        Self {
            layers,
            start,
            half,
            via_radius: via_diameter / 2.0,
            outline: outline.to_vec(),
        }
    }

    /// The free space on `layer`, if the board has it.
    pub fn layer(&self, layer: CopperLayer) -> Option<&FreeSpace> {
        self.layers.iter().find(|space| space.layer == layer)
    }

    /// Half the width of the route it's for.
    pub fn half(&self) -> f64 {
        self.half
    }

    /// Where it started.
    pub fn start(&self) -> Start {
        self.start
    }
}
