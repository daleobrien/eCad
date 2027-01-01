//! Candidates (P6): the connections asked for routed two or three ways, to
//! compare before choosing one. Each way is the new router's, round the
//! ones before as Suggest does, but in another order or steered onto
//! another layer:
//!
//! - **Shortest first**: the short hops first, so they take the direct ways.
//! - **Longest first**: the long runs first, so they get the open space.
//! - **Bottom first** (two or more layers): every track steered onto the
//!   bottom layer, leaving the top for parts and short hops.
//!
//! Each is scored on how many it routed, their length, their vias, their
//! bends, the worst detour, and the closest any of its copper comes to
//! another net's beyond the gap it needs (its rule margin), and given a
//! [`Cost`] that puts them in order ([`super::cost`]). Two ways that lay
//! the same copper are shown once.
//!
//! [`candidates_every`] runs every engine with every order, for Compare's
//! **Best of all**, and each way that leaves something unrouted again with
//! rip-up ("… · Rip-up", [`super::suggest_rip_up`]), carrying on from the
//! plain way rather than routing it again (only the twin may have narrow
//! ends, for what it can't make room for); then **Bus** where the
//! connections include a bundle ([`super::suggest_bus`]); then, unless a
//! way routed everything and broke no rule, **PathFinder**
//! ([`super::suggest_negotiated`]), dropped after its first round when it
//! can't route as many as another did (with over
//! `tuning.best.pathfinder_last` connections it comes second instead, so a
//! run stopped early has it); then, where still none did and a
//! connection the best way left unrouted another way routed, **Tree
//! search** ([`super::suggest_mcts`]). [`best_first`] puts candidates best
//! first. A way that leaves fewer open than those before it is mended as
//! soon as it's found ("… · Mended", [`super::mend`]): what it left open, the
//! pours it cut among them, routed on the board as it left it. Last, where
//! the best way still leaves some open, the best few have their own routes
//! taken up to make room for those and laid again, and the best of that is
//! kept ("… · Re-laid", [`lay_best_again`]).
//!
//! All but those last two, which start from what the others found, run at
//! the same time ([`super::crew`]).

use std::collections::{HashMap, HashSet};

use super::breaks;
use super::cost::{bends, ranked, Cost, Figures};
use super::crew::{with_crew, Event, Hear};
use super::mend::Mender;
use super::negotiate::negotiated_while;
use super::rip_up::Pass;
use super::{bus_bundles, sharing, suggest_bus, suggest_mcts, suggest_steered, Suggestion};
use crate::board::Board;
use crate::board_copper::BoardCopper;
use crate::connections::End;
use crate::engine::{
    default_engine, sequencers, threads, Going, Needed, RouteEngine, Sequencer, ShortestFirst, MAZE,
};
use crate::footprint::Footprint;
use crate::geometry::segment_distance;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, FillMemo};
use crate::rules::NetLimits;
use crate::shove::Pushable;
use crate::topo::Steer;
use crate::tuning;

/// How many ways' worth of steps PathFinder counts for the progress in
/// Best of all: round 1, the laying, and as many again for later rounds.
pub const PATHFINDER_SHARE: usize = 3;

/// How many ways' worth of steps the Bus way counts for the progress in
/// Best of all.
pub const BUS_SHARE: usize = 1;

/// How many ways' worth of steps Tree search counts for the progress in
/// Best of all; also its budget: this many routings per connection.
pub const MCTS_SHARE: usize = 4;

/// How many ways' worth of steps mending counts for the progress in Best of
/// all: about what it takes, over all the ways mended.
pub const MEND_SHARE: usize = 1;

/// How many ways' worth of steps laying the best way again counts for the
/// progress in Best of all: about what it takes.
pub const RE_LAY_SHARE: usize = 1;

/// What a mended way's name ends with.
const MENDED: &str = " \u{b7} Mended";

/// What's added to the name of a way laid again round what it left open,
/// and what's after that when it was stopped part way.
const RE_LAID: &str = " \u{b7} Re-laid";
const IN_PART: &str = " in part";

/// One way of routing the connections asked for, and how it scores.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// "Shortest first", "Longest first", "Bottom first".
    pub name: String,
    pub suggestions: Vec<Suggestion>,
    /// How many found a way.
    pub routed: usize,
    /// Connections open on the whole board, asked for or not, once its
    /// copper is laid and the pours filled again: a track can cut a pour
    /// that joined others.
    pub open: usize,
    /// Their tracks' length in all, millimetres.
    pub length: f64,
    pub vias: usize,
    /// How much room its copper has to spare beyond the gap it needs, at
    /// its closest to another net's, millimetres; `None` with no copper
    /// near another net's.
    pub margin: Option<f64>,
    /// Rules a fab would fail that the board breaks with its copper and
    /// didn't without, as Design Check finds them: copper or holes too
    /// close, a track too narrow, off the board or too near its edge, or
    /// in a keep-out. The routes at fault are taken up before it's scored
    /// (and count as unrouted), so these are only what that couldn't mend.
    pub clashes: usize,
    /// Straight-line length of the connections it routed, millimetres.
    pub direct: f64,
    /// Bends in its tracks, and of those the sharp ones (turning more than
    /// 90°).
    pub bends: usize,
    pub sharp: usize,
    /// The largest of its routed connections' length over straight distance.
    pub worst_detour: f64,
    /// Tracks and vias of other nets it pushes aside, all its routes
    /// together.
    pub moved: usize,
    /// Pads on the whole board that share another's way into their pour
    /// ([`super::sharing`]).
    pub shared: usize,
}

