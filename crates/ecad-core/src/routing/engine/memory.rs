//! Searches that found no way, remembered (`tuning.memory.kept`): asked the same again, the same is said without searching,
//! until copper near enough to matter has changed. What's remembered is
//! what the search would say, so the copper laid is the same with it as
//! without; only the time differs.
//!
//! A search is known by its ends, net, width, via and gaps ([`Key`]), on a board
//! whose rules, outline and keep-outs are the same ([`Ground`]). What it
//! went by is the copper: the board's then is kept as [`Marks`], which are
//! set beside those of the board now. Maze reads the copper only near the
//! cells it comes to, and notes which those are ([`Seen`]): with none of
//! the copper that differs near them, it would go just the same. The
//! topological map is made of all the copper at once, so there nothing may
//! differ.
//!
//! One memory serves every thread. Which of them finds what there first
//! changes how long a run takes, never what comes out.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::maze::Window;
use super::Job;
use crate::band::Style;
use crate::copper_index::Marks;
use crate::fast_hash::FastMap;
use crate::geometry::{Pt, Rect};
use crate::keepout::Keepout;
use crate::request::Setup;
use crate::rules::NetLimits;
use crate::threads::lock;
use crate::topo::{Map, NoWay, Steer};
use crate::tuning;

/// How many cells across the squares are that a search's cells are noted in.
const SQUARE: usize = 4;

/// Which finder searched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum By {
    Topo,
    Maze { prefer: bool },
}

/// What was asked, lengths as their bits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    by: By,
    ends: [(u64, u64, u32); 2],
    net: Option<usize>,
    half: u64,
    /// The via's diameter and hole: a connection may be tried with two.
    via: (u64, u64),
    /// The share of its gap it leaves tracks and vias ([`Router::relaxed`]):
    /// no way by the real rules may be one with less.
    ///
    /// [`Router::relaxed`]: crate::route::Router::relaxed
    share: u64,
    /// The gap a via leaves its own net's pads, for the same reason
    /// ([`Router::crowding`]).
    ///
    /// [`Router::crowding`]: crate::route::Router::crowding
    pad_gap: u64,
    square: bool,
}

/// What a search goes by besides the copper: all of a board that routing
/// doesn't change.
#[derive(Clone, Debug, PartialEq)]
struct Ground {
    limits: NetLimits,
    setup: Setup,
    keepouts: Vec<Keepout>,
    vias_in_pads: bool,
}

impl Ground {
    fn is_of(&self, job: &Job) -> bool {
        let copper = job.router.copper();
        self.vias_in_pads == copper.vias_in_pads
            && self.setup == any_via(job.setup)
            && self.keepouts == copper.keepouts
            && self.limits == *job.router.limits()
    }

    fn of(job: &Job) -> Self {
        let copper = job.router.copper();
        Self {
            limits: job.router.limits().clone(),
            setup: any_via(job.setup),
            keepouts: copper.keepouts.clone(),
            vias_in_pads: copper.vias_in_pads,
        }
    }
}

/// `setup` but for its via, which is each search's own ([`Key`]).
fn any_via(setup: &Setup) -> Setup {
    Setup {
        via: (0.0, 0.0),
        ..setup.clone()
    }
}

/// The cells of one window a search came to, in squares of [`SQUARE`].
#[derive(Clone, Debug)]
pub(super) struct Seen {
    origin: Pt,
    pitch: f64,
    across: usize,
    /// None when nothing's being noted.
    squares: Vec<bool>,
}

impl Seen {
    /// Nothing seen yet of `window`; nothing will be noted unless a search is
    /// being [`remembered`].
    pub(super) fn new(window: &Window) -> Self {
        let on = NOTING.with_borrow(Option::is_some);
        let across = window.nx().div_ceil(SQUARE);
        let down = window.ny().div_ceil(SQUARE);
        Self {
            origin: window.at((0, 0)),
            pitch: window.pitch(),
            across,
            squares: vec![false; if on { across * down } else { 0 }],
        }
    }

    /// The search came to `cell`, on any layer: it goes by the copper near
    /// it and the cells beside it.
    pub(super) fn note(&mut self, cell: (usize, usize)) {
        let at = cell.1 / SQUARE * self.across + cell.0 / SQUARE;
        if let Some(square) = self.squares.get_mut(at) {
            *square = true;
        }
    }

