//! Keeping nets apart when a drag ends: a wire that followed the drag may
//! have come to lie on another net's wire, pin or label, which would join
//! the two. Such a wire is laid another way here.
//!
//! What a drop does join is what was put there: a moved part's own pins,
//! labels and wires on whatever they landed on. Those nets count as one.

use std::collections::HashMap;

use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Page, Part, Primitive, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist, TOLERANCE};
use crate::primitive::Extent;
use crate::GRID_PITCH;

/// What a way costs beside its length in millimetres: each corner, being
/// off the grid, running through a part, and not being square.
const CORNER: f64 = 30.0;
const OFF_GRID: f64 = 50.0;
const THROUGH: f64 = 1_000.0;
const SLANTED: f64 = 10_000.0;

/// How far past its two ends a wire may go to get by, in millimetres.
const MARGIN: i64 = 200;

/// A wire, pin or label: something a net is made of.
struct Node {
    item: ItemRef,
    wire: bool,
    /// A wire's corners, or where a pin or label connects.
    points: Vec<Pt>,
    /// A label's name.
    name: String,
}

impl Node {
    fn of(item: ItemRef, primitive: &Primitive) -> Option<Node> {
        let points = &primitive.points;
        let (wire, points) = match primitive.kind {
            PrimitiveKind::Wire if points.len() >= 2 => (true, points.clone()),
            PrimitiveKind::Pin | PrimitiveKind::NetLabel => (false, vec![*points.first()?]),
            _ => return None,
        };
        let name = match primitive.kind {
            PrimitiveKind::NetLabel => primitive.text.trim().to_string(),
            _ => String::new(),
        };
        Some(Node {
            item,
            wire,
            points,
            name,
        })
    }

    /// Whether the two connect where they are, as [`Netlist`] has it.
    fn touches(&self, other: &Node) -> bool {
        match (self.wire, other.wire) {
            (true, true) => {
                self.points
                    .iter()
                    .any(|p| Netlist::is_on(*p, &other.points))
                    || other
                        .points
                        .iter()
                        .any(|p| Netlist::is_on(*p, &self.points))
            }
            (true, false) => Netlist::is_on(other.points[0], &self.points),
            (false, true) => Netlist::is_on(self.points[0], &other.points),
            (false, false) => self.points[0].distance(other.points[0]) < TOLERANCE,
        }
    }

    fn joins(&self, other: &Node) -> bool {
        (!self.name.is_empty() && self.name == other.name) || self.touches(other)
    }
}

fn nodes(parts: &[Part]) -> Vec<Node> {
    parts
        .iter()
        .flat_map(|part| {
            part.items.iter().enumerate().filter_map(|(item, p)| {
                let part = part.id;
                Node::of(ItemRef { part, item }, p)
            })
        })
        .collect()
}

/// Which of a number of things belong together.
struct Groups(Vec<usize>);

impl Groups {
    fn new(count: usize) -> Self {
        Self((0..count).collect())
    }

    fn of(&self, mut i: usize) -> usize {
        while self.0[i] != i {
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a] = b;
    }
}

/// The page's nodes, and the net each should be in.
struct Nets {
    nodes: Vec<Node>,
    net: Vec<usize>,
}

impl Nets {
    /// `before` is the parts as the drag began, `followers` the wires that
    /// followed it, and `laid` the new ones among them, each with the pin or
    /// label it was laid to.
    fn new(page: &Page, before: &[Part], followers: &[Uuid], laid: &[(Uuid, ItemRef)]) -> Self {
        let nodes = nodes(&page.parts);
        let index: HashMap<ItemRef, usize> =
            nodes.iter().enumerate().map(|(i, n)| (n.item, i)).collect();
        let mut groups = Groups::new(nodes.len());
        let before = self::nodes(before);
        for (i, a) in before.iter().enumerate() {
            for b in before[i + 1..].iter().filter(|b| a.joins(b)) {
                if let (Some(&a), Some(&b)) = (index.get(&a.item), index.get(&b.item)) {
                    groups.join(a, b);
                }
            }
        }
        for &(wire, end) in laid {
            let wire = ItemRef {
                part: wire,
                item: 0,
            };
            if let (Some(&a), Some(&b)) = (index.get(&wire), index.get(&end)) {
                groups.join(a, b);
            }
        }
        // What the drop itself put together.
        let placed: Vec<usize> = (0..nodes.len())
            .filter(|&i| !followers.contains(&nodes[i].item.part))
            .collect();
        for (k, &a) in placed.iter().enumerate() {
            for &b in &placed[k + 1..] {
                if nodes[a].touches(&nodes[b]) {
                    groups.join(a, b);
                }
            }
        }
        let net = (0..nodes.len()).map(|i| groups.of(i)).collect();
        Self { nodes, net }
    }

    fn wire(&self, id: Uuid) -> Option<usize> {
        self.nodes.iter().position(|n| n.item.part == id)
    }

    /// Whether node `i` touches anything of another net.
    fn strays(&self, i: usize) -> bool {
        (0..self.nodes.len())
            .any(|j| self.net[j] != self.net[i] && self.nodes[i].touches(&self.nodes[j]))
    }

    /// How many pieces the net of node `i` is in.
    fn pieces(&self, i: usize) -> usize {
        let own: Vec<&Node> = (0..self.nodes.len())
            .filter(|&j| self.net[j] == self.net[i])
            .map(|j| &self.nodes[j])
            .collect();
        let mut groups = Groups::new(own.len());
        for a in 0..own.len() {
            for b in a + 1..own.len() {
                if own[a].joins(own[b]) {
                    groups.join(a, b);
                }
            }
        }
        (0..own.len()).filter(|&k| groups.of(k) == k).count()
    }

