//! Finding a corridor: an A* search over the free triangles of every
//! layer. Going from one triangle to the next costs the distance between
//! the middles of the sides crossed; a via, from the middle of a triangle
//! to the triangle under it on another layer, costs `tuning.topo.via_cost` more. On a
//! board with inner layers, the outer ones cost a little more ([`OUTER`]).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::fast_hash::FastMap;

use super::{Face, Leg, Map, Plan, Steer};
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::geometry::polygon_contains;
use crate::geometry::{Geometry, Pt};
use crate::route::{Router, Start};
use crate::tuning;

/// Why a search found no way, and where it got stuck: the nearest it got
/// to the end, and on which layer.
#[derive(Clone, Debug, PartialEq)]
pub struct NoWay {
    pub reason: String,
    pub near: Option<(Pt, CopperLayer)>,
}

impl From<NoWay> for String {
    fn from(no: NoWay) -> String {
        no.reason
    }
}

impl std::fmt::Display for NoWay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

/// What a millimetre of track costs on the top or bottom of a board with
/// inner layers: a little more than inside, so a route that takes vias
/// anyway runs inside, and a long one goes in rather than the long way
/// round on the outside, leaving the outer layers for the parts' pads. A
/// short hop between pads on one face stays there.
pub(crate) const OUTER: f64 = 1.2;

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
    ) -> Result<Plan, NoWay> {
        self.find(
            router,
            (from, from_layers),
            (to, to_layers),
            true,
            Steer::default(),
        )
    }

    /// A corridor as [`Map::search`] finds, steered by `steer`: kept near
    /// its guide (the further from it, the more each millimetre costs, so
    /// the corridor passes each obstacle on the side the guide does), and
    /// on its painted layer where it's painted.
    pub fn search_along(
        &self,
        router: &Router,
        from: (Pt, u32),
        to: (Pt, u32),
        steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        self.find(router, from, to, true, steer)
    }

    /// A corridor from `from` to `to` on `layer` alone, without vias.
    pub fn search_on(
        &self,
        router: &Router,
        from: Pt,
        to: Pt,
        layer: CopperLayer,
    ) -> Result<Leg, NoWay> {
        self.search_on_along(router, from, to, layer, Steer::default())
    }

    /// A corridor from `from` to `to` on `layer` alone, without vias,
    /// steered by `steer`.
    pub fn search_on_along(
        &self,
        router: &Router,
        from: Pt,
        to: Pt,
        layer: CopperLayer,
        steer: Steer<'_>,
    ) -> Result<Leg, NoWay> {
        let on = layer_bit(layer);
        let mut plan = self.find(router, (from, on), (to, on), false, steer)?;
        plan.legs.pop().ok_or_else(|| NoWay {
            reason: "No way through".to_string(),
            near: None,
        })
    }

    /// The search, from `from` on any of its layers (a bitmask) to `to` on
    /// any of its, changing layer by vias if `vias`, steered by `steer`.
    fn find(
        &self,
        router: &Router,
        (from, from_layers): (Pt, u32),
        (to, to_layers): (Pt, u32),
        vias: bool,
        steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        let topo = &tuning::current().topo;
        // Without vias it stays on the layers it starts on.
        self.work_out(
            router,
            if vias {
                u32::MAX
            } else {
                from_layers | to_layers
            },
        );
        // What going from `a` to `b` on `layer` costs: its length, more away
        // from the guide or off the painted layer. Never less than its
        // length, so the search stays A*.
        let inner = self
            .layers
            .iter()
            .any(|(layer, _)| matches!(layer, CopperLayer::Inner(_)));
        let step = |a: Pt, b: Pt, layer: CopperLayer| {
            // With inner layers to use, a little more on the outer ones.
            let face = if inner && !matches!(layer, CopperLayer::Inner(_)) {
                OUTER
            } else {
                1.0
            };
            let length = a.distance(b) * face;
            if !steer.any() {
                return length;
            }
            // Averaged along it, so a long step across a small painted
            // area or past the guide still counts it.
            let n = ((length / topo.steer_sample).ceil() as usize).clamp(1, 64);
            let sum: f64 = (0..n)
                .map(|i| {
                    let t = (i as f64 + 0.5) / n as f64;
                    steer.factor(a + (b - a) * t, layer)
                })
                .sum();
            length * sum / n as f64
        };
        let at = |p: Pt, layers: u32| -> Vec<Node> {
            self.layers
                .iter()
                .enumerate()
                .filter(|(_, (layer, _))| layers & layer_bit(*layer) != 0)
                .filter_map(|(i, (_, space))| Some((i, space.get()?)))
                .flat_map(|(i, space)| space.faces_at(p).into_iter().map(move |f| (i, f)))
                .collect()
        };
        // The first of `layers` the board has, for saying where.
        let first_of = |layers: u32| {
            self.layers
                .iter()
                .map(|(layer, _)| *layer)
                .find(|layer| layers & layer_bit(*layer) != 0)
        };
        let starts = at(from, from_layers);
        if starts.is_empty() {
            return Err(NoWay {
                reason: "The start is too close to another net's copper".into(),
                near: first_of(from_layers).map(|layer| (from, layer)),
            });
        }
        let ends = at(to, to_layers);
        if ends.is_empty() {
            return Err(NoWay {
                reason: "The end is too close to another net's copper".into(),
                near: first_of(to_layers).map(|layer| (to, layer)),
            });
        }
        // How near the search got to the end, and where: where it's stuck.
        let mut nearest: Option<(f64, Pt, CopperLayer)> = None;

        let mut reached: FastMap<Node, Reached> = FastMap::default();
        let mut open = BinaryHeap::new();
        // The faces the search starts in, for a via at the start.
        let first = starts.clone();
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
        let mut fits: FastMap<(Node, u8), bool> = FastMap::default();
        // Where vias aren't to go in pads: places beside the end pads,
        // filed by the triangle they're in, a layer at a time.
        let beside: Vec<Pt> = [from, to]
            .into_iter()
            .flat_map(|end| beside_pads(router, self.start, end, self.via_radius))
            .collect();
        let mut beside_in: FastMap<Node, Vec<(u8, Pt)>> = FastMap::default();
        let mut filed = vec![beside.is_empty(); self.layers.len()];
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
            if looked > topo.search_limit {
                break;
            }
            let (layer, face) = node;
            let Some(space) = self.layers[layer].1.get() else {
                continue;
            };
            // Its corner nearest the end: on the copper in the way, when
            // that's what stops it (where it came in may be far back, in a
            // long triangle).
            let corner = space
                .corners(face)
                .into_iter()
                .min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)))
                .unwrap_or(here.at);
            let left = corner.distance(to);
            if nearest.is_none_or(|(best, _, _)| left < best) {
                nearest = Some((left, corner, space.layer));
            }
            let mut next: Vec<(Node, f64, Pt, Link)> = space
                .crossings(face)
                .into_iter()
                .map(|c| {
                    // Beside a guide, where the side is nearest it: a side
                    // can reach far over open board, and its middle would
                    // make the way beside the guide look a long way off it.
                    let through = match steer.guide.filter(|g| !g.exact) {
                        Some(guide) => guide.nearest_on(c.left, c.right),
                        None => (c.left + c.right) * 0.5,
                    };
                    let cost = here.cost + step(here.at, through, space.layer);
                    ((layer, c.next), cost, through, Link::Side(c.left, c.right))
                })
                .collect();
            if !std::mem::replace(&mut filed[layer], true) {
                for (spot, &p) in (3..).zip(&beside) {
                    for f in space.faces_at(p) {
                        beside_in.entry((layer, f)).or_default().push((spot, p));
                    }
                }
            }
            let came_by_via = matches!(here.from, Some((_, Link::Via(_))));
            if vias && self.layers.len() > 1 && !came_by_via {
                // At the face's middle, and at either end where the face
                // holds it: a via at an end pad goes in its middle anyway
                // (`laid::vias_to_pads`), and in a big face of open board
                // the middle can be far off the way.
                let at_from = first.contains(&node).then_some((1, from));
                let at_to = ends.contains(&node).then_some((2, to));
                let spots = std::iter::once((0, space.middle(face)))
                    .chain(at_from)
                    .chain(at_to)
                    .chain(beside_in.get(&node).into_iter().flatten().copied());
                for (spot, p) in spots {
                    let fits = *fits
                        .entry((node, spot))
                        .or_insert_with(|| self.via_fits(router, p));
                    if !fits {
                        continue;
                    }
                    let cost = here.cost + step(here.at, p, space.layer) + topo.via_cost;
                    for (other, (_, below)) in self.layers.iter().enumerate() {
                        let Some(below) = below.get().filter(|_| other != layer) else {
                            continue;
                        };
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
        Err(NoWay {
            reason: "No way through: every way is blocked by other nets' copper".into(),
            near: nearest.map(|(_, at, layer)| (at, layer)),
        })
    }

    /// The legs of the corridor that ends at `end`, walking back from it.
    fn plan(&self, reached: &FastMap<Node, Reached>, end: Node, from: Pt, to: Pt) -> Plan {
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
        let layer_of = |node: Node| self.layers[node.0].0;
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

    /// Whether a via fits at `p`: inside the board, clear of its edge, of
    /// every other net's copper on every layer and of its own net's vias.
    pub fn via_fits(&self, router: &Router, p: Pt) -> bool {
        via_fits(router, self.start, self.via_radius, &self.outline, p)
    }
}

/// How many ways out from an end pad [`beside_pads`] looks.
const WAYS_OUT: usize = 8;

/// Where vias aren't to go in pads, the places nearest `end` that a via
/// `radius` round just clears the pads of the route's net there, one each
/// way out. None where vias may go in pads, or `end` is in no pad.
fn beside_pads(router: &Router, start: Start, end: Pt, radius: f64) -> Vec<Pt> {
    /// Just clear of the pad, millimetres.
    const CLEAR: f64 = 0.01;
    if router.copper().vias_in_pads || !router.crowds_own_pad(start, end, radius) {
        return Vec::new();
    }
    (0..WAYS_OUT)
        .filter_map(|k| {
            let angle = std::f64::consts::TAU * k as f64 / WAYS_OUT as f64;
            let way = Pt::new(angle.cos(), angle.sin());
            // Far enough out to be clear, then halved down to the edge.
            let barred = |d: f64| router.crowds_own_pad(start, end + way * d, radius);
            let mut far = radius.max(CLEAR);
            while barred(far) {
                far *= 2.0;
                if far > 100.0 {
                    return None;
                }
            }
            let mut near = 0.0;
            while far - near > CLEAR {
                let mid = (near + far) / 2.0;
                if barred(mid) {
                    near = mid;
                } else {
                    far = mid;
                }
            }
            Some(end + way * far)
        })
        .collect()
}

/// Whether a via `via_radius` round fits at `p` for a route started on
/// `start`, on the board with `outline`: inside it, clear of its edge, of
/// every other net's copper on every layer, and of the route's own net's
/// vias by the fab's via gap (never a second via on top of one).
/// [`Map::via_fits`] without a map.
pub(crate) fn via_fits(
    router: &Router,
    start: Start,
    via_radius: f64,
    outline: &[Pt],
    p: Pt,
) -> bool {
    let limits = router.limits();
    let r = via_radius;
    if !polygon_contains(outline, p) {
        return false;
    }
    let n = outline.len();
    let edge = limits.fab.edge + r;
    if (0..n).any(|i| Geometry::distance_to_segment(p, outline[i], outline[(i + 1) % n]) < edge) {
        return false;
    }
    crate::keepout::via_clear(&router.copper().keepouts, p, r) && router.via_clear(start, p, r)
}