impl Candidate {
    /// The routes it found: their copper, millimetres of track and vias,
    /// e.g. "12 of 14 routed, 86.2 mm, 3 vias, 0.12 mm to spare".
    pub fn summary(&self) -> String {
        let mut out = format!(
            "{} of {} routed, {:.1} mm, {} via{}",
            self.routed,
            self.suggestions.len(),
            self.length,
            self.vias,
            if self.vias == 1 { "" } else { "s" }
        );
        if let Some(margin) = self.margin {
            out.push_str(&format!(", {margin:.2} mm to spare"));
        }
        if self.moved > 0 {
            out.push_str(&format!(" \u{b7} pushes {}", self.moved));
        }
        out
    }

    /// Its figures, as [`super::cost`] weighs them.
    pub fn figures(&self) -> Figures {
        Figures {
            clashes: self.clashes,
            unrouted: self.open,
            length: self.length,
            direct: self.direct,
            vias: self.vias,
            bends: self.bends,
            sharp: self.sharp,
            worst_detour: self.worst_detour,
            margin: self.margin,
            moved: self.moved,
            shared: self.shared,
        }
    }

    /// Whether it's another way mended ([`super::mend`]), or laid again.
    fn is_mended(&self) -> bool {
        self.name.ends_with(MENDED) || self.is_re_laid()
    }

    /// Whether it's another way laid again ([`lay_best_again`]).
    fn is_re_laid(&self) -> bool {
        self.name.contains(RE_LAID)
    }

    /// What it costs: rules broken, then open once the pours are filled,
    /// then quality (lower better).
    pub fn cost(&self) -> Cost {
        self.figures().cost()
    }

    /// How it scores past its summary, e.g. "score 1.24, 6 bends, worst
    /// detour 1.8×", with any rules broken and
    /// connections left open first.
    pub fn cost_note(&self) -> String {
        let mut parts = Vec::new();
        if self.clashes > 0 {
            parts.push(format!(
                "{} problem{}",
                self.clashes,
                if self.clashes == 1 { "" } else { "s" }
            ));
        }
        if self.open > 0 {
            parts.push(format!("{} left open", self.open));
        }
        parts.push(format!("score {:.2}", self.cost().quality));
        parts.push(format!(
            "{} bend{}",
            self.bends,
            if self.bends == 1 { "" } else { "s" }
        ));
        if self.sharp > 0 {
            parts.push(format!("{} sharp", self.sharp));
        }
        if self.routed > 0 {
            parts.push(format!("worst detour {:.1}\u{d7}", self.worst_detour));
        }
        parts.join(", ")
    }
}

/// Indices into `list`, best first by [`Candidate::cost`]; equal costs keep
/// their order.
pub fn best_first(list: &[Candidate]) -> Vec<usize> {
    let costs: Vec<Cost> = list.iter().map(Candidate::cost).collect();
    ranked(&costs)
}

/// `wanted` routed each way on the board in `drawing`, each scored; ways
/// that lay the same copper as one before are left out. `each` hears of
/// every suggestion as it's found, and stops the work when it says not
/// to go on (the ways done so far are kept); `done` is handed each
/// candidate as soon as it's scored.
pub fn candidates_each(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    candidates_using(drawing, footprints, wanted, None, each, done)
}

/// [`candidates_each`], every way routed by `engine` (`None` is the
/// default engine).
pub fn candidates_using(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engine: Option<&'static dyn RouteEngine>,
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    let engines: Vec<&'static dyn RouteEngine> = vec![engine.unwrap_or_else(default_engine)];
    candidates_among(drawing, footprints, wanted, &engines, each, done)
}

/// [`candidates_each`], routed by each of `engines`. A way is an engine
/// and a sequencer, tried engine first. With one engine the ways and
/// their names are as in [`candidates_using`]. With more, the first engine
/// runs every sequencer that applies, but each other engine runs only
/// "Shortest first", to keep the run short, and every name is
/// "{engine} · {sequencer}". A sequencer that steers (Bottom first) is
/// skipped for an engine that can't be steered. Ways that lay the same
/// copper show once, whichever engine laid it, the first kept.
pub fn candidates_among(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    ways(
        drawing,
        footprints,
        wanted,
        engines,
        (false, None),
        (&Resume::default(), &mut |_| {}),
        &mut |_| {},
        each,
        done,
    )
}

