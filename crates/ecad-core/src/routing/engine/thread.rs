//! Threading (R3): turning a polyline into a corridor on the map, so an
//! engine that finds a way its own manner can still hand back a [`Plan`]
//! for `lay` and re-flow to understand.

use super::Job;
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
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
    let guide = Guide::exact(line.to_vec(), slack);
    map.search_along(job.router, from, to, Steer::guided(&guide))
}

/// One layer's piece of a found way: a polyline on `layer` from where it
/// starts (an end or a via) to where it stops (a via or an end).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub layer: CopperLayer,
    pub line: Vec<Pt>,
}

/// The corridor on `map` that follows `runs`, one leg per run, joined by
/// a via where one run ends and the next starts; each leg held within
/// `slack` of its run, on its run's layer. Or why there's none.
pub fn thread_layers(job: &Job, map: &Map, runs: &[Run], slack: f64) -> Result<Plan, NoWay> {
    let nothing = || NoWay {
        reason: "Nothing to thread".into(),
        near: None,
    };
    if runs.is_empty() {
        return Err(nothing());
    }
    // Every layer it runs on at once.
    map.work_out(
        job.router,
        runs.iter().fold(0, |on, run| on | layer_bit(run.layer)),
    );
    let mut legs = Vec::new();
    for run in runs {
        let (Some(&first), Some(&last)) = (run.line.first(), run.line.last()) else {
            return Err(nothing());
        };
        if run.line.len() < 2 {
            return Err(nothing());
        }
        let guide = Guide::exact(run.line.clone(), slack);
        legs.push(map.search_on_along(
            job.router,
            first,
            last,
            run.layer,
            Steer::guided(&guide),
        )?);
    }
    Ok(Plan { legs })
}
