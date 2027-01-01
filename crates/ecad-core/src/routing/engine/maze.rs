//! Maze (R10): an A* search over (cell, layer) on a fine grid round the
//! two ends, with vias where one fits, then the path it finds threaded onto
//! the map layer by layer.
//!
//! Cells are blocked once per layer per try, from the copper index: a cell
//! is free when a track of the route's width centred there keeps every
//! clearance. Only cell centres are tested, so a gap can be misjudged by up
//! to half a pitch; threading lays the exact copper on the topological map,
//! and falls back to threading the whole way at once if that fails. When
//! there's no way, cells near the two ends are let be a little too close and
//! it's tried once more ([`blocked_eased`]): the misjudged gap is often the
//! only way out of a fine-pitch pad.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

use super::demand::{DemandMap, Wanted};
use super::memory::{remembered, searched, By, Seen};
use super::reach::{Grid, LOOK_FIRST};
use super::stage::{Finder, Ready, Staged};
use super::{thread, thread_layers, BandShaper, Can, Job, Run, THREAD_SLACK};
use crate::band::Style;
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::board_shape::{ring_sides, BoardShape};
use crate::copper_index::rows::Near;
use crate::copper_index::Item;
use crate::geometry::{Geometry, Pt, Rect};
use crate::keepout::via_clear;
use crate::laid::Laying;
use crate::request::{diagnose, Request, Why};
use crate::route::Start;
use crate::topo::{Map, NoWay, Plan, Steer, OUTER};
use crate::tuning;

/// `came` for a state reached by a via.
const VIA: u8 = 8;

/// `came` for a state the search started on.
const START: u8 = 9;

/// The eight steps, as (columns, rows); the even ones are straight.
pub(super) const STEPS: [(i64, i64); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

pub(crate) const NO_WAY: &str = "No way found on the grid";

/// Finds a way on a fine grid on every layer, with vias.
pub struct MazeFinder {
    /// Whether each layer has a preferred direction: the top runs across,
    /// the bottom down, inner layers alternate.
    pub prefer: bool,
}

/// The cells searched: a square grid of `nx` × `ny` points from `origin`,
/// `pitch` apart. A cell is its centre point.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Window {
    origin: Pt,
    pitch: f64,
    nx: usize,
    ny: usize,
}