/// [`candidates_among`], but every engine runs every sequencer that
/// applies to it, and every name is "{engine} · {sequencer}" (with one
/// engine, the sequencer's alone): the most ways, for picking the best.
/// With `push`, a connection a way can't route is tried again pushing
/// aside the copper in it (R16b), in every way but Bus.
pub fn candidates_every(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    push: Option<&Pushable>,
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    candidates_every_from(
        drawing,
        footprints,
        wanted,
        engines,
        push,
        &Resume::default(),
        each,
        done,
        &mut |_| {},
        &mut |_| {},
    )
}

/// Where a stopped [`candidates_every`] run got to, to carry on from: the
/// ways it found and how many of its stages it finished. A stage is one
/// engine with one order (with its rip-up twin), then Bus, PathFinder
/// (second with many connections), Tree search and laying the best way
/// again; a stage cut short is run again from its start.
#[derive(Clone, Debug, Default)]
pub struct Resume {
    pub found: Vec<Candidate>,
    pub stages: usize,
}

/// [`candidates_every`] carrying on from `from`: the stages it finished are
/// skipped (they don't count in `each`), its ways kept and not handed to
/// `done` again. `finished` hears the number of stages finished, this run
/// and before, as each ends. `laid` is handed each connection a way routes
/// in its first pass, before its step in `each`, to show the way as it
/// grows (rip-up may lay it otherwise yet). Stopped and carried on, a run finds the same
/// ways as one let run.
#[allow(clippy::too_many_arguments)]
pub fn candidates_every_from(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    push: Option<&Pushable>,
    from: &Resume,
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
    finished: &mut dyn FnMut(usize),
    laid: &mut dyn FnMut(Suggestion),
) -> Vec<Candidate> {
    ways(
        drawing,
        footprints,
        wanted,
        engines,
        (true, push),
        (from, finished),
        laid,
        each,
        done,
    )
}

/// How many ways [`candidates_among`] (or with `every`,
/// [`candidates_every`]) tries with `engines` on a board of `layers`. With
/// `every`, each way has a rip-up twin, so counts twice, and Bus,
/// PathFinder, Tree search, mending and laying the best again count
/// [`BUS_SHARE`], [`PATHFINDER_SHARE`], [`MCTS_SHARE`], [`MEND_SHARE`] and
/// [`RE_LAY_SHARE`].
pub fn ways_tried(board: &Board, engines: &[&'static dyn RouteEngine], every: bool) -> usize {
    let mut n = 0;
    for (e, engine) in engines.iter().enumerate() {
        for (s, sequencer) in sequencers().iter().enumerate() {
            if tries(board, *engine, *sequencer, e, s, every) {
                n += if every { 2 } else { 1 };
            }
        }
    }
    if every {
        n += BUS_SHARE + PATHFINDER_SHARE + MCTS_SHARE + MEND_SHARE + RE_LAY_SHARE;
    }
    n
}

/// Whether engine `engine` (the `e`th) runs sequencer `sequencer` (the
/// `s`th).
fn tries(
    board: &Board,
    engine: &dyn RouteEngine,
    sequencer: &dyn Sequencer,
    e: usize,
    s: usize,
    every: bool,
) -> bool {
    // Past the first engine, only the first sequencer (shortest first),
    // unless every way is wanted. A sequencer that steers needs an engine
    // that can be steered.
    sequencer.applies(board.layer_count.max(1) as usize)
        && (every || e == 0 || s == 0)
        && (sequencer.paint(board).is_none() || engine.can().steer)
}

/// One of the stages that can run beside the others: each starts from the
/// board as it is, and needs nothing another found.
#[derive(Clone, Copy)]
enum Stage {
    /// An engine with an order, and with every way wanted its rip-up twin.
    Way(&'static dyn RouteEngine, &'static dyn Sequencer),
    Bus,
    PathFinder,
}

/// What the stages route.
struct Task<'a> {
    drawing: &'a Drawing,
    footprints: &'a HashMap<String, Footprint>,
    netlist: Netlist,
    board: &'a Board,
    wanted: &'a [(End, End)],
    engines: &'a [&'static dyn RouteEngine],
    every: bool,
    push: Option<&'a Pushable>,
}

