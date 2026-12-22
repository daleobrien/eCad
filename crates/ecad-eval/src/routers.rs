//! The routers the eval runs, by name, each one call into `ecad-core`
//! (E1 of `docs/evals.md`), and the budget (steps or wall
//! seconds) handed to each through its go-on callback. A new engine or way
//! is a new line here.

use ecad_core::engine::{engines, Demand, RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::model::Drawing;
use ecad_core::suggest::{
    best_first, candidates_every, improve, suggest_negotiated, suggest_steered, ways_tried,
    Improve, Suggestion,
};
use ecad_core::topo::Steer;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::board::Ready;
use crate::judge::copper_hash;
use crate::maps::{Maps, Source, Whose};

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
    /// `improve`: pins swapped and routes laid again, kept when the whole
    /// board scores better, for no more steps than Route takes to finish
    /// (see [`route_steps`]).
    Improve,
    /// [`Router::SuggestMaze`] given a map of where copper will be wanted
    /// (D1 of `docs/demand_map_plan.md`). Not in [`ALL`]: run by name.
    MazeMap(Source, Whose),
}

/// Every map Maze is tried with.
pub const MAPS: [Router; 6] = [
    Router::MazeMap(Source::Perfect, Whose::All),
    Router::MazeMap(Source::Perfect, Whose::Others),
    Router::MazeMap(Source::Perfect, Whose::Left),
    Router::MazeMap(Source::Hand, Whose::All),
    Router::MazeMap(Source::Hand, Whose::Others),
    Router::MazeMap(Source::Hand, Whose::Left),
];

/// Every router, in the order a run takes them.
pub const ALL: [Router; 5] = [
    Router::Route,
    Router::SuggestTopo,
    Router::SuggestMaze,
    Router::Pathfinder,
    Router::Improve,
];

impl Router {
    pub fn name(self) -> &'static str {
        match self {
            Self::Route => "route",
            Self::SuggestTopo => "suggest-topo",
            Self::SuggestMaze => "suggest-maze",
            Self::Pathfinder => "pathfinder",
            Self::Improve => "improve",
            Self::MazeMap(Source::Perfect, Whose::All) => "maze-perfect",
            Self::MazeMap(Source::Perfect, Whose::Others) => "maze-perfect-others",
            Self::MazeMap(Source::Perfect, Whose::Left) => "maze-perfect-left",
            Self::MazeMap(Source::Hand, Whose::All) => "maze-hand",
            Self::MazeMap(Source::Hand, Whose::Others) => "maze-hand-others",
            Self::MazeMap(Source::Hand, Whose::Left) => "maze-hand-left",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        ALL.into_iter().chain(MAPS).find(|r| r.name() == name)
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
    /// The board as it left it, from a router that changes more than its
    /// copper (Improve swaps pins); there are no suggestions then.
    pub board: Option<Drawing>,
    /// How many pin and gate swaps it made.
    pub swaps: usize,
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

/// The steps [`Router::Route`] takes to finish `board`: each way it tries
/// counts every connection once. A board's budget is only a most, and Route
/// ends well under it on all but the largest, so Improve is held to this
/// too: what it gains is then from what it does, not from doing more.
pub fn route_steps(board: &Ready) -> u64 {
    let page = board.drawing.board_page_index();
    let ways = page
        .and_then(|page| board.drawing.pages[page].board.as_ref())
        .map_or(0, |b| ways_tried(b, engines(), true));
    (ways * board.wanted.len()) as u64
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
    if router == Router::Improve {
        budget.most = budget.most.min(route_steps(board));
        let ask = Improve {
            drawing,
            footprints,
            engines: engines(),
            budget: usize::try_from(budget.most).unwrap_or(usize::MAX),
            finish: false,
            from: None,
            shorten: None,
        };
        let out = improve(ask, &mut || budget.go_on(), &mut |_| {});
        return Routed {
            suggestions: Vec::new(),
            ways: Vec::new(),
            steps: budget.steps,
            stopped: out.as_ref().is_some_and(|o| o.stopped),
            swaps: out.as_ref().map_or(0, |o| o.swaps.len()),
            board: out.map(|o| o.drawing),
        };
    }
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
        Router::SuggestTopo | Router::SuggestMaze | Router::MazeMap(..) => {
            let engine: &'static dyn RouteEngine = if router == Router::SuggestTopo {
                &TOPOLOGICAL
            } else {
                &MAZE
            };
            // A map that can't be made is a fault to see, not a plain run.
            let maps = match router {
                Router::MazeMap(source, whose) => Maps::new(board, source, whose)
                    .unwrap_or_else(|e| panic!("no {} map: {e:#}", router.name())),
                _ => None,
            };
            let demand = maps.as_ref().map(|m| m as &dyn Demand);
            let mut out = Vec::new();
            suggest_steered(
                drawing,
                footprints,
                wanted,
                Steer::default()
                    .with_engine(Some(engine))
                    .with_demand(demand),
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
        Router::Improve => unreachable!("returned above"),
    };
    Routed {
        suggestions,
        board: None,
        swaps: 0,
        ways,
        steps: budget.steps,
        stopped: budget.stopped,
    }
}