/// The box to search: with `Some(m)`, round `a` and `b` grown by `m` and
/// clipped to the outline's bounding box; with `None`, the whole bounding
/// box. None if the outline is empty or the box has no extent.
fn area(a: Pt, b: Pt, outline: &[Pt], margin: Option<f64>) -> Option<(Pt, Pt)> {
    let first = *outline.first()?;
    let (mut lo, mut hi) = (first, first);
    for p in outline {
        lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    if let Some(m) = margin {
        lo = Pt::new(lo.x.max(a.x.min(b.x) - m), lo.y.max(a.y.min(b.y) - m));
        hi = Pt::new(hi.x.min(a.x.max(b.x) + m), hi.y.min(a.y.max(b.y) + m));
    }
    (hi.x > lo.x && hi.y > lo.y).then_some((lo, hi))
}

impl Window {
    /// The window round `a` and `b` (see [`area`]), at `tuning.maze.pitch` or
    /// coarser so it has about `tuning.maze.cells` cells at most.
    pub(crate) fn round(a: Pt, b: Pt, outline: &[Pt], margin: Option<f64>) -> Option<Window> {
        let (lo, hi) = area(a, b, outline, margin)?;
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        let maze = &tuning::current().maze;
        let pitch = maze.pitch.max((w * h / maze.cells as f64).sqrt());
        Some(Window {
            origin: lo,
            pitch,
            nx: (w / pitch).ceil() as usize + 1,
            ny: (h / pitch).ceil() as usize + 1,
        })
    }

    /// The whole board's box as [`Window::round`] makes it with no
    /// margin: the lattice every connection's part is cut from.
    pub(crate) fn board(outline: &[Pt]) -> Option<Window> {
        let first = *outline.first()?;
        Window::round(first, first, outline, None)
    }

    /// The cells of `self` whose centres are inside the box round `a` and
    /// `b` grown by `margin` (`None`: all of them), as a window on the same
    /// lattice, and the column and row of its first cell in `self`.
    pub(crate) fn part(&self, a: Pt, b: Pt, margin: Option<f64>) -> (Window, (usize, usize)) {
        let Some(m) = margin else {
            return (self.clone(), (0, 0));
        };
        let r = Rect::from_corners(
            Pt::new(a.x.min(b.x) - m, a.y.min(b.y) - m),
            Pt::new(a.x.max(b.x) + m, a.y.max(b.y) + m),
        );
        match self.span(r) {
            Some(((i0, i1), (j0, j1))) => (
                Window {
                    origin: self.at((i0, j0)),
                    pitch: self.pitch,
                    nx: i1 - i0 + 1,
                    ny: j1 - j0 + 1,
                },
                (i0, j0),
            ),
            None => (self.clone(), (0, 0)),
        }
    }

    /// Its columns.
    pub(crate) fn nx(&self) -> usize {
        self.nx
    }

    /// Its rows.
    pub(crate) fn ny(&self) -> usize {
        self.ny
    }

    /// How far apart its cells are, millimetres.
    pub(crate) fn pitch(&self) -> f64 {
        self.pitch
    }

    /// How many cells a layer has.
    pub(crate) fn cells(&self) -> usize {
        self.nx * self.ny
    }

    /// The centre of `cell`.
    pub(crate) fn at(&self, (i, j): (usize, usize)) -> Pt {
        Pt::new(
            self.origin.x + i as f64 * self.pitch,
            self.origin.y + j as f64 * self.pitch,
        )
    }

    /// `cell`'s place in a layer's flat vectors.
    pub(crate) fn index(&self, (i, j): (usize, usize)) -> usize {
        j * self.nx + i
    }

    /// The cell at `index` in a layer's flat vectors.
    pub(crate) fn cell(&self, index: usize) -> (usize, usize) {
        (index % self.nx, index / self.nx)
    }

    /// The cell nearest `p`.
    pub(crate) fn snap(&self, p: Pt) -> (usize, usize) {
        let cell = |v: f64, n: usize| ((v / self.pitch).round().max(0.0) as usize).min(n - 1);
        (
            cell(p.x - self.origin.x, self.nx),
            cell(p.y - self.origin.y, self.ny),
        )
    }

    /// The cell a `step` (columns, rows) from `cell`, if it's in the window.
    pub(super) fn beside(&self, cell: (usize, usize), step: (i64, i64)) -> Option<(usize, usize)> {
        let i = usize::try_from(cell.0 as i64 + step.0).ok()?;
        let j = usize::try_from(cell.1 as i64 + step.1).ok()?;
        (i < self.nx && j < self.ny).then_some((i, j))
    }

    /// The cells `ring` columns or rows from `cell`, whichever is more.
    pub(super) fn ring(&self, cell: (usize, usize), ring: usize) -> Vec<(usize, usize)> {
        let r = ring as i64;
        let mut steps: Vec<(i64, i64)> = (-r..=r).flat_map(|d| [(d, -r), (d, r)]).collect();
        steps.extend((1 - r..r).flat_map(|d| [(-r, d), (r, d)]));
        if r == 0 {
            steps.truncate(1);
        }
        let beside = |step| self.beside(cell, step);
        steps.into_iter().filter_map(beside).collect()
    }

    /// `cell` and the cells round it, nearest `p` first.
    fn near(&self, cell: (usize, usize), p: Pt) -> Vec<(usize, usize)> {
        let mut cells = Vec::new();
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                let (i, j) = (cell.0 as i64 + di, cell.1 as i64 + dj);
                if i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny {
                    cells.push((i as usize, j as usize));
                }
            }
        }
        cells.sort_by(|a, b| self.at(*a).distance(p).total_cmp(&self.at(*b).distance(p)));
        cells
    }

    /// The distance between two cells along the eight ways: straight and
    /// diagonal steps.
    fn octile(&self, a: (usize, usize), b: (usize, usize)) -> f64 {
        let (dx, dy) = (a.0.abs_diff(b.0) as f64, a.1.abs_diff(b.1) as f64);
        (dx.max(dy) + (std::f64::consts::SQRT_2 - 1.0) * dx.min(dy)) * self.pitch
    }

    /// The distance between two cells by level and upright steps alone.
    fn level_and_upright(&self, a: (usize, usize), b: (usize, usize)) -> f64 {
        (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as f64 * self.pitch
    }

    /// The box its cell centres span.
    fn rect(&self) -> Rect {
        Rect::from_corners(self.origin, self.at((self.nx - 1, self.ny - 1)))
    }

    /// The columns and rows whose centres are inside `r`, if any.
    fn span(&self, r: Rect) -> Option<((usize, usize), (usize, usize))> {
        // A hair's give, so a centre on the box's edge isn't lost to rounding.
        let first = |v: f64| ((v / self.pitch - 1e-9).ceil().max(0.0)) as usize;
        let last = |v: f64, n: usize| {
            let k = (v / self.pitch + 1e-9).floor();
            (k >= 0.0).then(|| (k as usize).min(n - 1))
        };
        let (i0, j0) = (first(r.x - self.origin.x), first(r.y - self.origin.y));
        let i1 = last(r.max_x() - self.origin.x, self.nx)?;
        let j1 = last(r.max_y() - self.origin.y, self.ny)?;
        (i0 <= i1 && j0 <= j1).then_some(((i0, i1), (j0, j1)))
    }
}

