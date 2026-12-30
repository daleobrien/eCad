//! A population of whole routed boards, bettered by breeding (G2 and G3 of
//! `docs/breeding_plan.md`). It starts from Route's ways, or any boards made
//! from the one drawing. Each child is
//! either two boards crossed ([`breed::crossed`]: a net one has open and the
//! other joins, or one they lay differently) or one board changed (one of
//! Improve's moves: a swap, a connection given the right of way, or room
//! cleared for one that's open), and what that opens is routed again.
//!
//! A child takes the place of the board most like it, by how many nets lie
//! the same, and only if it scores better; so the boards stay apart while
//! each gets better. A board already there isn't added again.
//!
//! **Swaps:** a net means the same on two boards only when their pads are
//! on the same nets, so only those are crossed. Of two that aren't, the
//! child is the first with a swap of the second's made: how a swap that
//! wins spreads.
//!
//! **Threads:** children are made at the same time ([`super::super::crew`])
//! but judged in the order they were drawn, and each is drawn from the
//! population as it was so many children (`tuning.breed.ahead`) before it's judged.
//! So the copper doesn't depend on the threads, and none waits for a batch
//! to end.
//!
//! **Stopped**, the population is handed back ([`Bred::population`]) with
//! where the chance had got to and the children drawn but not judged;
//! carried on from there, it ends as if it hadn't been stopped.
//!
//! What's tried is drawn at random from a seed, so a run repeats. Ids are
//! random too, so nothing here is ever ordered by one.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

use uuid::Uuid;

use super::breed::{self, Own};
use super::moves::{self, Move};
use super::whole::Whole;
use super::{beats, BoardScore, Improved, Scope, Try};
use crate::connections::End;
use crate::engine::{threads, RouteEngine};
use crate::fnv::Fnv;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::random::Random;
use crate::suggest::crew::{with_crew, Event, Hear};
use crate::suggest::{lay, Suggestion};
use crate::swaps::{self, Swap};
use crate::threads::lock;
use crate::tuning;

/// What to breed, and how hard to try.
#[derive(Clone, Copy)]
pub struct Breed<'a> {
    pub drawing: &'a Drawing,
    pub footprints: &'a HashMap<String, Footprint>,
    pub engines: &'a [&'static dyn RouteEngine],
    /// The boards to begin with, all made from `drawing`; not looked at
    /// with `from`.
    pub starts: &'a [Start],
    /// About the most connections routed.
    pub budget: usize,
    /// Whether boards are crossed, or only changed.
    pub cross: bool,
    /// The population of an earlier run on the same `drawing`, to carry on
    /// from; what it routed counts in `budget`.
    pub from: Option<&'a Population>,
    /// What it may do; `None` for the whole board.
    pub scope: Option<&'a Scope>,
}

/// A board to begin with.
#[derive(Clone)]
pub struct Start {
    pub drawing: Drawing,
    /// The swaps made on it, and what led to it, as [`Improved`]'s.
    pub swaps: Vec<Swap>,
    pub steps: Vec<String>,
}

impl Start {
    /// `way` laid on `drawing`.
    pub fn way(drawing: &Drawing, way: &[Suggestion]) -> Self {
        let mut drawing = drawing.clone();
        lay(&mut drawing, way);
        Self {
            drawing,
            swaps: Vec::new(),
            steps: Vec::new(),
        }
    }
}

/// What [`breed`] made.
pub struct Bred {
    /// The best board. [`Improved::before`] is the best start's score.
    pub improved: Improved,
    /// Every board kept, to carry on from.
    pub population: Population,
}

/// One board of the population.
struct Member {
    board: Try,
    /// Each net's loose copper, and a number for how the net lies: that
    /// copper, and its pads.
    own: BTreeMap<usize, Own>,
    lies: BTreeMap<usize, u64>,
    /// A number for which net each pad is on.
    wiring: u64,
    /// The moves worth trying on it, worked out by the first child of it.
    moves: OnceLock<Vec<Move>>,
}

