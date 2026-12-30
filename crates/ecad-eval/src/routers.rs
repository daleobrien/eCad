//! The routers the eval runs, by name, each one call into `ecad-core`
//! (E1 of `docs/evals.md`), and the budget (steps or wall
//! seconds) handed to each through its go-on callback. A new engine or way
//! is a new line here.

use ecad_core::engine::{engines, Demand, RouteEngine, MAZE, TOPOLOGICAL};
use ecad_core::model::Drawing;
use ecad_core::suggest::{
    best_first, breed, candidates_every, improve, lay, lay_best_again, suggest_negotiated,
    suggest_steered, suggestions_with_fewer_turns, thorough, ways_tried, BoardScore, Breed,
    Candidate, CrossTrials, Effort, Improve, Improved, Start, Suggestion, Thorough,
};
use ecad_core::topo::Steer;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::board::Ready;
use crate::judge::copper_hash;
use crate::maps::{designed_on, Maps, Source, Whose};
use crate::result::{rounded, Point};
use crate::system::cpu_seconds;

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
    /// Route, then its ways crossed in pairs and the same nets cleared
    /// (G1 of `docs/breeding_plan.md`): what's laid is Route's; the trials
    /// are in [`Routed::crossing`]. Not in [`ALL`]: run by name.
    CrossTrials,
    /// Route, then Improve from its best way with [`MORE`] times the steps
    /// (G2). Run by name.
    ImproveMore,
    /// [`Router::ImproveMore`], also clearing room for what's open.
    Clear,
    /// Route, then its ways bred, crossed or only changed (G2).
    Breed,
    BreedNone,
    /// The app's Route button, stopping after Combine (G5): Route, then
    /// Improve, then breeding. Its budget is five times `improve`'s.
    Thorough,
    /// The board as its designer routed it (N1 of `docs/neat_plan.md`): what
    /// neatness is set beside. Run by name.
    Designed,
}

/// How many times Route's steps Improve is given after it, so that it
/// runs to twice the CPU `improve` alone takes.
const MORE: u64 = 4;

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
            Self::CrossTrials => "cross-trials",
            Self::ImproveMore => "improve-more",
            Self::Clear => "clear",
            Self::Breed => "breed",
            Self::BreedNone => "breed-none",
            Self::Thorough => "thorough",
            Self::Designed => "designed",
            Self::MazeMap(Source::Perfect, Whose::All) => "maze-perfect",
            Self::MazeMap(Source::Perfect, Whose::Others) => "maze-perfect-others",
            Self::MazeMap(Source::Perfect, Whose::Left) => "maze-perfect-left",
            Self::MazeMap(Source::Hand, Whose::All) => "maze-hand",
            Self::MazeMap(Source::Hand, Whose::Others) => "maze-hand-others",
            Self::MazeMap(Source::Hand, Whose::Left) => "maze-hand-left",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        ALL.into_iter()
            .chain(MAPS)
            .chain([
                Self::CrossTrials,
                Self::ImproveMore,
                Self::Clear,
                Self::Breed,
                Self::BreedNone,
                Self::Thorough,
                Self::Designed,
            ])
            .find(|r| r.name() == name)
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

/// What crossing Route's ways made of a board, and clearing (G1).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crossing {
    /// Connections open in the best way; of those, the ones another way
    /// joins; of those, the ones on a net with too many pads to cross.
    pub open: usize,
    pub joined: usize,
    pub kept: usize,
    /// The best way's quality.
    pub quality: f64,
    pub trials: Vec<Trial>,
}

/// One trial: a connection, another way that joins it, and what was done.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trial {
    pub connection: usize,
    pub way: usize,
    pub nets: usize,
    /// "crossed" or "cleared".
    pub how: String,
    pub engine: String,
    pub open: usize,
    pub broken: usize,
    pub quality: f64,
    pub better: bool,
    pub better_than_both: bool,
    pub routings: usize,
    pub cpu_s: f64,
}

