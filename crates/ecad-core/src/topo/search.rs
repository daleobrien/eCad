//! Finding a corridor: an A* search over the free triangles of every
//! layer. Going from one triangle to the next costs the distance between
//! the middles of the sides crossed; a via, from the middle of a triangle
//! to the triangle under it on another layer, costs [`VIA_COST`] more.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use super::{Face, Leg, Map, Plan, SEARCH_LIMIT, VIA_COST};
use crate::board_copper::{layer_bit, polygon_contains};
use crate::geometry::{Geometry, Pt, Rect};
use crate::route::Router;

/// A triangle on a layer (by its place in [`Map::layers`]).
type Node = (usize, Face);

/// How a triangle was reached.
#[derive(Copy, Clone, Debug)]
enum Link {
    /// Across a side, its left and right ends.
    Side(Pt, Pt),
    /// By a via at this point, from another layer.
    Via(Pt),
}

/// The best way found to a triangle so far.
#[derive(Copy, Clone, Debug)]
struct Reached {
    /// The cost to get here.
    cost: f64,
    /// Where it came in.
    at: Pt,
    from: Option<(Node, Link)>,
}

/// A triangle waiting to be looked at, cheapest guess first.
struct Open {
    guess: f64,
    cost: f64,
    node: Node,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    // Reversed, so the heap gives the smallest guess first.
    fn cmp(&self, other: &Self) -> Ordering {
        other.guess.total_cmp(&self.guess)
    }
}

impl Map {
    /// A corridor from `from` (on any of the layers in the bitmask
    /// `from_layers`) to `to` (on any of `to_layers`), or why there's none.
    pub fn search(
        &self,
        router: &Router,
        from: Pt,
        from_layers: u32,
        to: Pt,
        to_layers: u32,
    ) -> Result<Plan, String> {
        self.find(router, (from, from_layers), (to, to_layers), true)
    }

    /// A corridor from `from` to `to` on `layer` alone, without vias.
    pub fn search_on(
        &self,
        router: &Router,
        from: Pt,
        to: Pt,
        layer: crate::board::CopperLayer,
    ) -> Result<Leg, String> {
        let on = layer_bit(layer);
        let mut plan = self.find(router, (from, on), (to, on), false)?;
        plan.legs.pop().ok_or_else(|| "No way through".to_string())
    }

