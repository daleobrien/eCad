//! Threading (R3): turning a polyline into a corridor on the map, so an
//! engine that finds a way its own manner can still hand back a [`Plan`]
//! for `lay` and re-flow to understand.

use super::Job;
use crate::geometry::Pt;
use crate::topo::{Guide, Map, NoWay, Plan, Steer};

/// Default slack: how far from the line costs nothing more, millimetres.
pub const THREAD_SLACK: f64 = 0.05;

/// The corridor on `map` that follows `line` (board millimetres), from
/// `from` to `to` (each a point and its layers as a bitmask), found by the
/// topological search held within `slack` of the line; or why there's none.
///
/// The guide's cost is capped, so where the line is blocked the search can
/// leave it: the result is always a legal corridor, not always the line.
pub fn thread(
    job: &Job,
    map: &Map,
    line: &[Pt],
    from: (Pt, u32),
    to: (Pt, u32),
    slack: f64,
) -> Result<Plan, NoWay> {
    let guide = Guide::new(line.to_vec(), slack);
    map.search_along(job.router, from, to, Steer::guided(&guide))
}