/// `found`, Route's ways on `board`, crossed and cleared with each engine.
fn cross_trials(board: &Ready, found: &[Candidate]) -> Option<Crossing> {
    let ways: Vec<&[Suggestion]> = found.iter().map(|c| &c.suggestions[..]).collect();
    let trials = CrossTrials::new(&board.drawing, &board.footprints, &ways)?;
    let mut out = Crossing {
        open: trials.open,
        joined: trials.joined,
        kept: trials.kept,
        quality: rounded(trials.before().cost().quality, 4),
        trials: Vec::new(),
    };
    for pair in &trials.pairs {
        for engine in engines() {
            for how in ["crossed", "cleared"] {
                let started = cpu_seconds();
                let made = match how {
                    "crossed" => trials.crossed(pair, *engine),
                    _ => trials.cleared(pair, *engine),
                };
                let cpu = started.zip(cpu_seconds()).map_or(0.0, |(a, b)| b - a);
                out.trials.push(Trial {
                    connection: pair.connection,
                    way: pair.way,
                    nets: pair.nets.len(),
                    how: how.to_string(),
                    engine: engine.id().to_string(),
                    open: made.score.open,
                    broken: made.score.broken,
                    quality: rounded(made.score.cost().quality, 4),
                    better: made.better,
                    better_than_both: made.better_than_both,
                    routings: made.routings,
                    cpu_s: rounded(cpu, 4),
                });
            }
        }
    }
    Some(out)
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
    pub crossing: Option<Crossing>,
    /// How unlike each other the boards bred ended
    /// ([`ecad_core::suggest::Population::variety`]).
    pub variety: Option<f64>,
    pub trace: Vec<Point>,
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
    /// The process's CPU seconds to stop at.
    cpu: Option<f64>,
    steps: u64,
    stopped: bool,
}

