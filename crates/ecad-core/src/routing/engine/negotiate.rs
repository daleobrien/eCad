//! PathFinder (R13): every connection routed on Maze's grid at once, with
//! negotiated congestion. Ways may share room at a price, and the price
//! rises each round where they do, until none does or the rounds run out.
//!
//! Congestion is kept on one grid over the whole board: a history, shared
//! by every connection, of where ways kept meeting; and marks, one set for
//! each kind of lane (its half width, its net's gap, its pair partner),
//! counting the other ways too close for a centreline of that kind. Each
//! connection's blocked cells are its own, as Maze makes them, on its part
//! of the same grid. The rounds never change the board: the ways found are
//! laid afterwards ([`crate::suggest::suggest_negotiated`]).

use super::maze::{blocked_for, find_path, no_vias, runs_of, Steps, Toll, Window, NO_WAY};
use super::small_via::may_give;
use super::stage::Aim;
use super::{Job, Run};
use crate::geometry::{Geometry, Pt};
use crate::laid::Laying;
use crate::request::{diagnose, Request, Why};
use crate::rules::via_drill;
use crate::rules::NetLimits;
use crate::topo::NoWay;
use crate::tuning;

/// The most kinds of lane given their own marks.
const MARK_KEYS: usize = 8;

/// One connection to route, and another way to make it that the rounds
/// can't move (through its pour: the most a way on the grid may cost, as
/// `pour_link::cost` counts, to go before it, and its copper), if there is
/// one.
pub struct Ask {
    pub request: Request,
    pub pour: Option<(f64, Laying)>,
}

/// Where a way shares room with other nets' ways.
#[derive(Clone, Debug, PartialEq)]
pub struct Fight {
    /// The first place on the way, board millimetres.
    pub at: Pt,
    /// The nets of the ways it shares room with, sorted, each once.
    pub nets: Vec<usize>,
}

/// What the rounds found for one connection.
#[derive(Clone, Debug, PartialEq)]
pub enum Settled {
    /// A way on the grid, layer by layer, and where it still shares room
    /// with other nets' ways, if it does.
    Way {
        runs: Vec<Run>,
        fight: Option<Fight>,
    },
    /// Its way on the grid costs as much as it may, or more: made through the
    /// pour, its stubs' room held from round 1 on.
    Pour,
    /// No way on the grid even with the board to itself, and no pour.
    None(Why),
}

/// What the rounds found.
#[derive(Clone, Debug, PartialEq)]
pub struct Rounds {
    /// One for each ask, in order.
    pub settled: Vec<Settled>,
    /// How many rounds ran.
    pub rounds: usize,
    /// How many ways still fought in the round kept.
    pub fighting: usize,
    /// How many fought after each round, first to last: for the tests and
    /// for tuning.
    pub fights: Vec<usize>,
}

/// A kind of lane: its half width, its net's gap, and its differential
/// pair's other net. Lanes with equal keys share marks.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) struct Key {
    pub half: f64,
    pub gap: f64,
    pub partner: Option<usize>,
}

/// What a lane stamped, per key: the board states it marked in `marks`
/// and the board cells in `via_marks`, each sorted, each once.
pub(super) type Marked = Vec<(Vec<u32>, Vec<u32>)>;

/// The congestion on the whole board.
pub(super) struct Crowd {
    /// The lattice every lane's part is cut from.
    pub board: Window,
    layers: usize,
    pub keys: Vec<Key>,
    /// Per key, how many other lanes are too close for a centreline of
    /// that key, by board state (`k * board.cells() + cell`).
    pub marks: Vec<Vec<u8>>,
    /// Per key, the same for a via, by board cell (a via goes through
    /// every layer).
    pub via_marks: Vec<Vec<u8>>,
    /// How much each board state has been over-used, shared by every key.
    history: Vec<f32>,
}

/// A piece of copper a lane stamps: a track piece (from, to, half its
/// width) on stack layer `Some(k)`, or a via (at, at, its radius) on
/// every layer with `None`.
type Piece = (Option<usize>, Pt, Pt, f64);

impl Crowd {
    pub(super) fn new(board: Window, layers: usize, keys: Vec<Key>) -> Crowd {
        let cells = board.cells();
        Crowd {
            marks: keys.iter().map(|_| vec![0; layers * cells]).collect(),
            via_marks: keys.iter().map(|_| vec![0; cells]).collect(),
            history: vec![0.0; layers * cells],
            board,
            layers,
            keys,
        }
    }