/// The pitch of the whole board's lattice (the one PathFinder's rounds
/// share), millimetres.
pub(crate) fn board_pitch(outline: &[Pt]) -> f64 {
    Window::board(outline).map_or(tuning::current().maze.pitch, |w| w.pitch)
}

/// Which cells of `window` on `layer` a track of `map`'s width can't be
/// centred on (true is blocked): off the board, too near its edge, or too
/// near another net's copper or a keep-out.
pub(crate) fn blocked(job: &Job, map: &Map, window: &Window, layer: CopperLayer) -> Vec<bool> {
    blocked_for(job, map.start(), map.half(), window, layer)
}

/// [`blocked`] for a route started on `start`, `half` its width either
/// side, without a map.
pub(crate) fn blocked_for(
    job: &Job,
    start: Start,
    half: f64,
    window: &Window,
    layer: CopperLayer,
) -> Vec<bool> {
    blocked_by(job, start, half, window, layer, 0.0)
}

/// [`blocked_for`], but within `tuning.maze.ease_reach` of `ends` a cell
/// may be too near other copper by `tuning.maze.ease` of the pitch. A way
/// out between fine-pitch pads can be no wider than the track, and lie
/// between two lines of the grid; laid, the track is where it fits, or
/// isn't laid. PathFinder's ways aren't eased: measured, more fought over
/// room that wasn't there, and it routed fewer on more boards.
fn blocked_eased(
    job: &Job,
    (start, half): (Start, f64),
    ends: [Pt; 2],
    window: &Window,
    layer: CopperLayer,
) -> Vec<bool> {
    let maze = &tuning::current().maze;
    let mut blocked = blocked_by(job, start, half, window, layer, 0.0);
    let eased = blocked_by(job, start, half, window, layer, maze.ease * window.pitch);
    for end in ends {
        let near = Rect::from_corners(end, end).inset(maze.ease_reach);
        let Some(((i0, i1), (j0, j1))) = window.span(near) else {
            continue;
        };
        for cell in (j0..=j1).flat_map(|j| (i0..=i1).map(move |i| (i, j))) {
            let at = window.index(cell);
            blocked[at] = eased[at];
        }
    }
    blocked
}

/// [`blocked_for`], letting a cell be too near other copper by `ease`.
fn blocked_by(
    job: &Job,
    start: Start,
    half: f64,
    window: &Window,
    layer: CopperLayer,
    ease: f64,
) -> Vec<bool> {
    let router = job.router;
    let limits = router.limits();
    let mut blocked = off_board(&job.setup.outline, limits.fab.edge + half, window);
    let mut sides = Vec::new();

    // Other nets' copper and keep-outs.
    let index = router.index();
    let reach = window.rect().inset(half + limits.widest_gap());
    for s in index.near(layer_bit(layer), reach) {
        let shape = &index.shapes[s];
        if start.owns(shape) {
            continue;
        }
        let grow = router.needs(start, shape) + half - ease;
        let rows = shape.rows(grow - 1e-6, &mut sides);
        block_near(&mut blocked, window, shape.bounds, grow, rows, |c| {
            shape.distance_to(c) < grow - 1e-6
        });
    }
    blocked
}

/// Which cells of `window` a via `radius` round, of a route started on
/// `start`, doesn't fit on (true is blocked): just those
/// [`crate::topo::via_fits`] says no to, found in one go over what's in
/// the way rather than by asking at each cell.
pub(crate) fn no_vias(job: &Job, start: Start, radius: f64, window: &Window) -> Vec<bool> {
    let router = job.router;
    let limits = router.limits();
    let mut blocked = off_board(&job.setup.outline, limits.fab.edge + radius, window);
    let keepouts = &router.copper().keepouts;
    for keepout in keepouts.iter().filter(|k| k.vias && k.is_area()) {
        block_near(&mut blocked, window, keepout.bounds(), radius, None, |c| {
            !via_clear(std::slice::from_ref(keepout), c, radius)
        });
    }
    let mut sides = Vec::new();
    let index = router.index();
    let widest = limits.widest_gap().max(limits.fab.hole_gap);
    for s in index.near(u32::MAX, window.rect().inset(radius + widest)) {
        let shape = &index.shapes[s];
        if let Some((hole, least)) = router.pad_hole(shape) {
            let side = [(hole, hole)];
            let rows = Near {
                sides: &side,
                reach: least - 1e-6,
            };
            let bounds = Rect::from_corners(hole, hole);
            block_near(&mut blocked, window, bounds, least, Some(rows), |c| {
                hole.distance(c) < least - 1e-6
            });
        }
        let Some(needs) = router.via_needs(start, shape, radius) else {
            continue;
        };
        let grow = needs + radius;
        // A pad a via may be in blocks only round it, which rows can't tell.
        let may_be_in =
            router.copper().vias_in_pads && matches!(shape.item, Item::Pad(_)) && start.owns(shape);
        let rows = (!may_be_in)
            .then(|| shape.rows(grow - 1e-6, &mut sides))
            .flatten();
        block_near(&mut blocked, window, shape.bounds, grow, rows, |c| {
            shape.distance_to(c) - radius < needs - 1e-6 && !router.may_be_in(start, shape, c)
        });
    }
    blocked
}

