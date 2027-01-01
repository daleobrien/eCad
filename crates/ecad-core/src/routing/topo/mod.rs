//! The topological router's map (the P4 spike): each copper layer's free
//! space triangulated ([`FreeSpace`]), searched for a corridor of triangles
//! from one point to another, changing layer by a via where one fits.
//!
//! The corridor is the route's topology: which side of each obstacle it
//! passes, on which layer. It isn't copper yet; [`crate::band`] pulls it
//! tight into the shortest path that keeps every clearance.

mod guide;
mod mesh;
mod search;
mod space;
#[cfg(test)]
mod tests;

pub use guide::{Guide, LayerPaint, Steer};
pub use search::NoWay;
pub(crate) use search::{via_fits, OUTER};
pub use space::{Face, FreeSpace};

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::board_shape::BoardShape;
use crate::geometry::Pt;
use crate::route::{Router, Start};
use crate::threads::Team;

/// One route's map of the board: each layer's free space, for a route
/// that started on `start`, `half` its width either side. A layer's is
/// worked out when it's first needed ([`Map::when_needed`]): most routes
/// use one or two, and it's most of the work of laying one.
pub struct Map {
    layers: Vec<(CopperLayer, OnceLock<FreeSpace>)>,
    start: Start,
    half: f64,
    via_radius: f64,
    outline: BoardShape,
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
    /// are `via_diameter` across. Every layer's free space is worked out.
    pub fn new(
        router: &Router,
        start: Start,
        half: f64,
        via_diameter: f64,
        outline: &BoardShape,
        stack: &[CopperLayer],
    ) -> Self {
        let map = Self::when_needed(start, half, via_diameter, outline, stack);
        map.work_out(router, u32::MAX);
        map
    }

    /// [`Map::new`], each layer worked out by the first search that needs
    /// it, round the copper of the router that search is given: always the
    /// same one.
    pub(crate) fn when_needed(
        start: Start,
        half: f64,
        via_diameter: f64,
        outline: &BoardShape,
        stack: &[CopperLayer],
    ) -> Self {
        Self {
            layers: stack.iter().map(|l| (*l, OnceLock::new())).collect(),
            start,
            half,
            via_radius: via_diameter / 2.0,
            outline: outline.clone(),
        }
    }

    /// Works out the free space of those of `layers` (a bitmask) that
    /// aren't yet, each on a thread of its own if there are the threads.
    pub(crate) fn work_out(&self, router: &Router, layers: u32) {
        let left: Vec<_> = self
            .layers
            .iter()
            .filter(|(layer, space)| layers & layer_bit(*layer) != 0 && space.get().is_none())
            .collect();
        let next = AtomicUsize::new(0);
        let take_layers = || {
            while let Some((layer, space)) = left.get(next.fetch_add(1, Ordering::Relaxed)) {
                space.get_or_init(|| self.space(router, *layer));
            }
        };
        Team::gather(left.len().saturating_sub(1)).run(&take_layers, take_layers);
    }

    fn space(&self, router: &Router, layer: CopperLayer) -> FreeSpace {
        let room = space::Room {
            start: self.start,
            half: self.half,
        };
        FreeSpace::new(router, room, &self.outline, layer)
    }

    /// The free space on `layer`, if the board has it and it's worked out.
    pub fn layer(&self, layer: CopperLayer) -> Option<&FreeSpace> {
        let (_, space) = self.layers.iter().find(|(l, _)| *l == layer)?;
        space.get()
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