    /// Whether anything in `area` may be within `reach` of a cell noted, or
    /// of one beside it.
    fn near(&self, area: Rect, reach: f64) -> bool {
        let down = self.squares.len() / self.across.max(1);
        let area = area.inset(reach + 2.0 * self.pitch);
        let size = self.pitch * SQUARE as f64;
        let place = |v: f64| (v / size).floor();
        let (x0, x1) = (
            place(area.min_x() - self.origin.x).max(0.0),
            place(area.max_x() - self.origin.x),
        );
        let (y0, y1) = (
            place(area.min_y() - self.origin.y).max(0.0),
            place(area.max_y() - self.origin.y),
        );
        if x1 < 0.0 || y1 < 0.0 {
            return false;
        }
        let (x0, x1) = (x0 as usize, (x1 as usize + 1).min(self.across));
        let (y0, y1) = (y0 as usize, (y1 as usize + 1).min(down));
        x0 < x1 && (y0..y1).any(|y| self.squares[y * self.across..][x0..x1].contains(&true))
    }
}

/// What a search under way has gone by.
#[derive(Clone, Debug)]
enum Read {
    /// The copper near these.
    Near(Vec<Seen>),
    /// All of it, as far as is known.
    All,
}

thread_local! {
    /// What the search being remembered on this thread has read so far.
    static NOTING: RefCell<Option<Read>> = const { RefCell::new(None) };
}