    /// What a lane of net `net`, `half` its width either side, marks along
    /// `path` (board states), its vias `via_radius` round.
    pub(super) fn stamps(
        &self,
        limits: &NetLimits,
        via_radius: f64,
        net: Option<usize>,
        half: f64,
        path: &[usize],
    ) -> Marked {
        let cells = self.board.cells();
        let mut pieces: Vec<Piece> = Vec::new();
        for (i, &s) in path.iter().enumerate() {
            let p = self.board.at(self.board.cell(s % cells));
            pieces.push((Some(s / cells), p, p, half));
            if let Some(&t) = path.get(i + 1) {
                if t % cells == s % cells && t != s {
                    pieces.push((None, p, p, via_radius));
                }
            }
        }
        self.stamp_pieces(limits, via_radius, net, &pieces)
    }

    /// What `laying` (copper of net `net` on layers `stack`) marks: its
    /// tracks by their own half widths, its vias by their own radius.
    fn stamps_laying(
        &self,
        limits: &NetLimits,
        via_radius: f64,
        net: Option<usize>,
        laying: &Laying,
        stack: &[crate::board::CopperLayer],
    ) -> Marked {
        let mut pieces: Vec<Piece> = Vec::new();
        for track in &laying.tracks {
            let Some(k) = stack.iter().position(|l| *l == track.layer) else {
                continue;
            };
            for w in track.points.windows(2) {
                pieces.push((Some(k), w[0], w[1], track.width / 2.0));
            }
        }
        for via in &laying.vias {
            pieces.push((None, via.at, via.at, via.diameter / 2.0));
        }
        self.stamp_pieces(limits, via_radius, net, &pieces)
    }

    /// The marks `pieces` of net `net` make in every key: a track piece
    /// marks its layer within the key's half width, their gap and its own
    /// half width, and via cells within the via's radius, the via gap and
    /// its half width; a via marks every layer within the key's half
    /// width, the via gap and its radius, and via cells within two radii
    /// and the via gap, or the fab's hole gap between their holes if that's
    /// more.
    fn stamp_pieces(
        &self,
        limits: &NetLimits,
        via_radius: f64,
        net: Option<usize>,
        pieces: &[Piece],
    ) -> Marked {
        let cells = self.board.cells();
        let mut near = Vec::new();
        self.keys
            .iter()
            .map(|key| {
                let g = match (net, key.partner) {
                    (Some(m), Some(p)) if p == m => limits
                        .partner(m)
                        .and_then(|q| limits.pair_gap(m, q))
                        .unwrap_or_else(|| key.gap.max(limits.gap(net))),
                    _ => key.gap.max(limits.gap(net)),
                };
                let gv = g
                    .max(limits.fab.via_gap)
                    .max(limits.past_new_via(via_radius));
                let holes = limits.fab.hole_gap + via_drill(&limits.fab);
                let (mut states, mut vias) = (Vec::new(), Vec::new());
                for &(layer, a, b, own) in pieces {
                    let (track, via) = match layer {
                        Some(_) => (key.half + g + own, via_radius + gv + own),
                        None => (key.half + gv + own, (via_radius + gv + own).max(holes)),
                    };
                    near.clear();
                    self.cells_near(a, b, track, &mut near);
                    match layer {
                        Some(k) => states.extend(near.iter().map(|&c| (k * cells + c) as u32)),
                        None => {
                            for k in 0..self.layers {
                                states.extend(near.iter().map(|&c| (k * cells + c) as u32));
                            }
                        }
                    }
                    near.clear();
                    self.cells_near(a, b, via, &mut near);
                    vias.extend(near.iter().map(|&c| c as u32));
                }
                states.sort_unstable();
                states.dedup();
                vias.sort_unstable();
                vias.dedup();
                (states, vias)
            })
            .collect()
    }

