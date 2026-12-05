//! The schematic's wire router: lays a wire from one point to another on
//! the grid, round part bodies, never through another pin, label or wire's
//! corner (that would join them), never along another wire, crossing other
//! wires only where it must, and with as few corners as it can.
//!
//! A wire laid this way is marked `laid` ([`crate::model::Primitive`]):
//! moving its parts lays it again ([`crate::follow`]), while shaping it by
//! hand pins it, and it's left alone after that.

mod search;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Page, PrimitiveKind};
use crate::netlist::Netlist;
use crate::primitive::Extent;
use crate::GRID_PITCH;

/// A grid point, in whole grid steps.
pub(crate) type Cell = (i64, i64);

/// How far past the two ends the search may wander, in grid steps.
const MARGIN: i64 = 30;

/// What's on the sheet that a wire must keep off or may only cross.
pub(crate) struct Obstacles {
    /// Points a wire may not touch: part bodies, pins' lines, other pins
    /// and labels, and other wires' corners.
    blocked: HashSet<Cell>,
    /// Other wires, which a wire may cross but not run along or turn on.
    wires: Vec<Vec<Pt>>,
}

impl Obstacles {
    /// The obstacles on `page`, leaving out parts `ignore` (the wire being
    /// laid again, say).
    pub(crate) fn of(page: &Page, ignore: &[Uuid]) -> Self {
        let mut blocked = HashSet::new();
        let mut wires = Vec::new();
        for part in page.parts.iter().filter(|p| !ignore.contains(&p.id)) {
            // A part's body: everything but its pins and wires.
            let mut body: Option<Rect> = None;
            for item in &part.items {
                match item.kind {
                    PrimitiveKind::Wire => {
                        blocked.extend(item.points.iter().map(|p| cell(*p)));
                        wires.push(item.points.clone());
                    }
                    PrimitiveKind::NetLabel => {
                        if let Some(p) = item.points.first() {
                            blocked.insert(cell(*p));
                        }
                    }
                    PrimitiveKind::Pin => {
                        // The pin's end is where wires join; its line runs
                        // back into the part.
                        if let Some(&end) = item.points.first() {
                            blocked.extend(line_cells(end, item.pin_end()));
                        }
                    }
                    _ => {
                        let r = item.bounds();
                        body = Some(body.map_or(r, |b| b.union(r)));
                    }
                }
            }
            if let Some(body) = body {
                blocked.extend(rect_cells(body));
            }
        }
        Self { blocked, wires }
    }

    /// Whether a wire may pass through or turn at `c`.
    fn open(&self, c: Cell) -> bool {
        !self.blocked.contains(&c)
    }

    /// Whether another wire passes over `c` (so a wire can't turn there).
    fn on_wire(&self, c: Cell) -> bool {
        let p = point(c);
        self.wires.iter().any(|w| Netlist::is_on(p, w))
    }

    /// The cost of stepping from `a` to `b` next to it: refused (`None`)
    /// along another wire, dearer onto one (crossing it).
    fn step(&self, a: Cell, b: Cell) -> Option<u32> {
        let (pa, pb) = (point(a), point(b));
        let mid = Pt::new((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
        let mut cost = search::STEP;
        for w in self.wires.iter().filter(|w| Netlist::is_on(pb, w)) {
            if Netlist::is_on(mid, w) {
                return None;
            }
            cost += search::CROSS;
        }
        Some(cost)
    }
}

/// Lay a wire on `page` from `from` to `to` (both on the grid), keeping off
/// parts `ignore` don't count as obstacles. Its corners, `from` first and
/// `to` last; `None` when there's no way.
pub fn lay(page: &Page, from: Pt, to: Pt, ignore: &[Uuid]) -> Option<Vec<Pt>> {
    let obstacles = Obstacles::of(page, ignore);
    let (start, goal) = (cell(from), cell(to));
    let bounds = (
        (start.0.min(goal.0) - MARGIN, start.1.min(goal.1) - MARGIN),
        (start.0.max(goal.0) + MARGIN, start.1.max(goal.1) + MARGIN),
    );
    let cells = search::find(&obstacles, start, goal, bounds)?;
    let mut corners: Vec<Pt> = vec![from];
    for w in cells.windows(3) {
        let straight = (w[1].0 - w[0].0, w[1].1 - w[0].1) == (w[2].0 - w[1].0, w[2].1 - w[1].1);
        if !straight {
            corners.push(point(w[1]));
        }
    }
    corners.push(to);
    Some(corners)
}

pub(crate) fn cell(p: Pt) -> Cell {
    (
        (p.x / GRID_PITCH).round() as i64,
        (p.y / GRID_PITCH).round() as i64,
    )
}

pub(crate) fn point(c: Cell) -> Pt {
    Pt::new(c.0 as f64 * GRID_PITCH, c.1 as f64 * GRID_PITCH)
}

/// The grid points in or on `r`.
fn rect_cells(r: Rect) -> impl Iterator<Item = Cell> {
    let lo = |v: f64| (v / GRID_PITCH).ceil() as i64;
    let hi = |v: f64| (v / GRID_PITCH).floor() as i64;
    let (x0, x1, y0, y1) = (lo(r.min_x()), hi(r.max_x()), lo(r.min_y()), hi(r.max_y()));
    (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
}

/// The grid points along the straight line `a`–`b`, `a` included.
fn line_cells(a: Pt, b: Pt) -> Vec<Cell> {
    let steps = (a.distance(b) / GRID_PITCH).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|i| cell(a + (b - a) * (i as f64 / steps as f64)))
        .collect()
}
