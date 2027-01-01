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
//!
//! After footprints move, [`settle`] lays the routes they carry again.

mod board;
mod record;
mod reflow;
#[cfg(test)]
mod tests;

pub use board::{reflow_all, reflow_routes, settle, LeftWhy, Reflow, Reflowed};
pub(crate) use record::pad_ref;
pub use record::{lay, lay_drawn, lay_points, record_again, Ends, Laying};
pub use reflow::{reflow, Relaid};

pub use crate::laid_route::{fingerprint, Anchor, LaidLeg, LaidRoute, PadRef, Wrap};