impl Task<'_> {
    /// Run `stage`, telling `tell` each step and way; whether it got to
    /// its end. `needed` says whether anyone still wants it.
    fn run(&self, stage: Stage, needed: Needed, tell: &mut Hear) -> bool {
        match stage {
            Stage::Way(engine, sequencer) => self.way(engine, sequencer, tell),
            Stage::Bus => self.bus(tell),
            Stage::PathFinder => self.pathfinder(needed, tell),
        }
    }

    fn way(
        &self,
        engine: &'static dyn RouteEngine,
        sequencer: &dyn Sequencer,
        tell: &mut Hear,
    ) -> bool {
        let order = sequencer.order(self.board, self.wanted);
        let paint = sequencer.paint(self.board);
        let steer = Steer {
            paint: paint.as_ref(),
            guide: None,
            engine: Some(engine),
            push: self.push,
            ..Steer::default()
        };
        let name = if self.engines.len() > 1 {
            format!("{} \u{b7} {}", engine.name(), sequencer.name())
        } else {
            sequencer.name().to_string()
        };
        if !self.every {
            let mut found = Vec::new();
            let mut stopped = false;
            suggest_steered(self.drawing, self.footprints, &order, steer, &mut |s| {
                found.push(s);
                let last = found.len() == order.len();
                stopped = !tell(Event::Step { last });
                !stopped
            });
            return !stopped && tell(Event::Way(name, found));
        }
        // Best of all: the plain way, then its rip-up twin carrying on
        // from it, so the connections are routed once for both. The
        // twin counts as many steps as there are connections, for the
        // progress (see `ways_tried`).
        let (drawing, footprints) = (self.drawing, self.footprints);
        let each = &mut |s: Suggestion| {
            let laid = s.result.is_ok();
            (!laid || tell(Event::Laid(Box::new(s)))) && tell(STEP)
        };
        let pass = Pass::first(drawing, footprints, &self.netlist, &order, steer, each);
        let Some(mut pass) = pass else {
            return false;
        };
        // Only the twin has narrow ends, last (see `Pass::narrow`): it
        // leaves no more open than this way with them would.
        if !tell(Event::Way(name.clone(), pass.suggestions())) {
            return false;
        }
        let mut made = 0;
        if pass.left_unrouted() {
            let mut counted = || {
                made += 1;
                tell(STEP)
            };
            if pass.retry(&mut counted).is_none() || pass.narrow(&mut counted).is_none() {
                return false;
            }
            let name = format!("{name} \u{b7} Rip-up");
            if !tell(Event::Way(name, pass.into_suggestions())) {
                return false;
            }
        }
        (made..order.len()).all(|_| tell(STEP))
    }

    /// Bus, only where there's a bundle to lay as one.
    fn bus(&self, tell: &mut Hear) -> bool {
        let mut made = 0;
        if !bus_bundles(self.wanted).is_empty() {
            let order = ShortestFirst.order(self.board, self.wanted);
            let engine = self.engines.first().copied();
            let engine = engine.unwrap_or_else(default_engine);
            let mut counted = || {
                made += 1;
                tell(STEP)
            };
            let found = suggest_bus(self.drawing, self.footprints, &order, engine, &mut counted);
            let Some(found) = found else {
                return false;
            };
            if found.buses > 0 && !tell(Event::Way("Bus".into(), found.suggestions)) {
                return false;
            }
        }
        (made..BUS_SHARE * self.wanted.len()).all(|_| tell(STEP))
    }

    fn pathfinder(&self, needed: Needed, tell: &mut Hear) -> bool {
        let order = ShortestFirst.order(self.board, self.wanted);
        let mut made = 0;
        let mut heard = |going| match going {
            Going::Step => {
                made += 1;
                tell(STEP)
            }
            // Pushing may route those the rounds can't.
            Going::Never(n) => self.push.is_some() || tell(Event::AtLeastOpen(n)),
        };
        let found = negotiated_while(
            self.drawing,
            self.footprints,
            &order,
            self.push,
            needed,
            &mut heard,
        );
        let Some(found) = found else {
            return false;
        };
        tell(Event::Way("PathFinder".into(), found.suggestions))
            && (made..PATHFINDER_SHARE * self.wanted.len()).all(|_| tell(STEP))
    }
}

/// A step like any other: a stop at it stops the way.
const STEP: Event = Event::Step { last: false };

/// Hears the stages one after another: counts their steps, and scores and
/// keeps their ways.
struct Listener<'a> {
    judge: Judge<'a>,
    /// Mends the ways, and how: only with every way wanted.
    mender: Option<(Mender<'a>, Steer<'a>)>,
    /// The steps mending has made.
    mending: usize,
    out: Vec<Candidate>,
    each: &'a mut dyn FnMut() -> bool,
    done: &'a mut dyn FnMut(&Candidate),
    laid: &'a mut dyn FnMut(Suggestion),
}

