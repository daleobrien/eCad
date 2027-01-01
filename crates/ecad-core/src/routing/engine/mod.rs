//! Routing engines (R1 to R5): ways of routing a connection on the board, named
//! so the app can pick one. Every board tool reaches the chosen engine
//! through [`route_along`], carried on its
//! [`Steer`](crate::topo::Steer).

mod along;
mod best;
pub mod cost;
mod demand;
mod maze;
mod memory;
pub(crate) mod neck;
mod negotiate;
mod order;
mod overlap;
mod reach;
mod share;
pub(crate) mod small_via;
mod stage;
#[cfg(test)]
mod tests;
mod thread;
mod topo;

pub use along::{route_along, route_with};
pub use best::{laying_cost, Best, BEST};
pub use demand::{Demand, DemandMap};
pub(crate) use maze::{
    blocked_for, board_pitch, find_path, lay_runs, no_vias, runs_of, Steps, Toll, Window, NO_WAY,
};
pub use maze::{MazeFinder, MAZE};
pub use memory::all_remembered;
pub use negotiate::{negotiate, threads, Ask, Fight, Going, Needed, Rounds, Settled};
pub use order::{sequencers, BottomFirst, LongestFirst, ShortestFirst};
pub(crate) use stage::Ready;
pub use stage::{Finder, Sequencer, Shaper, Staged};
pub use thread::{thread, thread_layers, Run, THREAD_SLACK};
pub use topo::{BandShaper, TopoFinder, TOPOLOGICAL};

use std::fmt::Debug;

use crate::band::Style;
use crate::laid::Laying;
use crate::request::{Request, Setup, Why};
use crate::route::Router;
use crate::topo::Steer;

/// What an engine routes with: the board's copper and rules, its setup,
/// and the style each net's tracks are laid in.
pub struct Job<'a> {
    pub router: &'a Router,
    pub setup: &'a Setup,
    pub style_of: &'a (dyn Fn(usize) -> Style + Sync),
}

/// A way of routing, one connection at a time.
pub trait RouteEngine: Sync + Send + Debug {
    /// Stable id, kebab-case: "topo". Kept in settings, never in files.
    fn id(&self) -> &'static str;
    /// Shown in the chooser: "Topological".
    fn name(&self) -> &'static str;
    /// One line for the tooltip.
    fn about(&self) -> &'static str;
    /// What it honours. A tool whose need isn't met uses the default
    /// engine instead.
    fn can(&self) -> Can {
        Can::default()
    }
    /// The route `request` asks for, or why there's none.
    fn route(&self, job: &Job, request: Request, steer: Steer<'_>) -> Result<Laying, Why>;
    /// How it finds a way, for the Route tool's ghost to show; none for an
    /// engine not built from stages.
    fn finder(&self) -> Option<&'static dyn Finder> {
        None
    }
}

/// What an engine honours.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// It keeps to a guide and a painted layer (Sketch, Paint, Nudge).
    pub steer: bool,
    /// It changes layer with vias.
    pub vias: bool,
}

/// Every engine, in chooser order; the first is the default.
static ENGINES: [&dyn RouteEngine; 2] = [&TOPOLOGICAL, &MAZE];

/// Every engine, in chooser order; the first is the default.
pub fn engines() -> &'static [&'static dyn RouteEngine] {
    &ENGINES
}

/// What the Engine row offers: Best of all (each connection routed by every
/// engine, the cheapest kept), then every engine.
static CHOICES: [&dyn RouteEngine; 3] = [&BEST, &TOPOLOGICAL, &MAZE];

/// What the Engine row offers, in order: Best of all, then every engine.
pub fn choices() -> &'static [&'static dyn RouteEngine] {
    &CHOICES
}

/// The choice with id `id` (an engine, or Best of all), or the default
/// engine for one not known.
pub fn by_id(id: &str) -> &'static dyn RouteEngine {
    choices()
        .iter()
        .copied()
        .find(|engine| engine.id() == id)
        .unwrap_or_else(default_engine)
}

/// The engine used when none is named.
pub fn default_engine() -> &'static dyn RouteEngine {
    ENGINES[0]
}

/// `engine` for a tool that steers its routes (Sketch, Paint, Nudge, and a
/// pair's partner following its first track): the engine itself if it can
/// be steered, else the default engine.
pub fn steerable(engine: &'static dyn RouteEngine) -> &'static dyn RouteEngine {
    if engine.can().steer {
        engine
    } else {
        default_engine()
    }
}