/// Block the cells of `window` within `grow` of `bounds` that `near` says
/// are too near what's in them, asking only of those `rows` isn't sure of.
fn block_near(
    blocked: &mut [bool],
    window: &Window,
    bounds: Rect,
    grow: f64,
    rows: Option<Near<'_>>,
    near: impl Fn(Pt) -> bool,
) {
    let Some(((i0, i1), (j0, j1))) = window.span(bounds.inset(grow)) else {
        return;
    };
    for j in j0..=j1 {
        let mut run = i0..i1 + 1;
        let mut sure = 0..0;
        if let Some(rows) = &rows {
            let Some((may, is)) = rows.run(window.at((0, j)).y) else {
                continue;
            };
            // The cells from `x` on, and those past it.
            let place = |x: f64| ((x - window.origin.x) / window.pitch).max(0.0);
            let from = |x: f64| place(x).ceil() as usize;
            let past = |x: f64| place(x).floor() as usize + 1;
            run = from(may.0).max(i0)..past(may.1).min(i1 + 1);
            if let Some((least, most)) = is.filter(|is| is.1 >= window.origin.x) {
                sure = from(least).max(run.start)..past(most).min(run.end);
            }
        }
        if !sure.is_empty() {
            let first = window.index((0, j));
            blocked[first + sure.start..first + sure.end].fill(true);
        }
        for i in run {
            let at = window.index((i, j));
            if !blocked[at] && near(window.at((i, j))) {
                blocked[at] = true;
            }
        }
    }
}