impl Listener<'_> {
    fn hear(&mut self, event: Event) -> bool {
        match event {
            Event::Step { last } => (self.each)() || last,
            Event::Laid(suggestion) => {
                (self.laid)(*suggestion);
                true
            }
            Event::Way(name, suggestions) => self.keep(&name, suggestions),
            Event::AtLeastOpen(_) => true,
        }
    }

    /// Score a way found and keep it, then mend it if it's worth it;
    /// `false` when stopped while mending.
    fn keep(&mut self, name: &str, suggestions: Vec<Suggestion>) -> bool {
        let candidate = self.judge.score(name, suggestions);
        let mend = self.worth_mending(&candidate).then(|| candidate.clone());
        keep(&mut self.out, self.done, candidate);
        mend.is_none_or(|way| self.mend(&way))
    }

    /// Whether to mend `way`: it leaves some open, but fewer than any other
    /// found (mending seldom turns their order round, and takes about as
    /// long as a plain way), and no rip-up twin of it is to come.
    fn worth_mending(&self, way: &Candidate) -> bool {
        let others = self.out.iter().filter(|c| !c.is_mended());
        way.open > 0
            && !self.twin_to_come(way)
            && others
                .filter(|c| c.name != way.name && !self.twin_to_come(c))
                .all(|c| (way.clashes, way.open) < (c.clashes, c.open))
    }

    /// Whether `way` is an engine's plain way that left some unrouted: its
    /// rip-up twin comes next.
    fn twin_to_come(&self, way: &Candidate) -> bool {
        way.routed < way.suggestions.len()
            && sequencers().iter().any(|s| way.name.ends_with(s.name()))
    }

    fn mend(&mut self, way: &Candidate) -> bool {
        let Some((mender, steer)) = &mut self.mender else {
            return true;
        };
        let (each, made) = (&mut self.each, &mut self.mending);
        let mut counted = || {
            *made += 1;
            each()
        };
        let Some(mended) = mender.mend(&way.suggestions, *steer, &mut counted) else {
            return false;
        };
        if let Some(suggestions) = mended {
            let name = format!("{}{MENDED}", way.name);
            let mended = self.judge.score(&name, suggestions);
            if (mended.clashes, mended.open) < (way.clashes, way.open) {
                keep(&mut self.out, self.done, mended);
            }
        }
        true
    }

    /// The last stage: the best ways laid again round what they leave open
    /// ([`lay_best_again`]), and the rest of the steps it counts for
    /// `connections`; whether it got to its end.
    fn lay_best_again(&mut self, connections: usize) -> bool {
        let mut made = 0;
        if let Some((mender, steer)) = &mut self.mender {
            let each = &mut self.each;
            let mut counted = || {
                made += 1;
                each()
            };
            let with = (mender, *steer);
            let (again, ended) = best_again(with, &mut self.judge, &self.out, &mut counted);
            if let Some(again) = again {
                keep(&mut self.out, self.done, again);
            }
            if !ended {
                return false;
            }
        }
        (made..RE_LAY_SHARE * connections).all(|_| self.hear(STEP))
    }

    /// Whether a way routed everything and broke no rule.
    fn clean(&self) -> bool {
        self.out
            .iter()
            .any(|c| c.routed == c.suggestions.len() && c.clashes == 0)
    }

    /// Whether a way that will leave at least `open` unrouted would rank
    /// below one there is: one that breaks no rule and leaves fewer open.
    /// All but sure: a pour filled again could join one it left.
    fn beats(&self, open: usize) -> bool {
        self.out.iter().any(|c| c.clashes == 0 && c.open < open)
    }
}

/// The ways, their stages run at the same time on as many threads as
/// there are to use ([`threads`]) and heard in turn ([`super::crew`]), so
/// what's found and how the steps count don't depend on the threads.
#[allow(clippy::too_many_arguments)]
fn ways(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    (every, push): (bool, Option<&Pushable>),
    (from, finished): (&Resume, &mut dyn FnMut(usize)),
    laid: &mut dyn FnMut(Suggestion),
    each: &mut dyn FnMut() -> bool,
    done: &mut dyn FnMut(&Candidate),
) -> Vec<Candidate> {
    let Some(page) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return Vec::new();
    };
    let task = Task {
        drawing,
        footprints,
        netlist: Netlist::new(drawing),
        board,
        wanted,
        engines,
        every,
        push,
    };
    let steer = mending_steer(engines, push);
    let mut listener = Listener {
        judge: Judge::new(drawing, footprints),
        mender: every.then(|| (Mender::new(drawing, footprints, wanted), steer)),
        mending: 0,
        out: from.found.clone(),
        each,
        done,
        laid,
    };
    let mut stages = Vec::new();
    for (e, engine) in engines.iter().enumerate() {
        for (s, sequencer) in sequencers().iter().enumerate() {
            if tries(board, *engine, *sequencer, e, s, every) {
                stages.push(Stage::Way(*engine, *sequencer));
            }
        }
    }
    // PathFinder last, as it's only wanted where no way routed everything
    // cleanly: there it can only gain on quality, for a Maze pass's time.
    // With many connections one hardly ever does, and PathFinder often
    // routes the most, for less work than the rest: it's second, so a run
    // stopped early has it, and has a way to show before it.
    let many = wanted.len() > tuning::current().best.pathfinder_last;
    if every {
        stages.push(Stage::Bus);
        let last = stages.len();
        stages.insert(if many { last.min(1) } else { last }, Stage::PathFinder);
    }
    // Stages are counted as they come, those `from` finished skipped.
    let tree_search = stages.len() + 1;
    let left = stages.len().saturating_sub(from.stages);
    let work = |stage, needed: Needed, tell: &mut Hear| task.run(stage, needed, tell);
    let ended = with_crew(threads().min(left), &work, |crew| {
        // PathFinder's place has no stage started: it's in `ahead`, once
        // it is, to be dropped when a way before it is clean. With many
        // connections it starts in its turn, else once a way has ended and
        // isn't clean.
        let mut ahead = None;
        let mut to_come = false;
        let mut started = Vec::new();
        for (i, stage) in stages.into_iter().enumerate().skip(from.stages) {
            let running = if matches!(stage, Stage::PathFinder) {
                to_come = true;
                if many && !listener.clean() {
                    ahead = Some(crew.start(stage));
                }
                None
            } else {
                Some(crew.start(stage))
            };
            started.push((i + 1, running));
        }
        for (stage, running) in started {
            if let Some(running) = running {
                if !crew.follow(running, &mut |event| listener.hear(event)) {
                    return false;
                }
                if listener.clean() {
                    ahead = None;
                } else if to_come && ahead.is_none() {
                    ahead = Some(crew.start(Stage::PathFinder));
                }
            } else {
                to_come = false;
                // It's dropped too once it can't be expected to come out
                // best. That's asked here, with every way before it heard,
                // not on its own thread: there it would depend on which
                // had ended.
                let (mut made, mut left_out) = (0, true);
                let mut on = true;
                let running = ahead.take();
                if !listener.clean() {
                    let running = running.unwrap_or_else(|| crew.start(Stage::PathFinder));
                    left_out = false;
                    on = crew.follow(running, &mut |event| {
                        match event {
                            Event::AtLeastOpen(n) if listener.beats(n) => {
                                left_out = true;
                                return false;
                            }
                            Event::Step { .. } => made += 1,
                            _ => {}
                        }
                        listener.hear(event)
                    });
                }
                if left_out {
                    on = (made..PATHFINDER_SHARE * wanted.len()).all(|_| listener.hear(STEP));
                }
                if !on {
                    return false;
                }
            }
            finished(stage);
        }
        true
    });
    if !ended || !every {
        return listener.out;
    }
    if tree_search > from.stages {
        if !search_tree(&task, &mut listener) {
            return listener.out;
        }
        finished(tree_search);
    }
    if tree_search + 1 > from.stages && listener.lay_best_again(wanted.len()) {
        finished(tree_search + 1);
    }
    listener.out
}