impl Member {
    fn new(board: Try) -> Self {
        let own = breed::loose_by_net(&board);
        let mut lies = lies(&board, &own);
        let mut wiring = 0u64;
        for (i, pad) in board.copper.pads.iter().enumerate() {
            let mut hash = Fnv::new();
            hash.eat(u64::MAX - 1);
            hash.eat(i as u64);
            if let Some(net) = pad.net {
                let sum = lies.entry(net).or_default();
                *sum = sum.wrapping_add(hash.finish());
            }
            hash.eat(pad.net.map_or(u64::MAX, |n| n as u64));
            wiring = wiring.wrapping_add(hash.finish());
        }
        Self {
            board,
            own,
            lies,
            wiring,
            moves: OnceLock::new(),
        }
    }

    /// How many nets lie differently on `other`.
    fn apart(&self, other: &Self) -> usize {
        let nets: HashSet<&usize> = self.lies.keys().chain(other.lies.keys()).collect();
        nets.into_iter()
            .filter(|n| self.lies.get(n) != other.lies.get(n))
            .count()
    }

    /// The swaps in force, in the order made: the same one twice is none.
    fn swapped(&self) -> Vec<&Swap> {
        let mut out: Vec<&Swap> = Vec::new();
        for swap in &self.board.swaps {
            match out.iter().position(|s| s.key() == swap.key()) {
                Some(i) => drop(out.remove(i)),
                None => out.push(swap),
            }
        }
        out
    }
}

/// A number for each net's loose copper, the same whatever order it's in.
fn lies(on: &Try, own: &BTreeMap<usize, Own>) -> BTreeMap<usize, u64> {
    let mut of: HashMap<Uuid, u64> = HashMap::new();
    for track in &on.copper.tracks {
        let mut hash = Fnv::new();
        hash.eat(u64::from(track.layer.depth()));
        for p in &track.points {
            hash.eat_mm(p.x);
            hash.eat_mm(p.y);
        }
        of.insert(track.id, hash.finish());
    }
    for via in &on.copper.vias {
        let mut hash = Fnv::new();
        hash.eat(u64::MAX);
        hash.eat_mm(via.at.x);
        hash.eat_mm(via.at.y);
        of.insert(via.id, hash.finish());
    }
    own.iter()
        .map(|(net, own)| {
            let all = own.ids.iter().filter_map(|id| of.get(id));
            (*net, all.fold(0u64, |sum, h| sum.wrapping_add(*h)))
        })
        .collect()
}

/// The work was stopped.
struct Stopped;

/// A child drawn: what to make it from, and the chance for the rest.
#[derive(Clone)]
struct Child {
    of: Arc<Member>,
    how: How,
    seed: u64,
}