    /// The board cells whose centres are strictly within `radius` of the
    /// segment from `a` to `b`, into `out`.
    fn cells_near(&self, a: Pt, b: Pt, radius: f64, out: &mut Vec<usize>) {
        let board = &self.board;
        let (origin, pitch) = (board.at((0, 0)), board.pitch());
        let first = |v: f64| ((v / pitch).ceil().max(0.0)) as usize;
        let last = |v: f64, n: usize| {
            let k = (v / pitch).floor();
            (k >= 0.0).then(|| (k as usize).min(n - 1))
        };
        let (i0, j0) = (
            first(a.x.min(b.x) - radius - origin.x),
            first(a.y.min(b.y) - radius - origin.y),
        );
        let (Some(i1), Some(j1)) = (
            last(a.x.max(b.x) + radius - origin.x, board.nx()),
            last(a.y.max(b.y) + radius - origin.y, board.ny()),
        ) else {
            return;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                let c = board.at((i, j));
                if Geometry::distance_to_segment(c, a, b) < radius {
                    out.push(board.index((i, j)));
                }
            }
        }
    }

    /// Put `marked` on the board.
    pub(super) fn add(&mut self, marked: &Marked) {
        for (key, (states, vias)) in marked.iter().enumerate() {
            for &s in states {
                let m = &mut self.marks[key][s as usize];
                debug_assert!(*m < u8::MAX, "too many lanes marked one state");
                *m = m.saturating_add(1);
            }
            for &c in vias {
                let m = &mut self.via_marks[key][c as usize];
                debug_assert!(*m < u8::MAX, "too many lanes marked one cell");
                *m = m.saturating_add(1);
            }
        }
    }

    /// Take `marked` off the board.
    fn take(&mut self, marked: &Marked) {
        for (key, (states, vias)) in marked.iter().enumerate() {
            for &s in states {
                let m = &mut self.marks[key][s as usize];
                *m = m.saturating_sub(1);
            }
            for &c in vias {
                let m = &mut self.via_marks[key][c as usize];
                *m = m.saturating_sub(1);
            }
        }
    }

    /// The states of `path` with marks left in `key`, and its vias' cells
    /// with via marks left; and the first such place, as an index into
    /// `path`.
    fn over(&self, key: usize, path: &[usize]) -> (Vec<u32>, Vec<u32>, Option<usize>) {
        let cells = self.board.cells();
        let (mut states, mut vias, mut first) = (Vec::new(), Vec::new(), None);
        for (i, &s) in path.iter().enumerate() {
            if self.marks[key][s] > 0 {
                states.push(s as u32);
                first.get_or_insert(i);
            }
            if let Some(&t) = path.get(i + 1) {
                let c = s % cells;
                if t % cells == c && t != s && self.via_marks[key][c] > 0 {
                    vias.push(c as u32);
                    first.get_or_insert(i);
                }
            }
        }
        (states, vias, first)
    }
}

/// What a step costs on a lane's part of the board: its history, and the
/// present factor times the marks left in its key.
struct Price<'a> {
    crowd: &'a Crowd,
    /// The lane's window, and the column and row of its first cell on the
    /// board.
    window: &'a Window,
    at: (usize, usize),
    key: usize,
    present: f64,
    /// The lane's own net's marks on its window, to take off the crowd's
    /// when they're still on it.
    own: Option<&'a Own>,
}

impl Price<'_> {
    /// The marks left in its key on `s`, a board state, which is the
    /// window's `cell` on layer `k`.
    fn marks(&self, s: usize, k: usize, cell: usize) -> u8 {
        let marks = self.crowd.marks[self.key][s];
        match self.own {
            Some(own) => marks.saturating_sub(own.states[k * self.window.cells() + cell]),
            None => marks,
        }
    }

    /// The via marks left in its key on board cell `c`, the window's `cell`.
    fn via_marks(&self, c: usize, cell: usize) -> u8 {
        let marks = self.crowd.via_marks[self.key][c];
        match self.own {
            Some(own) => marks.saturating_sub(own.vias[cell]),
            None => marks,
        }
    }

    /// The board cell of the window's `cell`.
    fn board_cell(&self, cell: usize) -> usize {
        let (i, j) = self.window.cell(cell);
        self.crowd.board.index((i + self.at.0, j + self.at.1))
    }
}

impl Toll for Price<'_> {
    fn step(&self, k: usize, cell: usize) -> f64 {
        let s = k * self.crowd.board.cells() + self.board_cell(cell);
        let history = f64::from(self.crowd.history[s]);
        let marks = f64::from(self.marks(s, k, cell));
        (1.0 + history) * (1.0 + self.present * marks)
    }

    fn via(&self, cell: usize) -> f64 {
        let crowd = self.crowd;
        let (c, cells) = (self.board_cell(cell), crowd.board.cells());
        let history = (0..self.crowd.layers)
            .map(|k| f64::from(crowd.history[k * cells + c]))
            .fold(0.0, f64::max);
        let marks = f64::from(self.via_marks(c, cell));
        (1.0 + history) * (1.0 + self.present * marks)
    }
}

/// A lane's part of the board: its window, where that sits on the board,
/// its blocked cells per layer, which cells a via fits (0 not known yet, 1
/// fits, 2 doesn't), and its margin (`None` once it's the whole board).
struct Area {
    window: Window,
    at: (usize, usize),
    shut: Vec<Vec<bool>>,
    /// Where no via fits.
    no_via: Vec<bool>,
    margin: Option<f64>,
}

