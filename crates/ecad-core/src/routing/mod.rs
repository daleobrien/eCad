//! The fifth layer: routing one connection at a time, by hand or by an engine.
//! It uses [`base`](crate::base), [`data`](crate::data),
//! [`reading`](crate::reading) and [`finish`](crate::finish).
//!
//! Words used in the app, where the module's name doesn't say:
//!
//! - rubber band: [`band`](crate::band); click routing (the Route tool):
//!   [`route`](crate::route); push and shove: [`shove`](crate::shove)
//! - re-flow, laying routes again after a move: [`laid`](crate::laid)
//! - Topological, Maze, PathFinder (`engine/negotiate.rs`) and Best of all
//!   (`engine/best.rs`): [`engine`](crate::engine); the new router's map:
//!   [`topo`](crate::topo)
//! - a net's length made up with meanders: [`tune`](crate::tune)

pub mod band;
pub mod draw_track;
pub mod engine;
pub mod laid;
pub mod request;
pub mod route;
pub mod shove;
pub mod topo;
pub mod tracktidy;
pub mod tune;