/// The engine to mend with: Maze, where it's among `engines`, as what's
/// left is mostly short hops in tight places.
fn mending_steer<'a>(
    engines: &[&'static dyn RouteEngine],
    push: Option<&'a Pushable>,
) -> Steer<'a> {
    let maze = engines.iter().find(|e| e.id() == MAZE.id());
    Steer {
        engine: maze.or(engines.first()).copied(),
        push,
        ..Steer::default()
    }
}

/// The best `tuning.best.take_up_ways` of `found` (ways
/// [`candidates_every`] found of routing `wanted` on the board in
/// `drawing`), each with its own routes taken up to make room for what it
/// leaves open, and laid again: the best of those, or `None` when none
/// leaves fewer open than the best of `found`. It's the end of a run let
/// run; this is for one stopped before it. Stopped by `go_on` itself, it
/// keeps what it had gained.
pub fn lay_best_again(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    engines: &[&'static dyn RouteEngine],
    found: &[Candidate],
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Candidate> {
    let mut mender = Mender::new(drawing, footprints, wanted);
    let mut judge = Judge::new(drawing, footprints);
    let steer = mending_steer(engines, None);
    best_again((&mut mender, steer), &mut judge, found, go_on).0
}

/// [`lay_best_again`], and whether it got to its end.
fn best_again(
    (mender, steer): (&mut Mender<'_>, Steer<'_>),
    judge: &mut Judge<'_>,
    found: &[Candidate],
    go_on: &mut dyn FnMut() -> bool,
) -> (Option<Candidate>, bool) {
    // Not from one laid again in part before a stop: carried on, a run
    // finds what one let run does. Nor from one that was mended: that is.
    let mended = |c: &Candidate| {
        let name = format!("{}{MENDED}", c.name);
        found.iter().any(|o| o.name == name)
    };
    let ways: Vec<&Candidate> = best_first(found)
        .into_iter()
        .map(|i| &found[i])
        .filter(|c| !c.is_re_laid() && !mended(c))
        .collect();
    let Some(first) = ways.first() else {
        return (None, true);
    };
    let mut least = (first.clashes, first.open);
    let mut best = None;
    for way in ways.iter().take(tuning::current().best.take_up_ways) {
        if least.1 == 0 {
            break;
        }
        let (suggestions, ended) = mender.take_up(&way.suggestions, steer, go_on);
        let part = if ended { "" } else { IN_PART };
        if let Some(suggestions) = suggestions {
            let again = judge.score(&format!("{}{RE_LAID}{part}", way.name), suggestions);
            if (again.clashes, again.open) < least {
                least = (again.clashes, again.open);
                best = Some(again);
            }
        }
        if !ended {
            return (best, false);
        }
    }
    (best, true)
}

/// Tree search, the stage after those that run at the same time, and what
/// steps it and mending leave; whether it got to its end.
fn search_tree(task: &Task<'_>, listener: &mut Listener<'_>) -> bool {
    let Task {
        drawing,
        footprints,
        board,
        wanted,
        engines,
        push,
        ..
    } = *task;
    // Tree search, only where no way routed everything cleanly and the
    // order decided something: a connection the best way left unrouted,
    // another way routed.
    let share = MCTS_SHARE * wanted.len();
    let few = wanted.len() <= tuning::current().best.mcts_most;
    let mut made = 0;
    // It starts from the ways as they were asked for, not as mended.
    let asked_for = listener.out.iter().filter(|c| !c.is_mended());
    let out: Vec<Candidate> = asked_for.cloned().collect();
    if few && !listener.clean() && order_mattered(&out) {
        let order = ShortestFirst.order(board, wanted);
        let tried: Vec<&[Suggestion]> = best_first(&out)
            .into_iter()
            .map(|i| out[i].suggestions.as_slice())
            .collect();
        let found = suggest_mcts(
            drawing,
            footprints,
            &order,
            &tried,
            engines,
            push,
            share.min(tuning::current().best.mcts_most_routings),
            &mut || {
                made += 1;
                (listener.each)()
            },
        );
        let Some(found) = found else {
            return false;
        };
        if found.rollouts > 0 && !listener.keep("Tree search", found.suggestions) {
            return false;
        }
    }
    // Mending may take more than its share, out of what Tree search left.
    let all = share + MEND_SHARE * wanted.len();
    let left = all.saturating_sub(made + listener.mending);
    (0..left).all(|_| listener.hear(STEP))
}

/// Whether the best of `out` (by [`best_first`]) left a connection
/// unrouted that another candidate routed.
fn order_mattered(out: &[Candidate]) -> bool {
    let Some(&best) = best_first(out).first() else {
        return false;
    };
    out[best]
        .suggestions
        .iter()
        .filter(|s| s.result.is_err())
        .any(|s| {
            out.iter().enumerate().any(|(i, c)| {
                i != best
                    && c.suggestions
                        .iter()
                        .any(|o| o.result.is_ok() && o.from == s.from && o.to == s.to)
            })
        })
}

/// Add `candidate` to `out` (and say so with `done`) unless one there lays
/// the same copper, or is the same way: a stage run again after a stop
/// finds the ways it had found once more, and one that lays nothing has no
/// copper to know it by.
fn keep(out: &mut Vec<Candidate>, done: &mut dyn FnMut(&Candidate), candidate: Candidate) {
    let there = |c: &Candidate| c.name == candidate.name || same_copper(c, &candidate);
    if !out.iter().any(there) {
        done(&candidate);
        out.push(candidate);
    }
}

/// Whether `a` and `b` lay the same copper, and push the same aside.
fn same_copper(a: &Candidate, b: &Candidate) -> bool {
    let copper = |c: &Candidate| {
        let mut pieces: Vec<String> = c
            .suggestions
            .iter()
            .filter_map(|s| s.result.as_ref().ok())
            .flat_map(|l| {
                let moved = l
                    .shoved
                    .tracks
                    .iter()
                    .map(|t| format!("moved {:?}{:?}", t.layer, round(&t.points)))
                    .chain(
                        l.shoved
                            .vias
                            .iter()
                            .map(|v| format!("moved via{:?}", round(&[v.at]))),
                    );
                l.tracks
                    .iter()
                    .map(|t| format!("{:?}{:?}", t.layer, round(&t.points)))
                    .chain(l.vias.iter().map(|v| format!("via{:?}", round(&[v.at]))))
                    .chain(moved)
                    .collect::<Vec<_>>()
            })
            .collect();
        pieces.sort();
        pieces
    };
    // Ways that lay nothing are kept apart: each says why it found no way.
    let mine = copper(a);
    !mine.is_empty() && mine == copper(b)
}

fn round(points: &[Pt]) -> Vec<(i64, i64)> {
    points
        .iter()
        .map(|p| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64))
        .collect()
}

/// Scores the ways found on one board.
pub(super) struct Judge<'a> {
    drawing: &'a Drawing,
    footprints: &'a HashMap<String, Footprint>,
    netlist: Netlist,
    /// The keys of the rules the board breaks already, which no way is
    /// held to ([`breaks::keys`]).
    had: HashSet<String>,
    /// The last fills: a pour two ways leave alike is filled once.
    memo: FillMemo,
}

