//! eCad core: the schematic model, geometry, netlist and file formats.
//!
//! This crate is UI-agnostic: it holds everything that does not need a window,
//! so it can be unit-tested and reused by the GPUI app (and, one day, by the
//! board editor). The first slice is the geometry that the rest builds on.

pub mod geometry;

pub use geometry::Pt;

/// Grid pitch in sheet units (one unit is a millimetre).
pub const GRID_PITCH: f64 = 10.0;