impl Area {
    fn new(job: &Job, aim: &Aim, board: &Window, margin: Option<f64>) -> Area {
        let (window, at) = board.part(aim.from.0, aim.to.0, margin);
        let margin = margin.filter(|_| window != *board);
        let shut = job
            .setup
            .stack
            .iter()
            .map(|layer| blocked_for(job, aim.start, aim.half, &window, *layer))
            .collect();
        Area {
            no_via: no_vias(job, aim.start, job.setup.via.0 / 2.0, &window),
            window,
            at,
            shut,
            margin,
        }
    }
}

impl Area {
    /// The window's cell that is board cell `c`, if it's in the window.
    fn local(&self, board: &Window, c: usize) -> Option<usize> {
        let (i, j) = board.cell(c);
        let (i, j) = (i.checked_sub(self.at.0)?, j.checked_sub(self.at.1)?);
        (i < self.window.nx() && j < self.window.ny()).then(|| self.window.index((i, j)))
    }

    /// Whether `marked` has a mark in `key` in the window.
    fn meets(&self, board: &Window, key: usize, marked: &Marked) -> bool {
        let Some((states, vias)) = marked.get(key) else {
            return false;
        };
        let cells = board.cells();
        states
            .iter()
            .any(|&s| self.local(board, s as usize % cells).is_some())
            || vias
                .iter()
                .any(|&c| self.local(board, c as usize).is_some())
    }
}

/// A lane's search: its way, board states, or why there's none.
type Searched = Result<Vec<usize>, NoWay>;

/// A lane's own net's marks on its window, in its key: what taking them
/// off the crowd would take off there.
struct Own {
    /// By window state (`k * window.cells() + cell`).
    states: Vec<u8>,
    /// By window cell.
    vias: Vec<u8>,
}

impl Own {
    /// The marks of the lanes of `net` on `crowd` (those `lift` takes off),
    /// in `key`, on `area`'s window.
    fn new(crowd: &Crowd, lanes: &[Lane], net: Option<usize>, key: usize, area: &Area) -> Own {
        let (cells, board_cells) = (area.window.cells(), crowd.board.cells());
        let mut own = Own {
            states: vec![0; crowd.layers * cells],
            vias: vec![0; cells],
        };
        let Some(net) = net else {
            return own;
        };
        for lane in lanes
            .iter()
            .filter(|l| l.net == Some(net) && !l.marked.is_empty())
        {
            let (states, vias) = &lane.marked[key];
            for &s in states {
                let s = s as usize;
                if let Some(w) = area.local(&crowd.board, s % board_cells) {
                    let m = &mut own.states[(s / board_cells) * cells + w];
                    *m = m.saturating_add(1);
                }
            }
            for &c in vias {
                if let Some(w) = area.local(&crowd.board, c as usize) {
                    own.vias[w] = own.vias[w].saturating_add(1);
                }
            }
        }
        own
    }
}

/// Whether the work is still needed, asked from any thread. Unlike a
/// `go_on`, asking counts no step.
pub type Needed<'a> = &'a (dyn Fn() -> bool + Sync);

/// `f` of each of `items`, in order, worked out on [`threads`] threads,
/// each taking the next item as it finishes one. `None` when `needed` said
/// no before one of them.
fn in_parallel<T: Send, R: Send>(
    items: &mut [T],
    needed: Needed,
    f: impl Fn(&mut T) -> R + Sync,
) -> Option<Vec<R>> {
    use crate::threads::{lock, Team};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    // This thread takes items too.
    let team = Team::gather(threads().min(items.len()).saturating_sub(1));
    if team.is_empty() {
        return items.iter_mut().map(|t| needed().then(|| f(t))).collect();
    }
    let items: Vec<Mutex<&mut T>> = items.iter_mut().map(Mutex::new).collect();
    let results: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    let take_items = || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(item) = items.get(i).filter(|_| needed()) else {
            break;
        };
        let result = f(&mut lock(item));
        *lock(&results[i]) = Some(result);
    };
    team.run(&take_items, take_items);
    results
        .into_iter()
        .map(|r| r.into_inner().expect("a result"))
        .collect()
}