impl<'a> Judge<'a> {
    pub fn new(drawing: &'a Drawing, footprints: &'a HashMap<String, Footprint>) -> Self {
        Self {
            drawing,
            footprints,
            netlist: Netlist::new(drawing),
            had: breaks::keys(drawing, footprints),
            memo: FillMemo::default(),
        }
    }

    /// `suggestions` scored as candidate `name`, those that break a rule
    /// taken up first ([`breaks::take_up_faulty`]).
    pub fn score(&mut self, name: &str, mut suggestions: Vec<Suggestion>) -> Candidate {
        let (laid, clashes) =
            breaks::take_up_faulty(self.drawing, self.footprints, &self.had, &mut suggestions);
        let figures = figures_of(&suggestions);
        let layings: Vec<_> = suggestions
            .iter()
            .filter_map(|s| s.result.as_ref().ok())
            .collect();
        let margin = clearance(&laid, self.footprints, &layings);
        let (open, shared) = self.filled(&laid);
        Candidate {
            name: name.to_string(),
            routed: suggestions.len() - figures.unrouted,
            open,
            length: figures.length,
            vias: figures.vias,
            margin,
            clashes,
            direct: figures.direct,
            bends: figures.bends,
            sharp: figures.sharp,
            worst_detour: figures.worst_detour,
            moved: figures.moved,
            shared,
            suggestions,
        }
    }