#[derive(Clone)]
enum How {
    /// What `of` leaves open routed by this engine.
    Open(&'static dyn RouteEngine),
    /// `of` with something of another's.
    Cross(Arc<Member>),
    /// `of` with a move made.
    Change,
}

/// Where a child made is put for whoever judges it: nothing when there was
/// nothing to try.
type Made = Arc<Mutex<Option<Member>>>;

/// The boards of a run, and all it needs to carry on.
#[derive(Clone)]
pub struct Population {
    boards: Vec<Arc<Member>>,
    best: Arc<Member>,
    before: BoardScore,
    random: Random,
    /// The children drawn and not judged, in order.
    drawn: VecDeque<Child>,
    /// Children in a row that took no board's place.
    idle: usize,
    routings: usize,
    tries: usize,
    /// How many children are drawn before the first of them is judged.
    ahead: usize,
}

/// `ask`'s boards bred (see the module notes); `None` without one. `go_on` is called after each connection routed and each child, and
/// stops the work when it says no, the best so far kept; `found` hears of
/// each new best board.
pub fn breed(
    ask: Breed<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
) -> Option<Bred> {
    breed_on(threads(), ask, go_on, found, &mut |_| {})
}

/// [`breed`] on at most `threads`; `kept` hears the population after each
/// child judged, to carry on from.
pub(super) fn breed_on(
    threads: usize,
    ask: Breed<'_>,
    go_on: &mut dyn FnMut() -> bool,
    found: &mut dyn FnMut(&Improved),
    kept: &mut dyn FnMut(&Population),
) -> Option<Bred> {
    let whole = Whole::scoped(ask.drawing, ask.footprints, ask.scope)?;
    let mut now = match ask.from {
        Some(from) => from.clone(),
        None => {
            let ahead = tuning::current().breed.ahead;
            Population::new(ask.starts, ask.engines, &whole, ahead)?
        }
    };
    let limits = &tuning::current().breed;
    let ahead = now.ahead;
    let had = now.before.broken;
    // One for each thread at work, as each keeps its last fills.
    let wholes = Mutex::new(vec![whole]);
    let work = |(child, made): (Child, Made), _: &(dyn Fn() -> bool + Sync), hear: &mut Hear| {
        let idle = lock(&wholes).pop();
        let whole = idle.or_else(|| Whole::scoped(ask.drawing, ask.footprints, ask.scope));
        let Some(whole) = whole else {
            return false;
        };
        let mut maker = Maker {
            engines: ask.engines,
            whole: &whole,
            had,
            random: Random(child.seed),
            go_on: &mut || hear(Event::Step { last: false }),
        };
        let out = maker.make(&child);
        lock(&wholes).push(whole);
        let Ok(out) = out else {
            return false;
        };
        *lock(&made) = out.map(Member::new);
        // A child that routes nothing still counts.
        hear(Event::Step { last: true })
    };
    let stopped = with_crew(threads.min(ahead), &work, |crew| {
        let mut running = VecDeque::new();
        loop {
            if now.idle >= limits.patience {
                return false;
            }
            if now.routings >= ask.budget {
                return true;
            }
            while now.drawn.len() < ahead {
                let child = now.draw(ask.cross);
                now.drawn.push_back(child);
            }
            for child in now.drawn.iter().skip(running.len()) {
                let made = Made::default();
                let stage = crew.start((child.clone(), made.clone()));
                running.push_back((stage, made));
            }
            let Some((stage, made)) = running.pop_front() else {
                return false;
            };
            let mut steps = 0;
            let ended = crew.follow(stage, &mut |_| {
                steps += 1;
                go_on()
            });
            if !ended {
                // It's made again when this is carried on.
                return true;
            }
            now.drawn.pop_front();
            now.routings += steps;
            let child = lock(&made).take();
            now.tries += usize::from(child.is_some());
            let taken = child.is_some_and(|child| now.take(child, found));
            now.idle = if taken { 0 } else { now.idle + 1 };
            kept(&now);
        }
    });
    let mut improved = now.improved();
    improved.stopped = stopped;
    Some(Bred {
        improved,
        population: now,
    })
}

impl Population {
    /// The best of `starts`, each unlike the others; first of all, what the
    /// best leaves open is routed by each of `engines`, as Improve does.
    /// `ahead` children are drawn before the first of them is judged.
    pub(super) fn new(
        starts: &[Start],
        engines: &[&'static dyn RouteEngine],
        whole: &Whole,
        ahead: usize,
    ) -> Option<Self> {
        let board = |s: &Start| {
            let Start {
                drawing,
                swaps,
                steps,
            } = s.clone();
            Try::new(whole, drawing, swaps, steps)
        };
        let mut ways: Vec<Try> = starts.iter().map(board).collect();
        ways.sort_by(|a, b| a.score.cost().compare(&b.score.cost()));
        let mut marks = HashSet::new();
        ways.retain(|way| marks.insert(way.mark));
        ways.truncate(tuning::current().breed.boards.max(1));
        let boards: Vec<_> = ways.into_iter().map(|w| Arc::new(Member::new(w))).collect();
        let best = boards.first()?.clone();
        let mut random = Random(best.board.mark ^ tuning::current().breed.seed);
        let open = !best.board.open.is_empty();
        let engines = engines.iter().filter(|_| open);
        let drawn = engines.map(|engine| Child {
            of: best.clone(),
            how: How::Open(*engine),
            seed: random.draw(),
        });
        Some(Self {
            drawn: drawn.collect(),
            before: best.board.score,
            best,
            boards,
            random,
            idle: 0,
            routings: 0,
            tries: 0,
            ahead: ahead.max(1),
        })
    }

    /// Of the nets of two boards, the share that lie differently, over
    /// every two; 0 when the boards are all one.
    pub fn variety(&self) -> f64 {
        let mut shares = Vec::new();
        for (i, a) in self.boards.iter().enumerate() {
            for b in &self.boards[i + 1..] {
                shares.push(a.apart(b) as f64 / a.lies.len().max(1) as f64);
            }
        }
        shares.iter().sum::<f64>() / shares.len().max(1) as f64
    }

    /// The next child.
    fn draw(&mut self, cross: bool) -> Child {
        let a = self.parent();
        let share = tuning::current().breed.share;
        let how = if cross && self.boards.len() > 1 && self.random.unit() < share {
            let other = self.random.below(self.boards.len() as u64 - 1) as usize;
            let b = if other >= a { other + 1 } else { other };
            How::Cross(self.boards[b].clone())
        } else {
            How::Change
        };
        Child {
            of: self.boards[a].clone(),
            how,
            seed: self.random.draw(),
        }
    }

    /// The better of two boards drawn at random.
    fn parent(&mut self) -> usize {
        let n = self.boards.len() as u64;
        let (a, b) = (self.random.below(n) as usize, self.random.below(n) as usize);
        match beats(&self.boards[b].board.score, &self.boards[a].board.score) {
            true => b,
            false => a,
        }
    }

    /// Put `child` where the board most like it is, if it's better than
    /// that one, or beside the rest while there's room. Whether it was.
    fn take(&mut self, child: Member, found: &mut dyn FnMut(&Improved)) -> bool {
        if self.boards.iter().any(|m| m.board.mark == child.board.mark) {
            return false;
        }
        let child = Arc::new(child);
        if beats(&child.board.score, &self.best.board.score) {
            self.best = child.clone();
            found(&self.improved());
        }
        if self.boards.len() < tuning::current().breed.boards {
            self.boards.push(child);
            return true;
        }
        let like = (0..self.boards.len()).min_by_key(|&i| self.boards[i].apart(&child));
        match like {
            Some(i) if beats(&child.board.score, &self.boards[i].board.score) => {
                self.boards[i] = child;
                true
            }
            _ => false,
        }
    }

    /// Connections routed so far.
    pub(super) fn routings(&self) -> usize {
        self.routings
    }

    pub(super) fn improved(&self) -> Improved {
        let best = &self.best.board;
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

/// Makes one child, on whichever thread.
struct Maker<'a, 'b> {
    engines: &'a [&'static dyn RouteEngine],
    whole: &'a Whole<'a>,
    /// The rules the best way broke.
    had: usize,
    random: Random,
    go_on: &'b mut dyn FnMut() -> bool,
}

impl Maker<'_, '_> {
    fn make(&mut self, child: &Child) -> Result<Option<Try>, Stopped> {
        let of = &child.of;
        let made = match &child.how {
            How::Open(engine) => {
                let now = &of.board;
                let drawing = now.drawing.clone();
                let step = "Route what's open";
                return self
                    .mend(now, drawing, &now.open, *engine, &[], step)
                    .map(Some);
            }
            How::Cross(with) if with.wiring == of.wiring => self.cross(of, with)?,
            How::Cross(with) => self.swap_as(of, with)?,
            How::Change => None,
        };
        match made {
            Some(made) => Ok(Some(made)),
            None => self.change(of),
        }
    }

    fn engine(&mut self) -> Option<&'static dyn RouteEngine> {
        self.random.pick(self.engines).copied()
    }

    /// `one` with a net of `two`'s: one a connection open in it is on that
    /// `two` joins, or else one they lay differently. `None` when the two
    /// lay everything alike.
    fn cross(&mut self, one: &Member, two: &Member) -> Result<Option<Try>, Stopped> {
        let now = &one.board;
        let mut nets: Vec<usize> = now
            .open
            .iter()
            .filter(|(from, to)| breed::joins(&two.board, from, to))
            .filter_map(|(from, _)| breed::net_of(now, from))
            .collect();
        nets.sort_unstable();
        nets.dedup();
        if nets.is_empty() {
            let differs = |n: &&usize| one.lies.get(n) != two.lies.get(n);
            nets = two.own.keys().filter(differs).copied().collect();
        }
        let kept = breed::many_pads(now);
        nets.retain(|n| !kept.contains(n));
        let Some(net) = self.random.pick(&nets).copied() else {
            return Ok(None);
        };
        let Some(engine) = self.engine() else {
            return Ok(None);
        };
        let nets = breed::with_near(&two.own, net, &kept);
        let (drawing, freed) = breed::crossed(self.whole, now, &two.board, &nets);
        let m = Move::rerouting(HashSet::new(), None);
        let wanted = moves::wanted(&drawing, &m, self.whole, &now.open, &freed);
        self.mend(now, drawing, &wanted, engine, &[], "Cross two boards")
            .map(Some)
    }

    /// `one` with a swap made that `two` has and it hasn't.
    fn swap_as(&mut self, one: &Member, two: &Member) -> Result<Option<Try>, Stopped> {
        let has: HashSet<String> = one.swapped().iter().map(|s| s.key()).collect();
        // In the order made, not by key: keys hold ids.
        let mut lacks = two.swapped();
        lacks.retain(|swap| !has.contains(&swap.key()));
        let Some(swap) = self.random.pick(&lacks) else {
            return Ok(None);
        };
        let text = swaps::short(&one.board.drawing, swap);
        let m = Move::swapping(vec![(*swap).clone()], text);
        self.moved(one, &m)
    }

    /// `of` with one of Improve's moves made.
    fn change(&mut self, of: &Member) -> Result<Option<Try>, Stopped> {
        let all = of
            .moves
            .get_or_init(|| moves::of(&of.board, self.whole, true));
        let (swaps, reroutes): (Vec<&Move>, Vec<&Move>) =
            all.iter().partition(|m| !m.swaps.is_empty());
        let share = tuning::current().breed.swaps;
        let from = match !swaps.is_empty() && (reroutes.is_empty() || self.random.unit() < share) {
            true => swaps,
            false => reroutes,
        };
        match self.random.pick(&from) {
            Some(m) => self.moved(of, m),
            None => Ok(None),
        }
    }

    /// `of` with `m` made, and what it opened routed; `None` when it can't
    /// be made.
    fn moved(&mut self, of: &Member, m: &Move) -> Result<Option<Try>, Stopped> {
        let now = &of.board;
        let Some(engine) = self.engine() else {
            return Ok(None);
        };
        let mut drawing = now.drawing.clone();
        let Some(freed) = moves::take_up(&mut drawing, m, self.whole, now) else {
            return Ok(None);
        };
        let wanted = moves::wanted(&drawing, m, self.whole, &now.open, &freed);
        self.mend(now, drawing, &wanted, engine, &m.swaps, &m.text)
            .map(Some)
    }

    /// `drawing`, made from `now` by `step`, with `wanted` routed.
    fn mend(
        &mut self,
        now: &Try,
        drawing: Drawing,
        wanted: &[(End, End)],
        engine: &'static dyn RouteEngine,
        swaps: &[Swap],
        step: &str,
    ) -> Result<Try, Stopped> {
        let made = breed::mended(self.whole, self.had, drawing, wanted, engine, self.go_on);
        let mut made = made.ok_or(Stopped)?;
        made.swaps = now.swaps.iter().chain(swaps).cloned().collect();
        made.steps = now.steps.clone();
        made.steps.push(step.to_string());
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Page;
    use crate::Board;

    #[test]
    fn swaps_in_force_are_in_the_order_made_whatever_their_ids() {
        let page = Page {
            board: Some(Board::default()),
            ..Page::default()
        };
        let drawing = Drawing {
            pages: vec![page],
            ..Drawing::default()
        };
        let footprints = HashMap::new();
        let whole = Whole::new(&drawing, &footprints).unwrap();
        let swap = |id: u128, a: i32, b: i32| Swap::Pins {
            group: Uuid::from_u128(id),
            a,
            b,
        };
        // The second is undone by the fourth, its pins the other way round.
        let made = vec![
            swap(9, 1, 2),
            swap(5, 1, 2),
            swap(1, 1, 2),
            swap(5, 2, 1),
            swap(4, 1, 2),
        ];
        let member = Member::new(Try::new(&whole, drawing, made, Vec::new()));
        let left: Vec<Swap> = member.swapped().into_iter().cloned().collect();
        assert_eq!(left, [swap(9, 1, 2), swap(1, 1, 2), swap(4, 1, 2)]);
    }
}