/// How many threads PathFinder's searches run on, and how many of Route's
/// ways, Improve's tries (`suggest::improve::ahead`) or children bred
/// (`suggest::improve::population`), run at once: `ECAD_THREADS` if it's
/// set to a count, else one per core. The routing eval sets it for each
/// child, so many children at once don't each take every core (and hold a
/// search's state on each). The ways don't depend on it.
pub fn threads() -> usize {
    std::env::var("ECAD_THREADS")
        .ok()
        .and_then(|n| n.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(crate::threads::available)
}

/// One connection in the rounds.
struct Lane {
    aim: Option<Aim>,
    net: Option<usize>,
    key: usize,
    area: Option<Area>,
    /// Its way, board states.
    path: Vec<usize>,
    marked: Marked,
    /// Through its pour: stamped once, never routed again.
    fixed: bool,
    /// Out of the rounds: no way, and why.
    out: Option<Why>,
    fight: Option<Fight>,
}

impl Lane {
    /// Whether it's routed in the rounds.
    fn routed(&self) -> bool {
        !self.fixed && self.out.is_none() && !self.path.is_empty()
    }
}

/// What [`negotiate`] says as it goes.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Going {
    /// A search is made.
    Step,
    /// Round 1 is done, and this many have no way even with the board to
    /// themselves: the rounds after can't route them.
    Never(usize),
}

/// Every one of `asks` routed on Maze's grid at once, with negotiated
/// congestion: ways may share room at a price that grows each round
/// where they do, until none does, or the rounds run out or stop helping.
/// `go_on` is called after each search and after round 1; `None` when it stopped the work, or `needed`
/// did, asked before each of the searches made at once.
pub fn negotiate(
    job: &Job,
    asks: &[Ask],
    needed: Needed,
    go_on: &mut dyn FnMut(Going) -> bool,
) -> Option<Rounds> {
    let settings = &tuning::current().negotiate;
    let aims: Vec<Result<Aim, Why>> = asks.iter().map(|a| Aim::new(job, a.request)).collect();
    let Some(board) = Window::board(&job.setup.outline.outline) else {
        let settled = asks
            .iter()
            .zip(aims)
            .map(|(ask, aim)| match (aim, &ask.pour) {
                (_, Some(_)) => Settled::Pour,
                (Err(why), None) => Settled::None(why),
                (Ok(_), None) => Settled::None(Why::plain("The board has no outline")),
            })
            .collect();
        return Some(Rounds {
            settled,
            rounds: 1,
            fighting: 0,
            fights: vec![0],
        });
    };

    let mut talks = Talks::new(job, board, aims);
    talks.first_round(asks, needed, go_on)?;
    if !go_on(Going::Never(talks.never())) {
        return None;
    }

    let mut fights = Vec::new();
    let (mut fewest, mut stall) = (usize::MAX, 0);
    let mut kept: Vec<Kept> = Vec::new();
    let mut round = 1;
    let mut present = 0.0;
    loop {
        let mut over_used = talks.find_fights();
        let fighting = talks.lanes.iter().filter(|l| l.fight.is_some()).count();
        fights.push(fighting);
        let fewer = fighting < fewest;
        if fighting <= fewest {
            fewest = fighting;
            kept = talks
                .lanes
                .iter()
                .map(|l| (l.path.clone(), l.fight.clone()))
                .collect();
        }
        stall = if present >= settings.stall_from && !fewer {
            stall + 1
        } else {
            0
        };
        if fighting == 0 || round == settings.rounds || stall >= settings.stall {
            break;
        }
        over_used.sort_unstable();
        over_used.dedup();
        for s in over_used {
            talks.crowd.history[s as usize] += settings.history_step as f32;
        }
        if round % settings.widen == 0 {
            talks.widen();
        }
        round += 1;
        present = (settings.present_first * settings.present_growth.powi(round as i32 - 2))
            .min(settings.present_most);
        talks.next_round(present, needed, go_on)?;
    }

    Some(Rounds {
        settled: talks.settled(kept),
        rounds: round,
        fighting: fewest,
        fights,
    })
}

/// A lane's way and its fight, in the best round so far.
type Kept = (Vec<usize>, Option<Fight>);

/// The kinds of lane among `wanted`, in the order first met; past
/// `MARK_KEYS`, the rest share one with the largest half width and gap
/// among them.
fn kinds_of(wanted: &[Option<Key>]) -> Vec<Key> {
    let mut kinds: Vec<Key> = Vec::new();
    for key in wanted.iter().flatten() {
        if !kinds.contains(key) {
            kinds.push(*key);
        }
    }
    if kinds.len() <= MARK_KEYS {
        kinds
    } else {
        let rest = &kinds[MARK_KEYS - 1..];
        let mut keys = kinds[..MARK_KEYS - 1].to_vec();
        keys.push(Key {
            half: rest.iter().map(|k| k.half).fold(0.0, f64::max),
            gap: rest.iter().map(|k| k.gap).fold(0.0, f64::max),
            partner: None,
        });
        keys
    }
}

