//! A* over the grid: each state a grid point and the way the wire is
//! heading, so a corner can cost more than a step.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use super::{Cell, Obstacles};

/// The cost of one grid step, of a corner, and of crossing another wire.
pub(super) const STEP: u32 = 10;
pub(super) const CORNER: u32 = 30;
pub(super) const CROSS: u32 = 25;

/// The most states looked at before giving up.
const MOST: usize = 200_000;

const WAYS: [Cell; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// A state: where, and which way it arrived (`4` for the start).
type State = (Cell, usize);

/// The grid points from `start` to `goal` (both included) by the cheapest
/// way within `bounds`, if there is one.
pub(super) fn find(
    obstacles: &Obstacles,
    start: Cell,
    goal: Cell,
    bounds: (Cell, Cell),
) -> Option<Vec<Cell>> {
    if start == goal {
        return Some(vec![start]);
    }
    let inside = |c: Cell| {
        c.0 >= bounds.0 .0 && c.0 <= bounds.1 .0 && c.1 >= bounds.0 .1 && c.1 <= bounds.1 .1
    };
    let guess = |c: Cell| {
        let (dx, dy) = ((goal.0 - c.0).unsigned_abs(), (goal.1 - c.1).unsigned_abs());
        let turn = if dx > 0 && dy > 0 { CORNER } else { 0 };
        (dx + dy) as u32 * STEP + turn
    };
    let mut best: HashMap<State, u32> = HashMap::new();
    let mut came: HashMap<State, State> = HashMap::new();
    let mut open: BinaryHeap<Reverse<(u32, u32, State)>> = BinaryHeap::new();
    let first: State = (start, 4);
    best.insert(first, 0);
    open.push(Reverse((guess(start), 0, first)));
    let mut seen = 0;
    while let Some(Reverse((_, cost, state))) = open.pop() {
        if best.get(&state).is_some_and(|&b| b < cost) {
            continue;
        }
        let (at, heading) = state;
        if at == goal {
            return Some(path(&came, state));
        }
        seen += 1;
        if seen > MOST {
            return None;
        }
        for (way, d) in WAYS.iter().enumerate() {
            // Never straight back the way it came.
            if heading < 4 && (way + 2) % 4 == heading {
                continue;
            }
            let turning = heading < 4 && way != heading;
            // A corner can't sit on another wire: it would join it.
            if turning && obstacles.on_wire(at) {
                continue;
            }
            let next = (at.0 + d.0, at.1 + d.1);
            if !inside(next) || (next != goal && !obstacles.open(next)) {
                continue;
            }
            let Some(step) = obstacles.step(at, next) else {
                continue;
            };
            let cost = cost + step + if turning { CORNER } else { 0 };
            let state_next: State = (next, way);
            if best.get(&state_next).is_none_or(|&b| cost < b) {
                best.insert(state_next, cost);
                came.insert(state_next, state);
                open.push(Reverse((cost + guess(next), cost, state_next)));
            }
        }
    }
    None
}

/// The grid points of the way to `end`, from the start.
fn path(came: &HashMap<State, State>, end: State) -> Vec<Cell> {
    let mut cells = vec![end.0];
    let mut at = end;
    while let Some(&before) = came.get(&at) {
        cells.push(before.0);
        at = before;
    }
    cells.reverse();
    cells
}