thread_local! {
    /// Whether this thread has been told a search's end from memory, and has
    /// made one, since [`all_remembered`] was last asked.
    static TOLD: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

/// Whether all that this thread searched for since this was last asked was
/// remembered to have no way, and there was some.
pub fn all_remembered() -> bool {
    matches!(TOLD.take(), (true, false))
}

/// A search on the grid is over: with no way, having seen `seen`; or with
/// one (`None`), and what's then made of it goes by more.
pub(super) fn searched(seen: Option<Seen>) {
    NOTING.with_borrow_mut(|noting| match (noting.as_mut(), seen) {
        (Some(Read::Near(all)), Some(seen)) => all.push(seen),
        (Some(read), None) => *read = Read::All,
        _ => {}
    });
}

/// A search that found no way.
#[derive(Clone)]
struct Failed {
    /// The copper it was made round.
    copper: Arc<Marks>,
    read: Arc<Read>,
    no: NoWay,
}

impl Failed {
    /// Whether a search round `now` would go just as it did, with copper
    /// counting `reach` from its edge.
    fn holds(&self, now: &Arc<Marks>, reach: f64) -> bool {
        if Arc::ptr_eq(&self.copper, now) || self.copper.same_in_order(now) {
            return true;
        }
        match &*self.read {
            Read::All => false,
            Read::Near(seen) => self
                .copper
                .differ(now, |area| !seen.iter().any(|seen| seen.near(area, reach))),
        }
    }
}

#[derive(Default)]
struct Memory {
    ground: Option<Arc<Ground>>,
    failed: FastMap<Key, VecDeque<Failed>>,
    /// Whose each is, the oldest first.
    order: VecDeque<Key>,
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);

impl Memory {
    fn put(&mut self, key: Key, failed: Failed, kept: usize) {
        self.failed
            .entry(key.clone())
            .or_default()
            .push_back(failed);
        self.order.push_back(key);
        while self.order.len() > kept {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(of) = self.failed.get_mut(&old) {
                of.pop_front();
                if of.is_empty() {
                    self.failed.remove(&old);
                }
            }
        }
    }
}

/// What `search` finds, from `from` to `to` across `map`; or, when it's
/// remembered to find no way, that, and `search` isn't made.
pub(super) fn remembered<T>(
    by: By,
    (job, map): (&Job, &Map),
    (from, to): ((Pt, u32), (Pt, u32)),
    steer: Steer<'_>,
    search: impl FnOnce() -> Result<T, NoWay>,
) -> Result<T, NoWay> {
    let kept = tuning::current().memory.kept;
    remembered_in((&MEMORY, kept), by, (job, map), (from, to), steer, search)
}

/// [`remembered`] in `store`, which keeps `kept` at most.
fn remembered_in<T>(
    (store, kept): (&Mutex<Option<Memory>>, usize),
    by: By,
    (job, map): (&Job, &Map),
    (from, to): ((Pt, u32), (Pt, u32)),
    steer: Steer<'_>,
    search: impl FnOnce() -> Result<T, NoWay>,
) -> Result<T, NoWay> {
    let steered = steer.guide.is_some() || steer.paint.is_some() || steer.demand.is_some();
    if kept == 0 || steered {
        return search();
    }
    let Some(marks) = job.router.marks() else {
        return search();
    };
    let start = map.start();
    let end = |(p, layers): (Pt, u32)| (p.x.to_bits(), p.y.to_bits(), layers);
    let key = Key {
        by,
        ends: [end(from), end(to)],
        net: start.net,
        half: map.half().to_bits(),
        via: (job.setup.via.0.to_bits(), job.setup.via.1.to_bits()),
        share: job.router.share().to_bits(),
        pad_gap: job.router.pad_gap().to_bits(),
        square: start
            .net
            .is_some_and(|net| (job.style_of)(net) == Style::Square),
    };
    let (ground, before) = {
        let mut memory = lock(store);
        let memory = memory.get_or_insert_with(Memory::default);
        let ground = match memory.ground.clone().filter(|g| g.is_of(job)) {
            Some(ground) => ground,
            None => {
                let ground = Arc::new(Ground::of(job));
                *memory = Memory {
                    ground: Some(ground.clone()),
                    ..Memory::default()
                };
                ground
            }
        };
        let before: Vec<Failed> = memory
            .failed
            .get(&key)
            .map(|of| of.iter().rev().cloned().collect())
            .unwrap_or_default();
        (ground, before)
    };
    let limits = job.router.limits();
    let gap = limits.widest_gap().max(limits.fab.hole_gap);
    let reach = gap + map.half().max(job.setup.via.0 / 2.0);
    if let Some(failed) = before.into_iter().find(|f| f.holds(&marks, reach)) {
        TOLD.set((true, TOLD.get().1));
        return Err(failed.no);
    }
    TOLD.set((TOLD.get().0, true));
    let read = match by {
        By::Topo => Read::All,
        By::Maze { .. } => Read::Near(Vec::new()),
    };
    NOTING.set(Some(read));
    let found = search();
    let read = NOTING.take();
    if let (Err(no), Some(read)) = (&found, read) {
        let failed = Failed {
            copper: marks,
            read: Arc::new(read),
            no: no.clone(),
        };
        let mut memory = lock(store);
        if let Some(memory) = memory.as_mut() {
            // Another board's may have been begun meanwhile.
            if memory
                .ground
                .as_ref()
                .is_some_and(|g| Arc::ptr_eq(g, &ground))
            {
                memory.put(key, failed, kept);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{CopperLayer, Track, Via};
    use crate::engine::MazeFinder;
    use crate::route::Router;
    use crate::rules::FabLimits;
    use crate::test_copper::{copper, pad};

    const ENDS: [Pt; 2] = [Pt { x: 0.0, y: 0.0 }, Pt { x: 12.0, y: 0.0 }];

    fn setup() -> Setup {
        let (lo, hi) = (-4.0, 30.0);
        Setup {
            outline: vec![
                Pt::new(lo, lo),
                Pt::new(hi, lo),
                Pt::new(hi, 4.0),
                Pt::new(lo, 4.0),
            ]
            .into(),
            stack: vec![CopperLayer::Top, CopperLayer::Bottom],
            track_width: 0.2,
            via: (0.6, 0.3),
        }
    }

    /// Two pads to join, with `walls` of another net's (a pad off to the
    /// side) on the board.
    fn board(walls: &[Track], vias: &[Via]) -> Router {
        let pads = vec![
            pad("R1", ENDS[0].x, ENDS[0].y, 0),
            pad("R2", ENDS[1].x, ENDS[1].y, 0),
            pad("U1", 15.0, 3.0, 1),
        ];
        let mut router = Router::from_parts(
            copper(pads, Vec::new(), Vec::new()),
            NetLimits::uniform(0.2, FabLimits::default()),
            vec!["GND".into(), "+3V3".into()],
        );
        router.add(walls, vias, 2);
        router.refile();
        router
    }

    /// Maze's answer on `router`: searched for, and by way of `store`; and
    /// whether that searched.
    fn both(store: &Mutex<Option<Memory>>, router: &Router) -> ([Result<(), NoWay>; 2], bool) {
        let setup = setup();
        let style_of = |_| Style::Diagonal;
        let job = Job {
            router,
            setup: &setup,
            style_of: &style_of,
        };
        let start = router.start_at(ENDS[0], CopperLayer::Top);
        let map = Map::when_needed(start, 0.1, 0.6, &setup.outline, &setup.stack);
        let ends = ((ENDS[0], 1), (ENDS[1], 1));
        let steer = Steer::default();
        let maze = MazeFinder { prefer: false };
        let find = || maze.look(&job, &map, ends.0, ends.1, steer).map(|_| ());
        let mut searched = false;
        let by = By::Maze { prefer: false };
        let told = remembered_in((store, 50), by, (&job, &map), ends, steer, || {
            searched = true;
            find()
        });
        ([find(), told], searched)
    }

    fn wall(x: f64, from: f64, to: f64, layer: CopperLayer) -> Track {
        Track::new(layer, 0.2, vec![Pt::new(x, from), Pt::new(x, to)])
    }

    /// A box round the first pad on both layers.
    fn boxed_in() -> [Track; 2] {
        [CopperLayer::Top, CopperLayer::Bottom].map(|layer| {
            let corners = [
                (-2.0, -2.0),
                (2.0, -2.0),
                (2.0, 2.0),
                (-2.0, 2.0),
                (-2.0, -2.0),
            ];
            let points = corners.map(|(x, y)| Pt::new(x, y)).to_vec();
            Track::new(layer, 0.2, points)
        })
    }

    #[test]
    fn a_search_is_made_again_only_once_copper_near_it_changes() {
        let store = Mutex::new(None);
        let walls = boxed_in();
        let ([truth, told], searched) = both(&store, &board(&walls, &[]));
        assert!(searched && truth.is_err());
        assert_eq!(truth, told);
        // The same again, and with copper far outside the box.
        assert!(!both(&store, &board(&walls, &[])).1);
        let far = wall(27.0, -1.0, 1.0, CopperLayer::Top);
        let more = [walls[0].clone(), walls[1].clone(), far];
        let ([truth, told], searched) = both(&store, &board(&more, &[]));
        assert!(!searched);
        assert_eq!(truth, told);
        // Copper in the box, then the box opened.
        let inside = wall(1.0, -0.5, 0.5, CopperLayer::Bottom);
        let more = [walls[0].clone(), walls[1].clone(), inside];
        assert!(both(&store, &board(&more, &[])).1);
        let ([truth, told], searched) = both(&store, &board(&walls[1..], &[]));
        assert!(searched && truth.is_ok() && told.is_ok());
    }

    #[test]
    fn no_way_by_the_real_rules_isnt_told_of_smaller_gaps() {
        let store = Mutex::new(None);
        // Walls on both layers with a way between too narrow for the rules.
        let walls: Vec<Track> = [CopperLayer::Top, CopperLayer::Bottom]
            .into_iter()
            .flat_map(|layer| [wall(6.0, -4.0, -0.25, layer), wall(6.0, 0.25, 4.0, layer)])
            .collect();
        let strict = board(&walls, &[]);
        let ([truth, told], _) = both(&store, &strict);
        assert!(truth.is_err() && told.is_err());
        let ([truth, told], searched) = both(&store, &strict.relaxed(0.0));
        assert!(searched && truth.is_ok() && told.is_ok());
        // And the real rules' answer is still remembered.
        assert!(!both(&store, &strict).1);
    }

    #[test]
    fn what_is_told_is_what_a_search_would_say() {
        let store = Mutex::new(None);
        let mut seed = 11u64;
        let mut chance = move |most: f64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64 * most
        };
        let mut walls: Vec<Track> = Vec::new();
        let mut vias: Vec<Via> = Vec::new();
        let (mut told_of, mut failed) = (0, 0);
        for _ in 0..250 {
            // A board with one end boxed in now and then, a piece of copper put or taken each time.
            if walls.len() > 26 {
                let gone = chance(walls.len() as f64) as usize;
                walls.swap_remove(gone);
            } else {
                let layer = [CopperLayer::Top, CopperLayer::Bottom][chance(2.0) as usize];
                let (x, y) = (1.0 + chance(27.0), -4.0 + chance(4.0));
                walls.push(wall(x, y, y + 5.0, layer));
            }
            if vias.len() > 3 {
                vias.remove(0);
            } else if chance(1.0) < 0.2 {
                let at = Pt::new(1.0 + chance(27.0), -3.0 + chance(6.0));
                vias.push(Via {
                    id: uuid::Uuid::new_v4(),
                    at,
                    diameter: 0.6,
                    drill: 0.3,
                    span: None,
                    net: None,
                });
            }
            let mut all = walls.clone();
            if chance(1.0) < 0.6 {
                all.extend(boxed_in());
            }
            let ([truth, told], searched) = both(&store, &board(&all, &vias));
            assert_eq!(truth, told);
            failed += usize::from(truth.is_err());
            told_of += usize::from(!searched);
        }
        assert!(told_of > 10 && told_of < failed, "{told_of} of {failed}");
    }
}