/// Calls `each` with the cells of `window` inside `ring`, row by row
/// (even-odd).
fn inside(ring: &[Pt], window: &Window, mut each: impl FnMut(usize)) {
    for j in 0..window.ny {
        let y = window.at((0, j)).y;
        let mut xs: Vec<f64> = ring_sides(ring)
            .filter_map(|(p, q)| {
                ((p.y > y) != (q.y > y)).then_some(p.x + (y - p.y) * (q.x - p.x) / (q.y - p.y))
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        for &[x0, x1] in xs.as_chunks::<2>().0 {
            let first = ((x0 - window.origin.x) / window.pitch).floor().max(0.0) as usize;
            let last = ((x1 - window.origin.x) / window.pitch).ceil().max(0.0) as usize;
            for i in first..=last.min(window.nx - 1) {
                let c = window.at((i, j));
                if c.x > x0 && c.x < x1 {
                    each(window.index((i, j)));
                }
            }
        }
    }
}

/// Which cells of `window` are off `board`, or nearer its edge than `edge`.
fn off_board(board: &BoardShape, edge: f64, window: &Window) -> Vec<bool> {
    let mut blocked = vec![true; window.cells()];
    inside(&board.outline, window, |cell| blocked[cell] = false);
    for hole in &board.holes {
        inside(hole, window, |cell| blocked[cell] = true);
    }

    // The board's edge.
    for (p, q) in board.sides() {
        let side = [(p, q)];
        let rows = Near {
            sides: &side,
            reach: edge,
        };
        let bounds = Rect::from_corners(p, q);
        block_near(&mut blocked, window, bounds, edge, Some(rows), |c| {
            Geometry::distance_to_segment(c, p, q) < edge
        });
    }
    blocked
}

/// [`Note::parent`] for a state the search started on.
const NONE: u32 = u32::MAX;

/// What a search has noted of a state: kept together, as they're asked for
/// together.
#[derive(Clone, Copy)]
struct Note {
    cost: f32,
    parent: u32,
    /// The search it's of ([`Notes::search`]).
    search: u16,
    came: u8,
    closed: bool,
}

/// A thread's notes, used again by its next search without being cleared
/// first: a search looks at a small part of its window most often.
struct Notes {
    all: Vec<Note>,
    /// Numbers the search under way; a note of another says nothing.
    search: u16,
}

/// The most states a thread keeps notes for between searches (6 MB): a
/// search of a whole big board's are let go.
const NOTES_KEPT: usize = 500_000;

thread_local! {
    static NOTES: RefCell<Notes> = const { RefCell::new(Notes { all: Vec::new(), search: 0 }) };
}

impl Notes {
    /// Start a search over `states`.
    fn begin(&mut self, states: usize) {
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            // Old numbers come round again.
            self.all.clear();
            self.search = 1;
        }
        if self.all.len() < states {
            let none = Note {
                search: 0,
                ..self.fresh()
            };
            // The old go first: nothing in them is wanted.
            self.all = Vec::new();
            self.all = vec![none; states];
        }
    }

    /// The search is over.
    fn end(&mut self) {
        if self.all.len() > NOTES_KEPT {
            self.all = Vec::new();
        }
    }

    /// What's noted of a state not come to yet.
    fn fresh(&self) -> Note {
        Note {
            cost: f32::INFINITY,
            parent: NONE,
            search: self.search,
            came: START,
            closed: false,
        }
    }

    fn at(&mut self, state: usize) -> &mut Note {
        if self.all[state].search != self.search {
            self.all[state] = self.fresh();
        }
        &mut self.all[state]
    }
}

/// A state waiting to be looked at: smallest estimate first, and on a tie
/// the larger cost so far. Both are kept as their bits, which order as the
/// numbers do when none is negative: comparing them as one integer takes no
/// branch, and the search spends much of its time comparing.
struct Open {
    /// The estimate's bits, flipped, so the heap gives the smallest first.
    guess: u64,
    cost: u64,
    state: u32,
}

impl Open {
    fn new(guess: f64, cost: f64, state: usize) -> Self {
        debug_assert!(guess.is_sign_positive() && cost.is_sign_positive());
        Self {
            guess: !guess.to_bits(),
            cost: cost.to_bits(),
            state: state as u32,
        }
    }

    fn key(&self) -> u128 {
        u128::from(self.guess) << 64 | u128::from(self.cost)
    }
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }

    // The heap asks these; by way of `cmp` they'd branch.
    fn lt(&self, other: &Self) -> bool {
        self.key() < other.key()
    }

    fn le(&self, other: &Self) -> bool {
        self.key() <= other.key()
    }

    fn gt(&self, other: &Self) -> bool {
        self.key() > other.key()
    }

    fn ge(&self, other: &Self) -> bool {
        self.key() >= other.key()
    }
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

/// Whether `layer` (at `k` in the stack) prefers running across (x).
fn across(layer: CopperLayer, k: usize) -> bool {
    match layer {
        CopperLayer::Top => true,
        CopperLayer::Bottom => false,
        CopperLayer::Inner(_) => k % 2 == 0,
    }
}

/// Whether `b` is on the straight run from `a` to `c`.
fn collinear(a: Pt, b: Pt, c: Pt) -> bool {
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    cross.abs() < 1e-9
}

/// `line` without the points in the middle of straight runs.
fn straighten(points: Vec<Pt>) -> Vec<Pt> {
    let mut line: Vec<Pt> = Vec::new();
    for p in points {
        while line.len() >= 2 && collinear(line[line.len() - 2], line[line.len() - 1], p) {
            line.pop();
        }
        line.push(p);
    }
    line
}

/// Which steps a search takes, and what it would rather.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Steps {
    /// Whether each layer has a preferred direction ([`MazeFinder::prefer`]).
    pub prefer: bool,
    /// Level and upright steps only, for a net drawn so.
    pub square: bool,
}

impl Steps {
    /// Those for `net`'s style in `job`, no direction preferred.
    pub(crate) fn of(job: &Job, net: Option<usize>) -> Steps {
        Steps {
            prefer: false,
            square: net.is_some_and(|net| (job.style_of)(net) == Style::Square),
        }
    }
}

/// What a grid step costs on top of Maze's own: factors of 1 or more,
/// so the estimate never overestimates.
pub(crate) trait Toll {
    /// On a step onto `cell` (an index into the window's cells) on
    /// stack layer `k`.
    fn step(&self, k: usize, cell: usize) -> f64;
    /// On a via at `cell`.
    fn via(&self, cell: usize) -> f64;
}

/// The cheapest way across `window` from `from` to `to` (each a point
/// and its layers as a bitmask), on cells `shut` leaves open (one Vec
/// per stack layer), with a via where `no_via` leaves one open; each step's cost times `toll`'s. The way's states, start
/// first (`k * window.cells() + cell`), or why there's none.
pub(crate) fn find_path(
    job: &Job,
    window: &Window,
    shut: &[Vec<bool>],
    no_via: &[bool],
    ends: ((Pt, u32), (Pt, u32)),
    how: Steps,
    toll: Option<&dyn Toll>,
) -> Result<Vec<usize>, NoWay> {
    let grid = Grid {
        window,
        shut,
        no_via,
    };
    find_path_after(LOOK_FIRST, job, &grid, ends, how, toll)
}