    /// The search, from `from` on any of its layers (a bitmask) to `to` on
    /// any of its, changing layer by vias if `vias`.
    fn find(
        &self,
        router: &Router,
        (from, from_layers): (Pt, u32),
        (to, to_layers): (Pt, u32),
        vias: bool,
    ) -> Result<Plan, String> {
        let at = |p: Pt, layers: u32| -> Vec<Node> {
            self.layers
                .iter()
                .enumerate()
                .filter(|(_, space)| layers & layer_bit(space.layer) != 0)
                .flat_map(|(i, space)| space.faces_at(p).into_iter().map(move |f| (i, f)))
                .collect()
        };
        let starts = at(from, from_layers);
        if starts.is_empty() {
            return Err("The start is too close to another net's copper".into());
        }
        let ends = at(to, to_layers);
        if ends.is_empty() {
            return Err("The end is too close to another net's copper".into());
        }

        let mut reached: HashMap<Node, Reached> = HashMap::new();
        let mut open = BinaryHeap::new();
        for node in starts {
            reached.insert(
                node,
                Reached {
                    cost: 0.0,
                    at: from,
                    from: None,
                },
            );
            open.push(Open {
                guess: from.distance(to),
                cost: 0.0,
                node,
            });
        }
        let mut fits: HashMap<Node, bool> = HashMap::new();
        let mut looked = 0;
        while let Some(Open { cost, node, .. }) = open.pop() {
            let here = reached[&node];
            if cost > here.cost + 1e-9 {
                continue;
            }
            if ends.contains(&node) {
                return Ok(self.plan(&reached, node, from, to));
            }
            looked += 1;
            if looked > SEARCH_LIMIT {
                break;
            }
            let (layer, face) = node;
            let space = &self.layers[layer];
            let mut next: Vec<(Node, f64, Pt, Link)> = space
                .crossings(face)
                .into_iter()
                .map(|c| {
                    let middle = (c.left + c.right) * 0.5;
                    let cost = here.cost + here.at.distance(middle);
                    ((layer, c.next), cost, middle, Link::Side(c.left, c.right))
                })
                .collect();
            let came_by_via = matches!(here.from, Some((_, Link::Via(_))));
            if vias && self.layers.len() > 1 && !came_by_via {
                let p = space.middle(face);
                let fits = *fits.entry(node).or_insert_with(|| self.via_fits(router, p));
                if fits {
                    let cost = here.cost + here.at.distance(p) + VIA_COST;
                    for (other, below) in self.layers.iter().enumerate() {
                        if other == layer {
                            continue;
                        }
                        for f in below.faces_at(p) {
                            next.push(((other, f), cost, p, Link::Via(p)));
                        }
                    }
                }
            }
            for (to_node, cost, at, link) in next {
                let better = reached
                    .get(&to_node)
                    .is_none_or(|seen| cost < seen.cost - 1e-9);
                if better {
                    reached.insert(
                        to_node,
                        Reached {
                            cost,
                            at,
                            from: Some((node, link)),
                        },
                    );
                    open.push(Open {
                        guess: cost + at.distance(to),
                        cost,
                        node: to_node,
                    });
                }
            }
        }
        Err("No way through: every way is blocked by other nets' copper".into())
    }

    /// The legs of the corridor that ends at `end`, walking back from it.
    fn plan(&self, reached: &HashMap<Node, Reached>, end: Node, from: Pt, to: Pt) -> Plan {
        let mut steps: Vec<(Node, Option<Link>)> = Vec::new();
        let mut node = end;
        loop {
            let link = reached[&node].from;
            steps.push((node, link.map(|(_, link)| link)));
            match link {
                Some((before, _)) => node = before,
                None => break,
            }
        }
        steps.reverse();
        let layer_of = |node: Node| self.layers[node.0].layer;
        let mut legs = Vec::new();
        let mut leg = Leg {
            layer: layer_of(steps[0].0),
            from,
            to: from,
            portals: Vec::new(),
        };
        for (node, link) in steps {
            match link {
                Some(Link::Side(left, right)) => leg.portals.push((left, right)),
                Some(Link::Via(p)) => {
                    leg.to = p;
                    let next = Leg {
                        layer: layer_of(node),
                        from: p,
                        to: p,
                        portals: Vec::new(),
                    };
                    legs.push(std::mem::replace(&mut leg, next));
                }
                None => {}
            }
        }
        leg.to = to;
        legs.push(leg);
        Plan { legs }
    }

    /// Whether a via fits at `p`: inside the board, clear of its edge and
    /// of every other net's copper on every layer.
    pub fn via_fits(&self, router: &Router, p: Pt) -> bool {
        let limits = router.limits();
        let r = self.via_radius;
        if !polygon_contains(&self.outline, p) {
            return false;
        }
        let n = self.outline.len();
        let edge = limits.fab.edge + r;
        if (0..n).any(|i| {
            Geometry::distance_to_segment(p, self.outline[i], self.outline[(i + 1) % n]) < edge
        }) {
            return false;
        }
        let reach = r + limits.widest_gap();
        let index = router.index();
        index
            .near(u32::MAX, Rect::from_corners(p, p).inset(reach))
            .into_iter()
            .map(|s| &index.shapes[s])
            .filter(|shape| !self.start.owns(shape))
            .all(|shape| {
                let needs = router.needs(self.start, shape).max(limits.fab.via_gap);
                shape.distance_to_segment(p, p) >= needs + r - 1e-6
            })
    }
}