    /// The connections open on `laid`, a copy of the board with routes put,
    /// its pours filled, and the pads sharing a way into them (when that's
    /// charged for).
    fn filled(&mut self, laid: &Drawing) -> (usize, usize) {
        let memo = Some(&mut self.memo);
        let fills = fill_board_with(laid, self.footprints, &self.netlist, memo);
        let copper = BoardCopper::with_netlist(laid, self.footprints, Some(&fills), &self.netlist);
        let board = laid.board_page_index();
        let board = board.and_then(|page| laid.pages[page].board.as_ref());
        let shared = board
            .filter(|_| tuning::current().cost.shared_pour > 0.0)
            .map_or(0, |board| {
                sharing(laid, &self.netlist, board, &copper, &fills).pads
            });
        (copper.unrouted().len(), shared)
    }
}

/// The figures of `suggestions` as a way's: routed, length, vias,
/// bends, straight length and worst detour; no clashes, margin or pads shared
/// (`score` adds those).
pub fn figures_of(suggestions: &[Suggestion]) -> Figures {
    let layings: Vec<_> = suggestions
        .iter()
        .filter_map(|s| s.result.as_ref().ok())
        .collect();
    // An empty f64 sum is -0.0, which prints as "-0.0".
    let length = layings.iter().map(|l| l.length()).sum::<f64>() + 0.0;
    let vias = layings.iter().map(|l| l.vias.len()).sum();
    let moved = layings
        .iter()
        .map(|l| l.shoved.tracks.len() + l.shoved.vias.len())
        .sum();
    let (mut all_bends, mut sharp, mut direct, mut worst_detour) = (0, 0, 0.0, 1.0_f64);
    for s in suggestions {
        let Ok(laying) = s.result.as_ref() else {
            continue;
        };
        let (b, sh) = bends(&laying.tracks);
        all_bends += b;
        sharp += sh;
        let straight = s.from.at.distance(s.to.at);
        direct += straight;
        if straight > 1e-6 {
            worst_detour = worst_detour.max(laying.length() / straight);
        }
    }
    Figures {
        clashes: 0,
        unrouted: suggestions.len() - layings.len(),
        length,
        direct,
        vias,
        bends: all_bends,
        sharp,
        worst_detour,
        margin: None,
        moved,
        shared: 0,
    }
}

/// How much room the new copper in `layings` has beyond the gap it needs
/// to other nets' copper on the board in `laid` (which has it put), at
/// its closest.
fn clearance(
    laid: &Drawing,
    footprints: &HashMap<String, Footprint>,
    layings: &[&crate::laid::Laying],
) -> Option<f64> {
    let board = laid.pages[laid.board_page_index()?].board.as_ref()?;
    let netlist = Netlist::new(laid);
    let limits = NetLimits::new(laid, &netlist, board);
    let copper = BoardCopper::new(laid, footprints);
    // Each track's and via's net, looked up once.
    let nets = copper.net_of_group();
    let base = copper.track_base();
    let net_of = |i: usize| nets.get(&copper.group[i]).copied();
    let net_of_track = |t: usize| net_of(base + t);
    let net_of_via = |v: usize| net_of(base + copper.tracks.len() + v);
    // The new tracks, and those they push aside.
    let new_tracks: std::collections::HashSet<uuid::Uuid> = layings
        .iter()
        .flat_map(|l| l.tracks.iter().chain(&l.shoved.tracks).map(|t| t.id))
        .collect();
    let mut least: Option<f64> = None;
    let mut keep = |room: f64| {
        least = Some(least.map_or(room, |l: f64| l.min(room)));
    };
    for (t, track) in copper.tracks.iter().enumerate() {
        if !new_tracks.contains(&track.id) {
            continue;
        }
        let net = net_of_track(t);
        let half = track.width / 2.0;
        for w in track.points.windows(2) {
            // Other nets' tracks on its layer.
            for (u, other) in copper.tracks.iter().enumerate() {
                let theirs = net_of_track(u);
                if u == t || other.layer != track.layer || theirs == net {
                    continue;
                }
                for v in other.points.windows(2) {
                    let gap = segment_distance(w[0], w[1], v[0], v[1]) - half - other.width / 2.0;
                    keep(gap - limits.gap_between(net, theirs));
                }
            }
            // Other nets' pads on its layer.
            for pad in &copper.pads {
                if pad.net == net || !pad.has_layer(track.layer) {
                    continue;
                }
                let gap = pad.distance_to_segment(w[0], w[1]) - half;
                keep(gap - limits.gap_by_pad(net, pad.net, pad.clearance));
            }
            // Other nets' vias.
            for (v, via) in copper.vias.iter().enumerate() {
                let theirs = net_of_via(v);
                if theirs == net || !via.on(track.layer) {
                    continue;
                }
                let gap = segment_distance(w[0], w[1], via.at, via.at) - half - via.diameter / 2.0;
                keep(gap - limits.gap_between(net, theirs));
            }
        }
    }
    // Only near misses matter: copper far apart has room to spare anyway.
    least.filter(|m| *m < 1.0)
}