/// A lane's search on its area: its way as board states.
fn search(
    job: &Job,
    crowd: &Crowd,
    aim: &Aim,
    area: &mut Area,
    key: usize,
    present: f64,
    own: Option<&Own>,
) -> Searched {
    let Area {
        window,
        at,
        shut,
        no_via,
        ..
    } = area;
    let price = Price {
        crowd,
        window,
        at: *at,
        key,
        present,
        own,
    };
    let path = find_path(
        job,
        window,
        shut,
        no_via,
        (aim.from, aim.to),
        Steps::of(job, Some(aim.net)),
        Some(&price),
    )?;
    let (wcells, bcells) = (window.cells(), crowd.board.cells());
    Ok(path
        .into_iter()
        .map(|s| {
            let (i, j) = window.cell(s % wcells);
            (s / wcells) * bcells + crowd.board.index((i + at.0, j + at.1))
        })
        .collect())
}

/// The connections being negotiated: their lanes, and the marks their
/// ways leave on the board.
struct Talks<'a> {
    job: &'a Job<'a>,
    limits: &'a NetLimits,
    via_radius: f64,
    crowd: Crowd,
    lanes: Vec<Lane>,
}

impl<'a> Talks<'a> {
    fn new(job: &'a Job<'a>, board: Window, aims: Vec<Result<Aim, Why>>) -> Self {
        let limits = job.router.limits();
        let wanted: Vec<Option<Key>> = aims
            .iter()
            .map(|aim| {
                aim.as_ref().ok().map(|aim| Key {
                    half: aim.half,
                    gap: limits.gap(Some(aim.net)),
                    partner: limits.partner(aim.net),
                })
            })
            .collect();
        let keys = kinds_of(&wanted);
        let crowd = Crowd::new(board, job.setup.stack.len(), keys.clone());
        let key_of = |key: &Key| keys.iter().position(|k| k == key).unwrap_or(MARK_KEYS - 1);
        let lanes: Vec<Lane> = aims
            .into_iter()
            .zip(&wanted)
            .map(|(aim, key)| {
                let (aim, out) = match aim {
                    Ok(aim) => (Some(aim), None),
                    Err(why) => (None, Some(why)),
                };
                Lane {
                    net: aim.as_ref().map(|a| a.net),
                    aim,
                    key: key.as_ref().map_or(0, key_of),
                    area: None,
                    path: Vec::new(),
                    marked: Vec::new(),
                    fixed: false,
                    out,
                    fight: None,
                }
            })
            .collect();
        Self {
            job,
            limits,
            via_radius: job.setup.via.0 / 2.0,
            crowd,
            lanes,
        }
    }

    /// The lanes of `net` with marks on the board, their marks taken off.
    fn lift(&mut self, net: Option<usize>) -> Vec<usize> {
        let Some(net) = net else {
            return Vec::new();
        };
        let ids: Vec<usize> = (0..self.lanes.len())
            .filter(|&j| self.lanes[j].net == Some(net) && !self.lanes[j].marked.is_empty())
            .collect();
        for &j in &ids {
            self.crowd.take(&self.lanes[j].marked);
        }
        ids
    }

    /// The marks of the lanes `ids`, as [`lift`](Self::lift) gave them, put back.
    fn lower(&mut self, ids: &[usize]) {
        for &j in ids {
            self.crowd.add(&self.lanes[j].marked);
        }
    }