/// [`find_path`] on `grid`, after looking at up to `look_first` states
/// round the end for whether it's boxed in ([`Grid::cut_off`]). With 0 it
/// only searches; what it finds is the same.
pub(super) fn find_path_after(
    look_first: usize,
    job: &Job,
    grid: &Grid,
    ends: ((Pt, u32), (Pt, u32)),
    how: Steps,
    toll: Option<&dyn Toll>,
) -> Result<Vec<usize>, NoWay> {
    let &Grid {
        window,
        shut,
        no_via,
    } = grid;
    let maze = &tuning::current().maze;
    let via_cost = tuning::current().topo.via_cost;
    let (from, to) = ends;
    let stack = &job.setup.stack;
    let first_of = |layers: u32| {
        stack
            .iter()
            .copied()
            .find(|layer| layers & layer_bit(*layer) != 0)
    };
    let n = window.cells();
    let inner = stack.iter().any(|l| matches!(l, CopperLayer::Inner(_)));
    let face: Vec<f64> = stack
        .iter()
        .map(|l| {
            if inner && !matches!(l, CopperLayer::Inner(_)) {
                OUTER
            } else {
                1.0
            }
        })
        .collect();
    let prefer = |k: usize, step: usize| -> f64 {
        if !how.prefer {
            return 1.0;
        }
        let (di, dj) = STEPS[step];
        if di != 0 && dj != 0 {
            1.0 + (maze.against - 1.0) / 2.0
        } else if (dj == 0) == across(stack[k], k) {
            1.0
        } else {
            maze.against
        }
    };

    // What each step costs, before any toll or bend.
    let steps: Vec<[f64; 8]> = (0..stack.len())
        .map(|k| {
            std::array::from_fn(|d| {
                let length = match STEPS[d] {
                    (0, _) | (_, 0) => 1.0,
                    _ => std::f64::consts::SQRT_2,
                };
                window.pitch * length * face[k] * prefer(k, d)
            })
        })
        .collect();

    let states = stack.len() * n;
    let mut seen = Seen::new(window);
    seen.note(window.snap(from.0));
    seen.note(window.snap(to.0));
    let way = NOTES.with_borrow_mut(|notes| {
        notes.begin(states);
        let mut heap = BinaryHeap::new();

        let goal = window.snap(to.0);
        let goals: Vec<usize> = (0..stack.len())
            .filter(|k| to.1 & layer_bit(stack[*k]) != 0)
            .flat_map(|k| {
                window
                    .near(goal, to.0)
                    .into_iter()
                    .map(move |cell| k * n + window.index(cell))
            })
            .filter(|s| !shut[s / n][s % n])
            .collect();
        let guess = |k: usize, cell: (usize, usize)| {
            let off = if to.1 & layer_bit(stack[k]) == 0 {
                via_cost
            } else {
                0.0
            };
            let far = if how.square {
                window.level_and_upright(cell, goal)
            } else {
                window.octile(cell, goal)
            };
            far + off
        };

        for k in 0..stack.len() {
            if from.1 & layer_bit(stack[k]) == 0 {
                continue;
            }
            for cell in window.near(window.snap(from.0), from.0) {
                let at = window.index(cell);
                if shut[k][at] {
                    continue;
                }
                let g = from.0.distance(window.at(cell)) * face[k];
                let s = k * n + at;
                if (g as f32) < notes.at(s).cost {
                    *notes.at(s) = Note {
                        cost: g as f32,
                        ..notes.fresh()
                    };
                    heap.push(Open::new(g + guess(k, cell), g, s));
                }
            }
        }
        if heap.is_empty() {
            return Err(NoWay {
                reason: "The start is too close to another net's copper".into(),
                near: first_of(from.1).map(|layer| (from.0, layer)),
            });
        }
        if goals.is_empty() {
            return Err(NoWay {
                reason: "The end is too close to another net's copper".into(),
                near: first_of(to.1).map(|layer| (to.0, layer)),
            });
        }

        let starts: Vec<usize> = heap.iter().map(|open| open.state as usize).collect();
        if let Some(s) = grid.cut_off(&starts, &goals, to.0, look_first, &mut seen) {
            return Err(NoWay {
                reason: NO_WAY.into(),
                near: Some((window.at(window.cell(s % n)), stack[s / n])),
            });
        }

        let mut looked = 0;
        let mut nearest: Option<(f64, Pt, CopperLayer)> = None;
        let mut found = None;
        while let Some(Open { state, .. }) = heap.pop() {
            let s = state as usize;
            let note = notes.at(s);
            if note.closed {
                continue;
            }
            note.closed = true;
            let (g, came_here) = (f64::from(note.cost), note.came);
            looked += 1;
            let (k, at) = (s / n, s % n);
            let cell = window.cell(at);
            seen.note(cell);
            let here = window.at(cell);
            let left = here.distance(to.0);
            if nearest.is_none_or(|(best, _, _)| left < best) {
                nearest = Some((left, here, stack[k]));
            }
            if goals.contains(&s) {
                found = Some(s);
                break;
            }
            if looked > maze.search_limit {
                break;
            }
            let mut relax = |(k, cell, at): (usize, (usize, usize), usize), g: f64, how: u8| {
                let next = k * n + at;
                let note = notes.at(next);
                if note.closed || (g as f32) >= note.cost {
                    return;
                }
                note.cost = g as f32;
                note.parent = state;
                note.came = how;
                heap.push(Open::new(g + guess(k, cell), g, next));
            };
            let here_shut = &shut[k];
            for (d, (di, dj)) in STEPS.iter().enumerate() {
                if how.square && *di != 0 && *dj != 0 {
                    continue;
                }
                let (i, j) = (cell.0 as i64 + di, cell.1 as i64 + dj);
                if i < 0 || j < 0 || i as usize >= window.nx || j as usize >= window.ny {
                    continue;
                }
                let next = (i as usize, j as usize);
                let next_at = window.index(next);
                if here_shut[next_at] {
                    continue;
                }
                let diagonal = *di != 0 && *dj != 0;
                if diagonal
                    && (here_shut[window.index((next.0, cell.1))]
                        || here_shut[window.index((cell.0, next.1))])
                {
                    continue;
                }
                let mut step = steps[k][d];
                if let Some(toll) = toll {
                    step *= toll.step(k, next_at);
                }
                if came_here < VIA && usize::from(came_here) != d {
                    step += maze.bend_cost;
                }
                relax((k, next, next_at), g + step, d as u8);
            }
            if stack.len() > 1 && came_here != VIA && !no_via[at] {
                let via = match toll {
                    Some(toll) => via_cost * toll.via(at),
                    None => via_cost,
                };
                for (k2, other) in shut.iter().enumerate() {
                    if k2 != k && !other[at] {
                        relax((k2, cell, at), g + via, VIA);
                    }
                }
            }
        }

        let Some(last) = found else {
            return Err(NoWay {
                reason: NO_WAY.into(),
                near: nearest.map(|(_, at, layer)| (at, layer)),
            });
        };
        let mut path = vec![last];
        let mut at = last;
        while notes.at(at).parent != NONE {
            at = notes.at(at).parent as usize;
            path.push(at);
        }
        path.reverse();
        Ok(path)
    });
    NOTES.with_borrow_mut(Notes::end);
    searched(way.is_err().then_some(seen));
    way
}