    /// Lay wire `i` another way, touching no other net and leaving its own
    /// as whole as it was. False, and as it was, when there's no such way.
    fn lay_clear(&mut self, page: &mut Page, i: usize) -> bool {
        let id = self.nodes[i].item.part;
        let pieces = self.pieces(i);
        let was = self.nodes[i].points.clone();
        for way in ways(page, id, &was) {
            self.nodes[i].points = way;
            if !self.strays(i) && self.pieces(i) <= pieces {
                if let Some(part) = page.parts.iter_mut().find(|p| p.id == id) {
                    part.items[0].points = self.nodes[i].points.clone();
                }
                return true;
            }
        }
        self.nodes[i].points = was;
        false
    }
}

/// Lay again the `followers` that touch another net (see [`Nets::new`]).
/// False if some still do, for want of any other way.
pub(super) fn keep_apart(
    page: &mut Page,
    before: &[Part],
    followers: &[Uuid],
    laid: &[(Uuid, ItemRef)],
) -> bool {
    let mut nets = Nets::new(page, before, followers, laid);
    let wires: Vec<usize> = followers.iter().filter_map(|id| nets.wire(*id)).collect();
    // Twice, as one with no way round may have one once the others moved.
    for _ in 0..2 {
        for &i in &wires {
            if nets.strays(i) {
                nets.lay_clear(page, i);
            }
        }
    }
    !wires.iter().any(|&i| nets.strays(i))
}

/// Other ways for wire `id`, now through `path`, the best first. Each keeps
/// both ends, and may keep the corners from one of them on.
fn ways(page: &Page, id: Uuid, path: &[Pt]) -> Vec<Vec<Pt>> {
    let bodies: Vec<Rect> = page.parts.iter().filter_map(body).collect();
    let last = path.len() - 1;
    let mut spans: Vec<(usize, usize)> = (1..=last).map(|k| (0, k)).collect();
    spans.extend((1..last).map(|k| (k, last)));
    let mut found: Vec<(f64, Vec<Pt>)> = Vec::new();
    for (i, j) in spans {
        let (from, to) = (path[i], path[j]);
        if from.distance(to) < TOLERANCE {
            continue;
        }
        let laid = crate::wire_route::lay(page, from, to, &[id]);
        for middle in laid.into_iter().chain(shapes(from, to)) {
            let mut way = path[..i].to_vec();
            way.extend(middle);
            way.extend(&path[j + 1..]);
            way.dedup_by(|a, b| a.distance(*b) < TOLERANCE);
            found.push((cost(&way, &bodies), way));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, way)| way).collect()
}

/// Ways from `a` to `b` with up to two corners, by every column and row near
/// them (nearest `b` first). The router keeps to the grid, so ends off it
/// need these. Last a slanted line, which touches next to nothing.
fn shapes(a: Pt, b: Pt) -> Vec<Vec<Pt>> {
    let lines = |a: f64, b: f64| {
        let (low, high) = (a.min(b).floor() as i64, a.max(b).ceil() as i64);
        let mut at: Vec<f64> = (low - MARGIN..=high + MARGIN).map(|v| v as f64).collect();
        at.extend([a, b]);
        at.sort_by(|p, q| (p - b).abs().total_cmp(&(q - b).abs()));
        at
    };
    let columns = lines(a.x, b.x)
        .into_iter()
        .map(|x| vec![a, Pt::new(x, a.y), Pt::new(x, b.y), b]);
    let rows = lines(a.y, b.y)
        .into_iter()
        .map(|y| vec![a, Pt::new(a.x, y), Pt::new(b.x, y), b]);
    columns.chain(rows).chain([vec![a, b]]).collect()
}

fn cost(way: &[Pt], bodies: &[Rect]) -> f64 {
    let ends = [way[0], way[way.len() - 1]];
    let on_grid = |v: f64| (v - (v / GRID_PITCH).round() * GRID_PITCH).abs() < TOLERANCE;
    let mut cost = 0.0;
    for leg in way.windows(2) {
        let (a, b) = (leg[0], leg[1]);
        let (upright, level) = ((a.x - b.x).abs() < TOLERANCE, (a.y - b.y).abs() < TOLERANCE);
        cost += a.distance(b);
        if !upright && !level {
            cost += SLANTED;
        }
        // A leg in line with an end has to be where the end is.
        let off = (upright && !on_grid(a.x) && ends.iter().all(|e| (e.x - a.x).abs() > TOLERANCE))
            || (level && !on_grid(a.y) && ends.iter().all(|e| (e.y - a.y).abs() > TOLERANCE));
        if off {
            cost += OFF_GRID;
        }
        let through = |r: &&Rect| {
            a.x.min(b.x) < r.max_x()
                && a.x.max(b.x) > r.min_x()
                && a.y.min(b.y) < r.max_y()
                && a.y.max(b.y) > r.min_y()
        };
        cost += THROUGH * bodies.iter().filter(through).count() as f64;
    }
    let turns = way.windows(3).filter(|w| {
        let (p, q) = (w[1] - w[0], w[2] - w[1]);
        (p.x * q.y - p.y * q.x).abs() > TOLERANCE || p.x * q.x + p.y * q.y < 0.0
    });
    cost + CORNER * turns.count() as f64
}

/// A part's body: everything but its pins, wires and labels.
fn body(part: &Part) -> Option<Rect> {
    part.items
        .iter()
        .filter(|item| {
            !matches!(
                item.kind,
                PrimitiveKind::Pin | PrimitiveKind::Wire | PrimitiveKind::NetLabel
            )
        })
        .map(|item| item.bounds())
        .reduce(|a, b| a.union(b))
}

#[cfg(test)]
mod tests;