    /// Round 1: every lane in turn, present and history 0. Every step
    /// costs 1 then, whatever's marked, so the searches don't depend on
    /// each other: they're all made at once, then taken in turn. `None`
    /// when `needed` or `go_on` stopped it.
    fn first_round(
        &mut self,
        asks: &[Ask],
        needed: Needed,
        go_on: &mut dyn FnMut(Going) -> bool,
    ) -> Option<()> {
        let mut firsts: Vec<usize> = (0..self.lanes.len())
            .filter(|&i| self.lanes[i].aim.is_some())
            .collect();
        let found_first = in_parallel(&mut firsts, needed, |&mut i| {
            let (aim, key) = (self.lanes[i].aim.as_ref()?, self.lanes[i].key);
            let mut area = Area::new(
                self.job,
                aim,
                &self.crowd.board,
                Some(tuning::current().maze.margin),
            );
            let found = match search(self.job, &self.crowd, aim, &mut area, key, 0.0, None) {
                Err(no) if no.reason == NO_WAY && area.margin.is_some() => {
                    let mut whole = Area::new(self.job, aim, &self.crowd.board, None);
                    let found = search(self.job, &self.crowd, aim, &mut whole, key, 0.0, None);
                    if found.is_ok() {
                        area = whole;
                    }
                    found
                }
                found => found,
            };
            Some((area, found))
        })?;
        let mut found_first: Vec<Option<(Area, Searched)>> = {
            let mut by_lane: Vec<Option<_>> = (0..self.lanes.len()).map(|_| None).collect();
            for (i, found) in firsts.into_iter().zip(found_first) {
                by_lane[i] = found;
            }
            by_lane
        };
        for i in 0..self.lanes.len() {
            let pour = asks[i].pour.as_ref();
            let Some(aim) = self.lanes[i].aim.take() else {
                if let Some((_, laying)) = pour {
                    let marked = self.crowd.stamps_laying(
                        self.limits,
                        self.via_radius,
                        None,
                        laying,
                        &self.job.setup.stack,
                    );
                    self.crowd.add(&marked);
                    let lane = &mut self.lanes[i];
                    (lane.marked, lane.fixed, lane.out) = (marked, true, None);
                }
                if !go_on(Going::Step) {
                    return None;
                }
                continue;
            };
            let net = self.lanes[i].net;
            let ids = self.lift(net);
            let Some((area, found)) = found_first[i].take() else {
                unreachable!("every lane with an aim was searched");
            };
            let lane = &mut self.lanes[i];
            match (found, pour) {
                (Ok(path), Some((most, laying))) => {
                    let runs = runs_of(
                        &self.crowd.board,
                        &self.job.setup.stack,
                        &path,
                        aim.from.0,
                        aim.to.0,
                    );
                    let length: f64 = runs
                        .iter()
                        .flat_map(|run| run.line.windows(2))
                        .map(|w| w[0].distance(w[1]))
                        .sum();
                    let grid = length
                        + tuning::current().topo.via_cost * runs.len().saturating_sub(1) as f64;
                    if *most <= grid {
                        lane.marked = self.crowd.stamps_laying(
                            self.limits,
                            self.via_radius,
                            net,
                            laying,
                            &self.job.setup.stack,
                        );
                        lane.fixed = true;
                    } else {
                        lane.marked =
                            self.crowd
                                .stamps(self.limits, self.via_radius, net, aim.half, &path);
                        lane.path = path;
                        lane.area = Some(area);
                    }
                }
                (Ok(path), None) => {
                    lane.marked =
                        self.crowd
                            .stamps(self.limits, self.via_radius, net, aim.half, &path);
                    lane.path = path;
                    lane.area = Some(area);
                }
                (Err(_), Some((_, laying))) => {
                    lane.marked = self.crowd.stamps_laying(
                        self.limits,
                        self.via_radius,
                        net,
                        laying,
                        &self.job.setup.stack,
                    );
                    lane.fixed = true;
                }
                (Err(no), None) => {
                    lane.out = Some(diagnose(self.job.router, aim.start, aim.half, no));
                }
            }
            lane.aim = Some(aim);
            self.crowd.add(&self.lanes[i].marked);
            self.lower(&ids);
            if !go_on(Going::Step) {
                return None;
            }
        }
        Some(())
    }

    /// How many lanes have no way at all. One that may have narrow ends
    /// can still be routed, by the laying.
    fn never(&self) -> usize {
        let narrows = |lane: &Lane| lane.net.is_some_and(|net| may_give(self.limits, net));
        let out = self.lanes.iter().filter(|l| l.out.is_some());
        out.filter(|l| !narrows(l)).count()
    }

    /// Work out each lane's fight, its net's marks taken off. The states
    /// over-used, some more than once.
    fn find_fights(&mut self) -> Vec<u32> {
        let mut over_used: Vec<u32> = Vec::new();
        let cells = self.crowd.board.cells();
        let mut nets: Vec<Option<usize>> = Vec::new();
        for lane in self.lanes.iter().filter(|l| l.routed()) {
            if !nets.contains(&lane.net) {
                nets.push(lane.net);
            }
        }
        for net in nets {
            let ids = self.lift(net);
            for i in 0..self.lanes.len() {
                if self.lanes[i].net != net || !self.lanes[i].routed() {
                    continue;
                }
                let lane = &self.lanes[i];
                let (states, vias, first) = self.crowd.over(lane.key, &lane.path);
                let fight = first.map(|f| {
                    let mut with: Vec<usize> = self
                        .lanes
                        .iter()
                        .filter(|other| other.net != net && !other.marked.is_empty())
                        .filter(|other| {
                            let (s, v) = &other.marked[lane.key];
                            states.iter().any(|x| s.binary_search(x).is_ok())
                                || vias.iter().any(|x| v.binary_search(x).is_ok())
                        })
                        .filter_map(|other| other.net)
                        .collect();
                    with.sort_unstable();
                    with.dedup();
                    Fight {
                        at: self
                            .crowd
                            .board
                            .at(self.crowd.board.cell(lane.path[f] % cells)),
                        nets: with,
                    }
                });
                over_used.extend(&states);
                for c in vias {
                    over_used.extend((0..self.crowd.layers).map(|k| (k * cells) as u32 + c));
                }
                self.lanes[i].fight = fight;
            }
            self.lower(&ids);
        }
        over_used
    }