/// `path` as runs, layer by layer, from `from` to `to`, straightened.
pub(crate) fn runs_of(
    window: &Window,
    stack: &[CopperLayer],
    path: &[usize],
    from: Pt,
    to: Pt,
) -> Vec<Run> {
    let n = window.cells();
    let Some(&first) = path.first() else {
        return Vec::new();
    };
    let mut runs = Vec::new();
    let mut run = Run {
        layer: stack[first / n],
        line: vec![from],
    };
    for &s in path {
        let (layer, p) = (stack[s / n], window.at(window.cell(s % n)));
        if layer != run.layer {
            let next = Run {
                layer,
                line: vec![p],
            };
            runs.push(std::mem::replace(&mut run, next));
        } else {
            run.line.push(p);
        }
    }
    run.line.push(to);
    runs.push(run);
    for run in &mut runs {
        run.line = straighten(std::mem::take(&mut run.line));
    }
    runs
}

/// The corridor on `map` that follows `runs`: threaded layer by layer,
/// or the whole way at once if that fails (Maze's fallback).
pub(crate) fn follow(
    job: &Job,
    map: &Map,
    runs: &[Run],
    from: (Pt, u32),
    to: (Pt, u32),
) -> Result<Plan, NoWay> {
    thread_layers(job, map, runs, THREAD_SLACK).or_else(|_| {
        let mut every: Vec<Pt> = Vec::new();
        for p in runs.iter().flat_map(|run| run.line.iter().copied()) {
            if every.last() != Some(&p) {
                every.push(p);
            }
        }
        thread(job, map, &every, from, to, THREAD_SLACK)
    })
}

/// The route `request` asks for, along `runs` (a way found on the grid):
/// threaded onto the map, then pulled tight. Or why it can't be.
pub(crate) fn lay_runs(job: &Job, request: Request, runs: &[Run]) -> Result<Laying, Why> {
    let ready = Ready::new(job, request)?;
    let plan = follow(job, &ready.map, runs, ready.from, ready.to)
        .map_err(|no| diagnose(job.router, ready.start, ready.half, no))?;
    ready.shape(job, &plan, &BandShaper)
}

