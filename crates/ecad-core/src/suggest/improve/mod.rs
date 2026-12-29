//! Improve: swapping pins and laying routes again, over and over, keeping
//! what makes the whole board score better. Swaps alone are judged by the
//! ratsnest ([`crate::swaps::suggest`]); here each is judged by what
//! routing makes of it.
//!
//! It begins by routing what's open, with each engine from the board given
//! and then again from the best of those. Then each round tries its moves
//! ([`moves`]: a swap, two swaps, a poor route given the right of way, or a
//! track between pads that share a way into their pour taken up)
//! on a copy of the board, routing again only what the move took up, with
//! the first engine and then the others. Whenever it routes, a route that
//! breaks a rule is taken up again, so a board isn't lost for one clash.
//! The first try that scores better
//! ([`whole`]) is taken and the next round starts from it. When a whole
//! round finds none, it steps to the best try only slightly worse, one it
//! hasn't been at before, to get past the dip; after a few such steps
//! with no new best it ends. The best board seen is what it gives back,
//! never worse than the one it was given. The tries after the one being
//! judged are made meanwhile on the other threads ([`ahead`]), which changes
//! only how long it takes.
//!
//! Only copper the router laid is taken up ([`LaidRoute::intact`]): tracks
//! drawn or changed by hand stay, and a swap that would need them gone
//! isn't tried. So do routes of nets with a pair, a length limit or a
//! shortest length. Parts never move. Nothing is random, so a run repeats
//! exactly.
//!
//! **Breeding** ([`population`]) keeps many boards rather than one, and
//! crosses them ([`breed`](mod@breed)). **Thorough** ([`thorough`](mod@thorough))
//! is all of it in turn: Route, this search, then breeding. A [`Scope`]
//! holds any of them to some connections and routes, or to pins as they are.
//!
//! **Shorten** ([`shorten`]) is the same without the swaps: only laying
//! routes again, to save length, vias and bends.
//!
//! What a run hands over is tidied ([`Improved::tidy`]): copper it can do
//! without goes ([`spare`]), then needless turns ([`turns`]), and what's left is
//! laid more neatly where that costs nothing ([`neaten`]). Asked for, routes are
//! laid again in bundles too, for a little more length
//! ([`Improved::in_bundles`]).
//!
//! [`LaidRoute::intact`]: crate::laid::LaidRoute::intact

mod ahead;
mod breed;
mod moves;
mod neaten;
mod play;
mod population;
mod scope;
mod shorten;
mod spare;
mod swap_all;
#[cfg(test)]
mod tests;
mod thorough;
mod turns;
mod whole;
mod worth;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use uuid::Uuid;

use super::breaks::CLEARINGS;
use super::crew::Crew;
use super::{candidates_every, lay, ways_tried};
use crate::board_copper::BoardCopper;
use crate::connections::{Connections, End};
use crate::engine::{threads, RouteEngine};
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::swaps::Swap;
use crate::trim::clear_tracks_and_vias;
use crate::tuning;

use ahead::{with_makers, Job, Line, Maker, Stage, AHEAD};
use moves::Move;
use whole::Whole;

pub use breed::{CrossOutcome, CrossPair, CrossTrials};
pub use play::{free_play, slid_at_random, FreePlay};
pub use population::{breed, Bred, Breed, Population, Start};
pub use scope::Scope;
pub use shorten::{shorten_steps, Shorten};
pub use swap_all::{swap_all, SwapDoing, SwapStage, SwappedAll};
pub use thorough::{thorough, Doing, Effort, Progress, Thorough};
pub use turns::{laid_in_bundles, laid_neatly, suggestions_with_fewer_turns};
pub(in crate::suggest) use turns::{new_with_fewer_turns, way_with_fewer_turns};
pub use whole::BoardScore;
pub(super) use whole::{kept_nets, loose};
pub use worth::{SwapsJudged, Worthy};

/// The least a quality must drop to count as better: less is rounding.
const LEAST_GAIN: f64 = 5e-4;