    /// Give each lane that fights and searches only part of the board
    /// more of it.
    fn widen(&mut self) {
        for lane in self.lanes.iter_mut().filter(|l| l.fight.is_some()) {
            let (Some(aim), Some(area)) = (&lane.aim, &lane.area) else {
                continue;
            };
            if let Some(margin) = area.margin {
                lane.area = Some(Area::new(
                    self.job,
                    aim,
                    &self.crowd.board,
                    Some(margin * 2.0),
                ));
            }
        }
    }

    /// The next round: only the lanes that fought, in order. Each
    /// lane's search is first made at once with the others, on the
    /// board as the round found it less its own net's marks (which are
    /// always taken off for its search); in turn, it's kept unless a
    /// way of another net moved earlier in the round within its window,
    /// and made again if one did. The ways are those of one at a time.
    /// `None` when `needed` or `go_on` stopped it.
    fn next_round(
        &mut self,
        present: f64,
        needed: Needed,
        go_on: &mut dyn FnMut(Going) -> bool,
    ) -> Option<()> {
        // A lane's own marks are worked out by the thread that searches
        // for it and dropped after: held for every lane at once, they'd
        // take a window's states each.
        let mut guessing: Vec<(usize, Area)> = Vec::new();
        for (i, lane) in self.lanes.iter_mut().enumerate() {
            if lane.fight.is_none() || lane.aim.is_none() {
                continue;
            }
            if let Some(area) = lane.area.take() {
                guessing.push((i, area));
            }
        }
        let guessed = in_parallel(&mut guessing, needed, |(i, area)| {
            let lane = &self.lanes[*i];
            let aim = lane.aim.as_ref()?;
            let own = Own::new(&self.crowd, &self.lanes, lane.net, lane.key, area);
            Some(search(
                self.job,
                &self.crowd,
                aim,
                area,
                lane.key,
                present,
                Some(&own),
            ))
        })?;
        let mut guesses: Vec<Option<Searched>> = (0..self.lanes.len()).map(|_| None).collect();
        for ((i, area), guess) in guessing.into_iter().zip(guessed) {
            self.lanes[i].area = Some(area);
            guesses[i] = guess;
        }
        // Other nets' ways moved so far this round: their net, and their
        // marks before and after.
        let mut moved: Vec<(Option<usize>, Marked, Marked)> = Vec::new();
        for i in 0..self.lanes.len() {
            if self.lanes[i].fight.is_none() {
                continue;
            }
            let (net, key) = (self.lanes[i].net, self.lanes[i].key);
            let ids = self.lift(net);
            let lane = &mut self.lanes[i];
            if let (Some(aim), Some(area)) = (&lane.aim, lane.area.as_mut()) {
                let stale = moved.iter().any(|(other, before, after)| {
                    (other.is_none() || *other != net)
                        && (area.meets(&self.crowd.board, key, before)
                            || area.meets(&self.crowd.board, key, after))
                });
                let found = match guesses[i].take() {
                    Some(guess) if !stale => guess,
                    _ => search(self.job, &self.crowd, aim, area, key, present, None),
                };
                // A search that fails keeps the old way.
                if let Ok(path) = found {
                    let marked =
                        self.crowd
                            .stamps(self.limits, self.via_radius, net, aim.half, &path);
                    if path != lane.path {
                        moved.push((net, std::mem::take(&mut lane.marked), marked.clone()));
                    }
                    lane.marked = marked;
                    lane.path = path;
                }
            }
            self.lower(&ids);
            if !go_on(Going::Step) {
                return None;
            }
        }
        Some(())
    }

    /// What was found for each lane, its way as `kept`.
    fn settled(self, kept: Vec<Kept>) -> Vec<Settled> {
        let (crowd, stack) = (self.crowd, &self.job.setup.stack);
        self.lanes
            .into_iter()
            .zip(kept)
            .map(|(lane, (path, fight))| {
                if lane.fixed {
                    return Settled::Pour;
                }
                if let Some(why) = lane.out {
                    return Settled::None(why);
                }
                match &lane.aim {
                    Some(aim) => Settled::Way {
                        runs: runs_of(&crowd.board, stack, &path, aim.from.0, aim.to.0),
                        fight,
                    },
                    None => Settled::None(Why::plain("The route doesn't start on a net")),
                }
            })
            .collect()
    }
}