impl Budget {
    /// Whether to go on: yes for the first `most` asks, until `until`.
    fn go_on(&mut self) -> bool {
        let free = ecad_core::engine::all_remembered() && ecad_core::tuning::current().memory.free;
        self.steps += u64::from(!free);
        let over = |most: f64| cpu_seconds().is_some_and(|now| now >= most);
        if self.steps > self.most
            || self.until.is_some_and(|t| Instant::now() >= t)
            || self.cpu.is_some_and(over)
        {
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

/// `board` improved: from nothing laid (`improve`), or from the best way
/// Route finds.
fn improved(router: Router, board: &Ready, mut budget: Budget) -> Routed {
    let started = cpu_seconds();
    let point = |score: &BoardScore| Point {
        cpu_s: started
            .zip(cpu_seconds())
            .map_or(0.0, |(a, b)| rounded(b - a, 3)),
        open: score.open,
        broken: score.broken,
        length_mm: rounded(score.length, 3),
        vias: score.vias,
    };
    let mut trace = Vec::new();
    let mut drawing = board.drawing.clone();
    let footprints = &board.footprints;
    let most = budget.most.min(route_steps(board));
    let mut steps = 0;
    let mut ways = Vec::new();
    if router == Router::Improve {
        budget.most = most;
    } else if router == Router::Thorough {
        budget.most = Effort::Thorough.steps(most as usize) as u64;
    } else {
        let mut go_on = || budget.go_on();
        let found = candidates_every(
            &drawing,
            footprints,
            &board.wanted,
            engines(),
            None,
            &mut go_on,
            &mut |_| {},
        );
        ways = found;
        if let Some(&best) = best_first(&ways).first() {
            lay(&mut drawing, &ways[best].suggestions);
        }
        steps = budget.steps;
        budget = Budget {
            most: most * MORE,
            // Said by `run --at-cpu`, from when routing began.
            cpu: std::env::var("ECAD_EVAL_CPU_S")
                .ok()
                .and_then(|s| s.parse::<f64>().ok())
                .zip(started)
                .map(|(s, from)| from + s),
            steps: 0,
            stopped: false,
            ..budget
        };
    }
    let ask = Improve {
        drawing: &drawing,
        footprints,
        engines: engines(),
        budget: usize::try_from(budget.most).unwrap_or(usize::MAX),
        finish: false,
        from: None,
        shorten: None,
        clear: router == Router::Clear,
        scope: None,
    };
    let began = started
        .zip(cpu_seconds())
        .map_or(0.0, |(a, b)| rounded(b - a, 3));
    let mut variety = None;
    let mut found = |better: &Improved| trace.push(point(&better.after));
    let out = if matches!(router, Router::Breed | Router::BreedNone) {
        let starts: Vec<Start> = ways
            .iter()
            .map(|w| Start::way(&board.drawing, &w.suggestions))
            .collect();
        let ask = Breed {
            drawing: &board.drawing,
            footprints,
            engines: engines(),
            starts: &starts,
            budget: ask.budget,
            cross: router == Router::Breed,
            from: None,
            scope: None,
        };
        breed(ask, &mut || budget.go_on(), &mut found).map(|bred| {
            variety = Some(rounded(bred.population.variety(), 3));
            bred.improved
        })
    } else if router == Router::Thorough {
        let ask = Thorough {
            drawing: &drawing,
            footprints,
            engines: engines(),
            effort: Effort::Thorough,
            budget: ask.budget,
            from: None,
            scope: None,
        };
        thorough(ask, &mut || budget.go_on(), &mut found, &mut |_| {})
    } else {
        improve(ask, &mut || budget.go_on(), &mut found)
    };
    // What the app shows and keeps.
    let out = out.map(|o| o.tidy(&board.drawing, footprints, None, None));
    // The board it began from, at the time it had it.
    if let Some(out) = &out {
        let start = Point {
            cpu_s: began,
            ..point(&out.before)
        };
        trace.insert(0, start);
    }
    trace.extend(out.as_ref().map(|o| point(&o.after)));
    Routed {
        suggestions: Vec::new(),
        ways: Vec::new(),
        crossing: None,
        variety,
        trace,
        steps: steps + budget.steps,
        stopped: out.as_ref().is_some_and(|o| o.stopped),
        swaps: out.as_ref().map_or(0, |o| o.swaps.len()),
        board: out.map(|o| o.drawing),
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
        cpu: None,
        steps: 0,
        stopped: false,
    };
    let (drawing, footprints, wanted) = (&board.drawing, &board.footprints, &board.wanted[..]);
    if matches!(
        router,
        Router::Improve
            | Router::ImproveMore
            | Router::Clear
            | Router::Breed
            | Router::BreedNone
            | Router::Thorough
    ) {
        return improved(router, board, budget);
    }
    if router == Router::Designed {
        // A board that can't be read is a fault to see, not an empty one.
        let laid = designed_on(board).unwrap_or_else(|e| panic!("no designer's board: {e:#}"));
        return Routed {
            suggestions: Vec::new(),
            board: Some(laid),
            swaps: 0,
            ways: Vec::new(),
            crossing: None,
            variety: None,
            trace: Vec::new(),
            steps: 0,
            stopped: false,
        };
    }
    let mut crossing = None;
    let (suggestions, ways) = match router {
        Router::Route | Router::CrossTrials => {
            let all: Vec<&'static dyn RouteEngine> = engines().to_vec();
            let mut found = candidates_every(
                drawing,
                footprints,
                wanted,
                &all,
                None,
                &mut || budget.go_on(),
                &mut |_| {},
            );
            // Stopped, it hasn't got to its last stage, which the app's
            // Route always does: that has a tenth as many steps again.
            if budget.stopped {
                budget.most += budget.most / 10;
                budget.stopped = false;
                let go_on = &mut || budget.go_on();
                let again = lay_best_again(drawing, footprints, wanted, &all, &found, go_on);
                found.extend(again);
                budget.stopped = true;
            }
            if router == Router::CrossTrials {
                crossing = cross_trials(board, &found);
            }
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
        Router::Improve
        | Router::ImproveMore
        | Router::Clear
        | Router::Breed
        | Router::BreedNone
        | Router::Thorough
        | Router::Designed => {
            unreachable!("returned above")
        }
    };
    // As the app's last pass leaves them.
    let suggestions = suggestions_with_fewer_turns(drawing, footprints, suggestions);
    Routed {
        suggestions,
        board: None,
        swaps: 0,
        ways,
        crossing,
        variety: None,
        trace: Vec::new(),
        steps: budget.steps,
        stopped: budget.stopped,
    }
}