impl MazeFinder {
    /// One try on `window`, `demand` priced if it's given: the runs of the
    /// way found, layer by layer.
    fn search(
        &self,
        job: &Job,
        map: &Map,
        window: &Window,
        (from, to): ((Pt, u32), (Pt, u32)),
        demand: Option<&DemandMap>,
        eased: bool,
    ) -> Result<Vec<Run>, NoWay> {
        let stack = &job.setup.stack;
        // Each layer's blocked cells.
        let shut: Vec<Vec<bool>> = stack
            .iter()
            .map(|layer| {
                if eased {
                    let lane = (map.start(), map.half());
                    blocked_eased(job, lane, [from.0, to.0], window, *layer)
                } else {
                    blocked(job, map, window, *layer)
                }
            })
            .collect();
        let no_via = no_vias(job, map.start(), job.setup.via.0 / 2.0, window);
        let wanted = demand.map(|map| Wanted::new(map, window));
        let toll = wanted.as_ref().map(|w| w as &dyn Toll);
        let how = Steps {
            prefer: self.prefer,
            ..Steps::of(job, map.start().net)
        };
        let path = find_path(job, window, &shut, &no_via, (from, to), how, toll)?;
        Ok(runs_of(window, stack, &path, from.0, to.0))
    }
}

impl Finder for MazeFinder {
    fn find(
        &self,
        job: &Job,
        map: &Map,
        from: (Pt, u32),
        to: (Pt, u32),
        steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        let by = By::Maze {
            prefer: self.prefer,
        };
        remembered(by, (job, map), (from, to), steer, || {
            self.look(job, map, from, to, steer)
        })
    }
}

impl MazeFinder {
    /// [`Finder::find`], searching.
    pub(super) fn look(
        &self,
        job: &Job,
        map: &Map,
        from: (Pt, u32),
        to: (Pt, u32),
        steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        let outline = &job.setup.outline.outline;
        let demand = steer
            .demand
            .and_then(|d| d.map_for(from.0, to.0))
            .filter(|map| map.layers() == job.setup.stack.len());
        let (ends, demand) = ((from, to), demand.as_ref());
        let Some(window) =
            Window::round(from.0, to.0, outline, Some(tuning::current().maze.margin))
        else {
            return Err(NoWay {
                reason: "The board has no outline".into(),
                near: None,
            });
        };
        let strict = match self.search(job, map, &window, ends, demand, false) {
            Err(no) if no.reason == NO_WAY => {
                let near = area(from.0, to.0, outline, Some(tuning::current().maze.margin));
                let whole = area(from.0, to.0, outline, None);
                match Window::round(from.0, to.0, outline, None) {
                    Some(all) if near != whole => self.search(job, map, &all, ends, demand, false),
                    _ => Err(no),
                }
            }
            found => found,
        };
        match strict {
            Ok(runs) => follow(job, map, &runs, from, to),
            Err(no) if tuning::current().maze.ease > 0.0 => self
                .search(job, map, &window, ends, demand, true)
                .and_then(|runs| follow(job, map, &runs, from, to))
                .map_err(|_| no),
            Err(no) => Err(no),
        }
    }
}

/// Searches a fine grid on every layer, then follows that path.
pub static MAZE: Staged = Staged {
    id: "maze",
    name: "Maze",
    about: "Searches a fine grid on every layer, vias included",
    can: Can {
        steer: false,
        vias: true,
    },
    finder: &MazeFinder { prefer: false },
    shaper: &BandShaper,
};

#[cfg(test)]
mod tests {
    use super::{Notes, Open, NONE};

    #[test]
    fn a_search_sees_nothing_another_noted() {
        let mut notes = Notes {
            all: Vec::new(),
            search: u16::MAX - 1,
        };
        // Past where the numbers start again, too.
        for states in [4, 4, 9, 2, 9] {
            notes.begin(states);
            for state in 0..states {
                let note = notes.at(state);
                assert!(note.cost.is_infinite() && note.parent == NONE && !note.closed);
                (note.cost, note.parent, note.closed) = (1.0, 0, true);
            }
            assert!((0..states).all(|state| notes.at(state).closed));
        }
    }

    #[test]
    fn states_wait_in_order_of_guess_then_the_larger_cost() {
        let values = [0.0, 1e-9, 0.1, 0.5, 1.0, 1.0 + f64::EPSILON, 7.25, 1e6];
        for (a, b) in values.iter().flat_map(|a| values.map(|b| (*a, b))) {
            for (c, d) in values.iter().flat_map(|c| values.map(|d| (*c, d))) {
                let (x, y) = (Open::new(a, c, 1), Open::new(b, d, 2));
                let want = b.total_cmp(&a).then(c.total_cmp(&d));
                assert_eq!(x.cmp(&y), want);
                assert_eq!((x < y, x <= y), (want.is_lt(), want.is_le()));
                assert_eq!((x > y, x >= y), (want.is_gt(), want.is_ge()));
            }
        }
    }
}