/// What to improve, and how hard to try.
#[derive(Clone, Copy)]
pub struct Improve<'a> {
    pub drawing: &'a Drawing,
    pub footprints: &'a HashMap<String, Footprint>,
    /// Each move is tried with the first; the others only when no move
    /// with it helps.
    pub engines: &'a [&'static dyn RouteEngine],
    /// About the most connections routed in the search (the last try
    /// finishes).
    pub budget: usize,
    /// Whether to end by routing the best board's routes all afresh, every
    /// engine every way ([`candidates_every`]), kept if that's better
    /// still. It isn't counted in `budget`.
    pub finish: bool,
    /// The best board of an earlier run on the same `drawing`, to carry on
    /// from; what it routed counts in `budget`.
    pub from: Option<&'a Improved>,
    /// Only lay routes again, to shorten them: no swaps, and nothing open
    /// is routed. `finish` isn't looked at.
    pub shorten: Option<&'a Shorten>,
    /// Whether to also try taking up the routes round a connection that's
    /// open (G2 of `docs/breeding_plan.md`; only the eval does).
    pub clear: bool,
    /// What it may do; `None` for the whole board. With `shorten`, whose
    /// `only` says it, it isn't looked at.
    pub scope: Option<&'a Scope>,
}

/// What [`improve`] made of a board.
#[derive(Clone, Debug)]
pub struct Improved {
    /// The best board: its swaps made and noted for review, its routes laid.
    pub drawing: Drawing,
    /// The swaps made, in order.
    pub swaps: Vec<Swap>,
    /// What led to it, in order, in words: "U1 6↔23", "Reroute U1.4 to R2.1".
    pub steps: Vec<String>,
    /// How the board scored as given, and as it is now.
    pub before: BoardScore,
    pub after: BoardScore,
    /// Connections routed, and boards tried.
    pub routings: usize,
    pub tries: usize,
    /// Whether it was stopped, by `go_on` or its budget, with moves left.
    pub stopped: bool,
}

impl Improved {
    /// Whether the board is better than the one given.
    pub fn better(&self) -> bool {
        beats(&self.after, &self.before)
    }
}

/// Whether `a` is better than `b` by more than rounding.
fn beats(a: &BoardScore, b: &BoardScore) -> bool {
    let (a, b) = (a.cost(), b.cost());
    (a.clashes, a.unrouted) < (b.clashes, b.unrouted)
        || ((a.clashes, a.unrouted) == (b.clashes, b.unrouted)
            && a.quality < b.quality - LEAST_GAIN)
}

