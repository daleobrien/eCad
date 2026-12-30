//! A look round the end before Maze searches ([`super::maze::find_path`]).
//! The search goes from the start, so with the end boxed in (copper all
//! round its pad, the usual reason there's no way) it would look at every
//! cell the start can reach before giving up: most of a crowded board.
//! Spreading out from the end runs out of cells at once. Then all that's
//! left to find is what the search would have reported: the cell nearest
//! the end that the start can reach, where the way gets stuck.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::maze::{Window, STEPS};
use super::memory::Seen;
use crate::geometry::Pt;

/// How many states to look at round an end before leaving it to the
/// search. A boxed-in end is nearly always in a handful; past this, looking
/// costs time that a search that finds a way has no use for.
pub(super) const LOOK_FIRST: usize = 4_000;

/// The grid searched: a state is a cell on a layer (`k * cells + cell`).
pub(super) struct Grid<'a> {
    pub window: &'a Window,
    /// The cells closed on each stack layer.
    pub shut: &'a [Vec<bool>],
    /// The cells no via fits on.
    pub no_via: &'a [bool],
}

/// How spreading out ended.
#[derive(Debug, PartialEq)]
enum Spread {
    /// It came to a state it was looking for.
    Met,
    /// It ran out of states: there's no way out.
    Closed,
    /// It looked at as many as it may.
    Unsure,
}

impl Grid<'_> {
    /// Spread out from `from` over every state a way can reach, those
    /// nearest `toward` first, until one is `wanted` or `most` have been
    /// looked at. Marks what it comes to in `seen`, and passes over what's
    /// marked. A way there is a way back, so it doesn't matter which end
    /// it starts from.
    fn spread(
        &self,
        from: &[usize],
        toward: (usize, usize),
        seen: &mut [bool],
        noted: &mut Seen,
        wanted: impl Fn(usize) -> bool,
        most: usize,
    ) -> Spread {
        let n = self.window.cells();
        let far = |cell: (usize, usize)| {
            let (dx, dy) = (cell.0.abs_diff(toward.0), cell.1.abs_diff(toward.1));
            Reverse(dx.max(dy))
        };
        let mut heap = BinaryHeap::new();
        for &s in from {
            if !std::mem::replace(&mut seen[s], true) {
                heap.push((far(self.window.cell(s % n)), s));
            }
        }
        let mut looked = 0;
        while let Some((_, s)) = heap.pop() {
            if wanted(s) {
                return Spread::Met;
            }
            if looked == most {
                return Spread::Unsure;
            }
            looked += 1;
            let (k, at) = (s / n, s % n);
            let (i, j) = self.window.cell(at);
            noted.note((i, j));
            let shut = &self.shut[k];
            for (di, dj) in STEPS {
                let Some(next) = self.window.beside((i, j), (di, dj)) else {
                    continue;
                };
                let to = self.window.index(next);
                // As the search steps: never diagonally past a closed cell.
                let corner = di != 0
                    && dj != 0
                    && (shut[self.window.index((next.0, j))]
                        || shut[self.window.index((i, next.1))]);
                if shut[to] || corner || std::mem::replace(&mut seen[k * n + to], true) {
                    continue;
                }
                heap.push((far(next), k * n + to));
            }
            if self.shut.len() > 1 && !self.no_via[at] {
                for (k2, other) in self.shut.iter().enumerate() {
                    let to = k2 * n + at;
                    if k2 != k && !other[at] && !std::mem::replace(&mut seen[to], true) {
                        heap.push((far((i, j)), to));
                    }
                }
            }
        }
        Spread::Closed
    }

    /// The state nearest `end` that `starts` reach, when `goals` (round
    /// `end`) are boxed in; `None` when they aren't, or it's for the search
    /// to find out: it looks at no more than `most` states round each end
    /// first, and a start boxed in as tightly is searched as fast.
    pub fn cut_off(
        &self,
        starts: &[usize],
        goals: &[usize],
        end: Pt,
        most: usize,
        noted: &mut Seen,
    ) -> Option<usize> {
        if most == 0 {
            return None;
        }
        let n = self.window.cells();
        let start = self.window.cell(starts.first()? % n);
        // What can't be reached from the start.
        let mut lost = vec![false; self.shut.len() * n];
        let met = |s: usize| starts.contains(&s);
        if self.spread(goals, start, &mut lost, noted, met, most) != Spread::Closed {
            return None;
        }
        let mut reached = vec![false; lost.len()];
        let around = self.window.snap(end);
        if self.spread(starts, around, &mut reached, noted, |_| false, most) == Spread::Closed {
            return None;
        }
        // Cells round the end, nearest first: rings of them, each kept
        // until no cell of a further ring can be nearer.
        let offset = self.window.at(around).distance(end);
        let mut waiting = BinaryHeap::new();
        for ring in 0..=self.window.nx().max(self.window.ny()) {
            for cell in self.window.ring(around, ring) {
                let bits = self.window.at(cell).distance(end).to_bits();
                waiting.push(Reverse((bits, self.window.index(cell))));
            }
            let sure = ((ring + 1) as f64 * self.window.pitch() - offset).max(0.0);
            while let Some(&Reverse((bits, at))) = waiting.peek() {
                if f64::from_bits(bits) >= sure {
                    break;
                }
                waiting.pop();
                noted.note(self.window.cell(at));
                for (k, shut) in self.shut.iter().enumerate() {
                    let s = k * n + at;
                    if shut[at] || lost[s] {
                        continue;
                    }
                    let met = |s: usize| reached[s];
                    if self.spread(&[s], start, &mut lost, noted, met, usize::MAX) == Spread::Met {
                        return Some(s);
                    }
                }
            }
        }
        None
    }
}
