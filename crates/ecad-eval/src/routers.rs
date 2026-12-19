//! The routers the eval runs, by name, each one call into `ecad-core`
//! (E1 of `docs/routing_evals_plan.md`), and the budget (steps or wall
//! seconds) handed to each through its go-on callback. A new engine or way
//! is a new line here.

use ecad_core::engine::{engines, RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::suggest::{
    best_first, candidates_every, suggest_negotiated, suggest_steered, Suggestion,
};
use ecad_core::topo::Steer;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::board::Ready;
use crate::judge::copper_hash;

/// A router the eval runs.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Router {
    /// `candidates_every` with every engine, no push, the best kept: the
    /// Route button, exactly.
    Route,
    /// `suggest_steered` with the topological engine: one way, the
    /// cheapest.
    SuggestTopo,
    /// `suggest_steered` with Maze, the grid engine.
    SuggestMaze,
    /// `suggest_negotiated`: negotiated congestion alone.
    Pathfinder,
}

/// Every router, in the order a run takes them.
pub const ALL: [Router; 4] = [
    Router::Route,
    Router::SuggestTopo,
    Router::SuggestMaze,
    Router::Pathfinder,
];

impl Router {
    pub fn name(self) -> &'static str {
        match self {
            Self::Route => "route",
            Self::SuggestTopo => "suggest-topo",
            Self::SuggestMaze => "suggest-maze",
            Self::Pathfinder => "pathfinder",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        ALL.into_iter().find(|r| r.name() == name)
    }
}

/// One way a router tried (Route tries several), as the result line
/// lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub name: String,
    pub routed: usize,
    pub clashes: usize,
    /// A hash of the way's copper, so `--repeat` checks every way, not
    /// only the one kept.
    #[serde(default)]
    pub copper: String,
}

/// What a router made of a board.
pub struct Routed {
    /// The suggestions to lay (those that found a way are laid).
    pub suggestions: Vec<Suggestion>,
    pub ways: Vec<Way>,
    /// How many times it asked whether to go on.
    pub steps: u64,
    /// Whether the budget stopped it.
    pub stopped: bool,
}

/// Counts a router's asks to go on, and says stop after `most` of them
/// or once `until` has passed.
struct Budget {
    most: u64,
    until: Option<Instant>,
    steps: u64,
    stopped: bool,
}

impl Budget {
    /// Whether to go on: yes for the first `most` asks, until `until`.
    fn go_on(&mut self) -> bool {
        self.steps += 1;
        if self.steps > self.most || self.until.is_some_and(|t| Instant::now() >= t) {
            self.stopped = true;
        }
        !self.stopped
    }
}

/// Route `board`'s wanted connections with `router`, stopping it at
/// `budget`: after so many asks to go on, or so many seconds.
pub fn route(router: Router, board: &Ready, budget: &crate::result::Budget) -> Routed {
    let mut budget = Budget {
        most: budget.steps.unwrap_or(u64::MAX),
        until: budget
            .seconds
            .map(|s| Instant::now() + Duration::from_secs_f64(s)),
        steps: 0,
        stopped: false,
    };
    let (drawing, footprints, wanted) = (&board.drawing, &board.footprints, &board.wanted[..]);
    let (suggestions, ways) = match router {
        Router::Route => {
            let all: Vec<&'static dyn RouteEngine> = engines().to_vec();
            let found = candidates_every(
                drawing,
                footprints,
                wanted,
                &all,
                None,
                &mut || budget.go_on(),
                &mut |_| {},
            );
            let ways = found
                .iter()
                .map(|c| Way {
                    name: c.name.clone(),
                    routed: c.routed,
                    clashes: c.clashes,
                    copper: copper_hash(&c.suggestions),
                })
                .collect();
            let best = best_first(&found)
                .first()
                .map(|&i| found[i].suggestions.clone())
                .unwrap_or_default();
            (best, ways)
        }
        Router::SuggestTopo | Router::SuggestMaze => {
            let engine: &'static dyn RouteEngine = if router == Router::SuggestTopo {
                &TOPOLOGICAL
            } else {
                &MAZE
            };
            let mut out = Vec::new();
            suggest_steered(
                drawing,
                footprints,
                wanted,
                Steer::default().with_engine(Some(engine)),
                &mut |s| {
                    out.push(s);
                    budget.go_on()
                },
            );
            (out, Vec::new())
        }
        Router::Pathfinder => {
            // Stopped part way, PathFinder hands back nothing.
            let found =
                suggest_negotiated(drawing, footprints, wanted, None, &mut || budget.go_on());
            (found.map(|n| n.suggestions).unwrap_or_default(), Vec::new())
        }
    };
    Routed {
        suggestions,
        ways,
        steps: budget.steps,
        stopped: budget.stopped,
    }
}