/// The steps [`improve`] gets unless told: those Route takes to route all of
/// the board in `drawing` afresh, counting a step for each connection each
/// way. 0 without a board, or with nothing on it to join.
pub fn improve_steps(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    engines: &[&'static dyn RouteEngine],
) -> usize {
    let Some(board) = whole::board_of(drawing) else {
        return 0;
    };
    let mut bare = drawing.clone();
    clear_tracks_and_vias(&mut bare);
    let connections = BoardCopper::new(&bare, footprints).unrouted().len();
    connections * ways_tried(board, engines, true)
}

/// [`improve_steps`] for a run held to `scope`: only what it may take up
/// and route is counted. 0 when that's nothing.
pub fn scope_steps(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    engines: &[&'static dyn RouteEngine],
    scope: &Scope,
) -> usize {
    let whole = Whole::scoped(drawing, footprints, Some(scope));
    let (Some(whole), Some(board)) = (whole, whole::board_of(drawing)) else {
        return 0;
    };
    let mut bare = drawing.clone();
    moves::remove(&mut bare, &whole.look(drawing).loose);
    whole.open(&bare).len() * ways_tried(board, engines, true)
}

/// The board in `ask` improved (see the module notes); `None` without a
/// board. `go_on` is called after each connection routed and stops the
/// work when it says no, the best so far kept; `found` hears of each new
/// best board.
pub fn improve(
    ask: Improve<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
) -> Option<Improved> {
    improve_on(threads(), ask, go_on, found)
}

/// [`improve`], its tries made on at most `threads`.
fn improve_on(
    threads: usize,
    ask: Improve<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
) -> Option<Improved> {
    let scope = ask.scope.filter(|_| ask.shorten.is_none());
    let mut whole = Whole::scoped(ask.drawing, ask.footprints, scope)?;
    if let Some(only) = ask.shorten.and_then(|s| s.only.as_ref()) {
        whole.keep_to(ask.drawing, only);
    }
    let start = match ask.from {
        Some(from) => Try::new(
            &whole,
            from.drawing.clone(),
            from.swaps.clone(),
            from.steps.clone(),
        ),
        None => Try::new(&whole, ask.drawing.clone(), Vec::new(), Vec::new()),
    };
    let mut search = Search {
        ask,
        threads,
        whole,
        before: ask.from.map_or(start.score, |from| from.before),
        routings: ask.from.map_or(0, |from| from.routings),
        tries: ask.from.map_or(0, |from| from.tries),
        go_on,
        found,
    };
    let (mut best, mut stopped) = match ask.shorten {
        Some(_) => search.shorten(start),
        None => search.run(start),
    };
    if ask.finish && ask.shorten.is_none() && !(stopped && search.routings < ask.budget) {
        match search.afresh(&best) {
            Ok(Some(better)) => {
                best = better;
                search.tell(&best);
            }
            Ok(None) => {}
            Err(Stopped) => stopped = true,
        }
    }
    let mut out = search.improved(&best);
    out.stopped = stopped;
    Some(out)
}

/// The work was stopped by `go_on`.
struct Stopped;

/// A board tried.
#[derive(Clone)]
struct Try {
    drawing: Drawing,
    score: BoardScore,
    /// Names the board: its copper and its pads' nets.
    mark: u64,
    swaps: Vec<Swap>,
    steps: Vec<String>,
    /// Its connections still open, as pairs of pads.
    open: Vec<(End, End)>,
    /// The copper a move may take up.
    loose: HashSet<Uuid>,
    copper: Arc<BoardCopper>,
    /// For each rule broken, the tracks and vias that break it.
    breaks: Vec<Vec<Uuid>>,
    /// The copper that joins pads sharing a way into their pour.
    sharing: HashSet<Uuid>,
}

impl Try {
    fn new(whole: &Whole, drawing: Drawing, swaps: Vec<Swap>, steps: Vec<String>) -> Self {
        let seen = whole.look(&drawing);
        Self {
            score: seen.score,
            mark: seen.mark,
            loose: seen.loose,
            open: seen.open,
            copper: seen.copper,
            breaks: seen.breaks,
            sharing: seen.sharing,
            drawing,
            swaps,
            steps,
        }
    }
}

/// `next` without the routes that break a rule, while it breaks more than
/// `had`, what the board given did: rules come before connections open, so
/// a board all but routed would lose to an empty one for a single clash.
fn cleared(whole: &Whole, had: usize, mut next: Try) -> Try {
    // Taking one up can show another (a pour filling in, say).
    for _ in 0..CLEARINGS {
        if next.score.broken <= had {
            break;
        }
        let up = moves::at_fault(&next);
        if up.is_empty() {
            break;
        }
        moves::remove(&mut next.drawing, &up);
        next = Try::new(whole, next.drawing, next.swaps, next.steps);
    }
    next
}

struct Search<'a, 'b> {
    ask: Improve<'a>,
    /// The most to make tries on at once.
    threads: usize,
    whole: Whole<'a>,
    before: BoardScore,
    routings: usize,
    tries: usize,
    go_on: &'b mut dyn FnMut() -> bool,
    found: &'b mut dyn FnMut(&Improved),
}

impl Search<'_, '_> {
    /// The best board found from `start`, and whether moves were left. Tries
    /// are made ahead on the threads there are ([`ahead`]).
    fn run(&mut self, start: Try) -> (Try, bool) {
        let threads = self.threads.min(AHEAD);
        let (best, left) = with_makers(threads, self.ask, self.before.broken, |crew| {
            self.run_with(crew, Arc::new(start))
        });
        (Arc::unwrap_or_clone(best), left)
    }

    fn run_with(&mut self, crew: &Crew<Stage>, start: Arc<Try>) -> (Arc<Try>, bool) {
        let limits = &tuning::current().improve;
        let ahead = self.threads.min(AHEAD);
        let mut best = start.clone();
        // What's open first, with nothing taken up: by each engine from
        // the board given, then what the best left by each again.
        for from_best in [false, true] {
            let mut engines = self.ask.engines;
            while !engines.is_empty() {
                let now = if from_best { &best } else { &start }.clone();
                if now.open.is_empty() {
                    break;
                }
                let jobs = engines.iter().map(|&engine| Job {
                    now: now.clone(),
                    m: None,
                    engine,
                });
                let mut line = Line::new(crew, ahead, jobs);
                while let Some(next) = self.next(&mut line) {
                    engines = &engines[1..];
                    let next = match next {
                        Ok(Some(next)) => next,
                        Ok(None) => continue,
                        Err(Stopped) => return (best, true),
                    };
                    if beats(&next.score, &best.score) {
                        best = Arc::new(next);
                        self.tell(&best);
                        if from_best {
                            // The engines left go on from this one.
                            break;
                        }
                    }
                }
            }
        }
        let mut now = best.clone();
        let mut seen: HashSet<u64> = HashSet::from([now.mark]);
        // How often each move has failed: those that have go last.
        let mut failed: HashMap<String, usize> = HashMap::new();
        let mut sidesteps = 0;
        'round: loop {
            let mut moves = moves::of(&now, &self.whole, self.ask.clear);
            moves.sort_by_key(|m| failed.get(&m.key).copied().unwrap_or(0));
            let moves: Vec<Arc<Move>> = moves.into_iter().map(Arc::new).collect();
            let engines = self.ask.engines.iter();
            let tries = engines.flat_map(|engine| moves.iter().map(move |m| (*engine, m)));
            let jobs = tries.clone().map(|(engine, m)| Job {
                now: now.clone(),
                m: Some(m.clone()),
                engine,
            });
            let mut line = Line::new(crew, ahead, jobs);
            let mut least: Option<Try> = None;
            for (_, m) in tries {
                if self.routings >= self.ask.budget {
                    return (best, true);
                }
                let next = match self.next(&mut line) {
                    Some(Ok(Some(next))) => next,
                    Some(Ok(None)) => continue,
                    Some(Err(Stopped)) => return (best, true),
                    None => break,
                };
                if beats(&next.score, &now.score) && seen.insert(next.mark) {
                    now = Arc::new(next);
                    if beats(&now.score, &best.score) {
                        best = now.clone();
                        sidesteps = 0;
                        self.tell(&best);
                    }
                    continue 'round;
                }
                *failed.entry(m.key.clone()).or_default() += 1;
                let (cost, least_cost) =
                    (next.score.cost(), least.as_ref().map(|l| l.score.cost()));
                if !seen.contains(&next.mark) && least_cost.is_none_or(|l| cost.compare(&l).is_lt())
                {
                    least = Some(next);
                }
            }
            // No move helps: step past the dip, if it's shallow.
            let (to, top) = match least {
                Some(least) => (least.score.cost(), least),
                None => return (best, false),
            };
            let from = best.score.cost();
            let shallow = (to.clashes, to.unrouted) <= (from.clashes, from.unrouted)
                && to.quality <= from.quality * (1.0 + limits.worse);
            if !shallow || sidesteps >= limits.sidesteps {
                return (best, false);
            }
            sidesteps += 1;
            seen.insert(top.mark);
            now = Arc::new(top);
        }
    }

    /// What the next of `line` made, counted.
    fn next(&mut self, line: &mut Line) -> Option<Result<Option<Try>, Stopped>> {
        let next = line.next(&mut || {
            self.routings += 1;
            (self.go_on)()
        });
        self.tries += usize::from(matches!(next, Some(Ok(Some(_)))));
        next
    }

    /// `m` made on `now` and what it opened routed with `engine`; `None`
    /// when it can't be made.
    fn make(
        &mut self,
        now: &Try,
        m: &Move,
        engine: &'static dyn RouteEngine,
    ) -> Result<Option<Try>, Stopped> {
        let mut maker = Maker {
            ask: self.ask,
            whole: &self.whole,
            had: self.before.broken,
            step: &mut || {
                self.routings += 1;
                (self.go_on)()
            },
            needed: &|| true,
        };
        let next = maker.make(now, m, engine)?;
        self.tries += usize::from(next.is_some());
        Ok(next)
    }

    /// `best` with everything the router laid routed afresh, every engine
    /// every way: the best of those, if it beats `best`.
    fn afresh(&mut self, best: &Try) -> Result<Option<Try>, Stopped> {
        let mut bare = best.drawing.clone();
        moves::remove(&mut bare, &best.loose);
        let wanted = Connections::pairs(&self.whole.open(&bare));
        let mut stopped = false;
        let mut counted = || {
            self.routings += 1;
            stopped = !(self.go_on)();
            !stopped
        };
        let ways = candidates_every(
            &bare,
            self.ask.footprints,
            &wanted,
            self.ask.engines,
            None,
            &mut counted,
            &mut |_| {},
        );
        let mut top: Option<Try> = None;
        for way in &ways {
            let mut drawing = bare.clone();
            lay(&mut drawing, &way.suggestions);
            self.tries += 1;
            let mut steps = best.steps.clone();
            steps.push(format!("Route all afresh: {}", way.name));
            let next = Try::new(&self.whole, drawing, best.swaps.clone(), steps);
            let next = cleared(&self.whole, self.before.broken, next);
            if beats(&next.score, &top.as_ref().unwrap_or(best).score) {
                top = Some(next);
            }
        }
        if stopped && top.is_none() {
            return Err(Stopped);
        }
        Ok(top)
    }

    fn tell(&mut self, best: &Try) {
        let improved = self.improved(best);
        (self.found)(&improved);
    }

    fn improved(&self, best: &Try) -> Improved {
        Improved {
            drawing: best.drawing.clone(),
            swaps: best.swaps.clone(),
            steps: best.steps.clone(),
            before: self.before,
            after: best.score,
            routings: self.routings,
            tries: self.tries,
            stopped: false,
        }
    }
}
