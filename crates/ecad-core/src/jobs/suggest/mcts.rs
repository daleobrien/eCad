//! Tree search (R15): Monte Carlo tree search over the best way's knot.
//! The connections the best way left unrouted, and the routes it laid in
//! their way, are laid again in many orders, each by either engine; the
//! best way's other routes are kept as they are. Each step of the tree is
//! "route this connection next, with this engine"; a rollout finishes the
//! knot in order with the first engine, then tries those left with narrow
//! ends. Nothing is random, so a run
//! repeats exactly. The budget is a number of routings, not a time.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::candidates::figures_of;
use super::rip_up::{distance, leaning, net_of};
use super::{grow, joined, plan_connection_in, put, Pours, Request, Suggestion, Why};
use crate::connections::End;
use crate::engine::small_via::may_give;
use crate::engine::{default_engine, RouteEngine};
use crate::footprint::Footprint;
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
use crate::shove::Pushable;
use crate::topo::Steer;
use crate::tuning;

/// The most connections laid again.
pub const MCTS_KNOT: usize = 5;
/// What tree search made of the connections asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Searched {
    /// One for each connection not joined, in `wanted`'s order: the best
    /// rollout's, or the best way's as given when nothing was searched.
    pub suggestions: Vec<Suggestion>,
    /// How many connections it laid again.
    pub knot: usize,
    /// How many rollouts ran (0: nothing to search).
    pub rollouts: usize,
    /// How many connections it routed, all rollouts together.
    pub routings: usize,
    /// Whether every order and engine of the knot was tried.
    pub exhausted: bool,
}

/// `wanted` routed again round its knot: `tried` are ways already
/// routed, best first. The connections the best left unrouted and the
/// routes it laid in their way are laid again in the order, and each by
/// the engine of `engines`, that a Monte Carlo tree search picks; the
/// best's other routes are kept as they are. At most about `budget`
/// connections are routed (the last rollout finishes). With `push`, a
/// connection no engine routes may push aside the copper in it (R16b);
/// a best way's route that pushed is never laid again. `go_on` is called
/// after each; `None` when it stopped the work.
#[allow(clippy::too_many_arguments)]
pub fn suggest_mcts(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    tried: &[&[Suggestion]],
    engines: &[&'static dyn RouteEngine],
    push: Option<&Pushable>,
    budget: usize,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Searched> {
    let Some(mut search) = Search::new(drawing, footprints, wanted, tried, engines, push) else {
        return Some(Searched {
            suggestions: tried.first().map(|t| t.to_vec()).unwrap_or_default(),
            knot: 0,
            rollouts: 0,
            routings: 0,
            exhausted: true,
        });
    };
    search.run(budget, go_on).ok()
}

/// Which child to go down to: the largest `total / visits + best.mcts_c *
/// sqrt(ln(parent) / visits)` among those not exhausted (each `(visits,
/// total, exhausted)`), the first on ties; `None` when all are exhausted.
pub(super) fn pick(children: &[(u32, f64, bool)], parent: u32) -> Option<usize> {
    let ln = f64::from(parent.max(1)).ln();
    let mut best: Option<(usize, f64)> = None;
    for (i, &(visits, total, exhausted)) in children.iter().enumerate() {
        if exhausted {
            continue;
        }
        let n = f64::from(visits.max(1));
        let value = total / n + tuning::current().best.mcts_c * (ln / n).sqrt();
        if best.is_none_or(|(_, b)| value > b) {
            best = Some((i, value));
        }
    }
    best.map(|(i, _)| i)
}

/// A rollout's reward, from 0 to 1: `done` of the `of` connections
/// searched made, and the whole result's `quality`. One more done always
/// earns more than any quality: `(done + 1 / (1 + quality.max(0))) /
/// (of + 1)`.
pub(super) fn reward(done: usize, of: usize, quality: f64) -> f64 {
    (done as f64 + 1.0 / (1.0 + quality.max(0.0))) / (of as f64 + 1.0)
}

/// The work was stopped by `go_on`.
struct Stopped;

/// What the best way did with one of `wanted`.
enum Was {
    Laid(Box<Laying>),
    Failed(Why),
    /// That run found it joined.
    Absent,
}

/// The base with some layings on it.
struct State {
    drawing: Drawing,
    router: Option<Router>,
    pours: Pours,
}

/// One step of the tree.
struct Node {
    /// The knot connection routed here and its engine (indices into the
    /// knot and `engines`); none at the root.
    step: Option<(usize, usize)>,
    /// What routing it gave; `None` when it was joined already.
    result: Option<Result<Laying, Why>>,
    parent: Option<usize>,
    children: Vec<usize>,
    /// Steps not yet tried from here, in order.
    untried: Vec<(usize, usize)>,
    visits: u32,
    total: f64,
    /// Every way on from here has been tried.
    exhausted: bool,
}

/// A search's setting: the best way's results, the knot, the base.
struct Search<'a> {
    footprints: &'a HashMap<String, Footprint>,
    /// What may be pushed aside, as the run began.
    push: Option<&'a Pushable>,
    netlist: Netlist,
    wanted: &'a [(End, End)],
    engines: Vec<&'static dyn RouteEngine>,
    /// The best way's suggestions, as given.
    given: Vec<Suggestion>,
    was: Vec<Was>,
    /// Indices into `wanted`: the stuck, then the routes in their way.
    knot: Vec<usize>,
    /// Absent ones that the board itself doesn't join.
    loose: Vec<usize>,
    /// Absent ones the board itself joins: left out for good.
    joined: Vec<bool>,
    /// Which of `wanted` may have narrow ends.
    narrows: Vec<bool>,
    /// The drawing with the best way's routes outside the knot put.
    base: Drawing,
    base_router: Router,
    routings: usize,
}

impl<'a> Search<'a> {
    /// The knot and base of `tried`'s best; `None` when there's nothing
    /// to search.
    fn new(
        drawing: &Drawing,
        footprints: &'a HashMap<String, Footprint>,
        wanted: &'a [(End, End)],
        tried: &[&[Suggestion]],
        engines: &[&'static dyn RouteEngine],
        push: Option<&'a Pushable>,
    ) -> Option<Self> {
        let best = tried.first()?;
        drawing
            .board_page_index()
            .and_then(|p| drawing.pages[p].board.as_ref())?;
        let engines = if engines.is_empty() {
            vec![default_engine()]
        } else {
            engines.to_vec()
        };
        let same = |s: &Suggestion, (from, to): &(End, End)| s.from == *from && s.to == *to;
        let was: Vec<Was> = wanted
            .iter()
            .map(|w| match best.iter().find(|s| same(s, w)) {
                Some(s) => match &s.result {
                    Ok(laying) => Was::Laid(Box::new(laying.clone())),
                    Err(why) => Was::Failed(why.clone()),
                },
                None => Was::Absent,
            })
            .collect();
        let router = Router::new(drawing, footprints)?;
        let nets: Vec<Option<usize>> = wanted.iter().map(|w| net_of(router.copper(), w)).collect();
        let narrows = nets
            .iter()
            .map(|net| net.is_some_and(|net| may_give(router.limits(), net)))
            .collect();
        // The stuck: those another way routed first.
        let failed: Vec<usize> = (0..wanted.len())
            .filter(|&i| matches!(was[i], Was::Failed(_)))
            .collect();
        let routed_elsewhere = |i: usize| {
            tried[1..]
                .iter()
                .any(|t| t.iter().any(|s| same(s, &wanted[i]) && s.result.is_ok()))
        };
        let mut knot: Vec<usize> = failed
            .iter()
            .copied()
            .filter(|&i| routed_elsewhere(i))
            .chain(failed.iter().copied().filter(|&i| !routed_elsewhere(i)))
            .take(tuning::current().best.mcts_stuck)
            .collect();
        if knot.is_empty() {
            return None;
        }
        // The routes in their way, nearest first.
        let stuck = knot.clone();
        let ats: Vec<_> = stuck
            .iter()
            .filter_map(|&i| match &was[i] {
                Was::Failed(why) => why.at,
                _ => None,
            })
            .collect();
        let mut near: Vec<(f64, usize)> = (0..wanted.len())
            .filter_map(|j| match &was[j] {
                // One that pushed copper aside stays: the others were laid
                // round that copper where it went.
                Was::Laid(laying) if laying.shoved.is_empty() => Some((j, &**laying)),
                _ => None,
            })
            .filter(|(j, _)| {
                !stuck
                    .iter()
                    .any(|&s| nets[s].is_some() && nets[s] == nets[*j])
            })
            .map(|(j, laying)| {
                let d = ats
                    .iter()
                    .map(|&at| distance(at, laying))
                    .fold(f64::INFINITY, f64::min);
                (d, j)
            })
            .filter(|(d, _)| *d <= tuning::current().best.mcts_reach)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let laid: Vec<Option<&Laying>> = was
            .iter()
            .map(|w| match w {
                Was::Laid(laying) => Some(&**laying),
                _ => None,
            })
            .collect();
        for (_, j) in near {
            if knot.len() >= MCTS_KNOT {
                break;
            }
            if knot.contains(&j) {
                continue;
            }
            // Those ending at a via of its are laid again with it, or it
            // stays.
            let with: Vec<usize> = leaning(&[j], &nets, &laid)
                .into_iter()
                .filter(|k| !knot.contains(k))
                .collect();
            let stays = |k: &usize| laid[*k].is_some_and(|l| !l.shoved.is_empty());
            if knot.len() + 1 + with.len() > MCTS_KNOT || with.iter().any(stays) {
                continue;
            }
            knot.push(j);
            knot.extend(with);
        }
        // The base: every route outside the knot put.
        let mut base = drawing.clone();
        for (i, w) in was.iter().enumerate() {
            if let Was::Laid(laying) = w {
                if !knot.contains(&i) {
                    put(&mut base, laying);
                }
            }
        }
        let base_router = Router::new(&base, footprints)?;
        let mut pours = Pours::default();
        let mut joined_now = vec![false; wanted.len()];
        let mut loose = Vec::new();
        for (i, (from, to)) in wanted.iter().enumerate() {
            if !matches!(was[i], Was::Absent) {
                continue;
            }
            if joined(drawing, footprints, &mut pours, from.at, to.at) {
                joined_now[i] = true;
            } else {
                loose.push(i);
            }
        }
        Some(Search {
            footprints,
            push,
            netlist: Netlist::new(drawing),
            wanted,
            engines,
            given: best.to_vec(),
            was,
            knot,
            loose,
            joined: joined_now,
            narrows,
            base,
            base_router,
            routings: 0,
        })
    }

    /// Search until the budget runs out or every way is tried: the best
    /// rollout, or the best way as given if none ran.
    fn run(&mut self, budget: usize, go_on: &mut dyn FnMut() -> bool) -> Result<Searched, Stopped> {
        let mut nodes = vec![Node {
            step: None,
            result: None,
            parent: None,
            children: Vec::new(),
            untried: self.untried(&[]),
            visits: 0,
            total: 0.0,
            exhausted: false,
        }];
        let mut best: Option<(Vec<Suggestion>, super::cost::Cost)> = None;
        let mut rollouts = 0;
        let size = self.knot.len() + self.loose.len();
        while self.routings < budget && !nodes[0].exhausted {
            // Select.
            let mut at = 0;
            while nodes[at].untried.is_empty() {
                let children: Vec<(u32, f64, bool)> = nodes[at]
                    .children
                    .iter()
                    .map(|&c| (nodes[c].visits, nodes[c].total, nodes[c].exhausted))
                    .collect();
                match pick(&children, nodes[at].visits) {
                    Some(k) => at = nodes[at].children[k],
                    None => break,
                }
            }
            if nodes[at].untried.is_empty() {
                // Every way on is tried (it would have been marked).
                break;
            }
            // Expand.
            let mut state = self.state(&nodes, at);
            let (c, e) = nodes[at].untried.remove(0);
            let i = self.knot[c];
            let result = self.route(&mut state, i, self.engines[e], true, go_on)?;
            let child = nodes.len();
            nodes.push(Node {
                step: Some((c, e)),
                result,
                parent: Some(at),
                children: Vec::new(),
                untried: Vec::new(),
                visits: 0,
                total: 0.0,
                exhausted: false,
            });
            nodes[at].children.push(child);
            let path = path_of(&nodes, child);
            let on_path: Vec<usize> = path
                .iter()
                .filter_map(|&n| nodes[n].step)
                .map(|s| s.0)
                .collect();
            nodes[child].untried = self.untried(&on_path);
            // Roll out.
            let mut results: HashMap<usize, Option<Result<Laying, Why>>> = HashMap::new();
            for &n in &path {
                if let Some((c, _)) = nodes[n].step {
                    results.insert(self.knot[c], nodes[n].result.clone());
                }
            }
            for c in 0..self.knot.len() {
                if on_path.contains(&c) {
                    continue;
                }
                let i = self.knot[c];
                let result = self.route(&mut state, i, self.engines[0], true, go_on)?;
                results.insert(i, result);
            }
            for k in 0..self.loose.len() {
                let i = self.loose[k];
                let result = self.route(&mut state, i, self.engines[0], true, go_on)?;
                results.insert(i, result);
            }
            // Those left, with narrow ends: last, as in rip-up.
            let left = self.knot.iter().chain(&self.loose).copied();
            let left: Vec<usize> = left
                .filter(|i| matches!(results.get(i), Some(Some(Err(_)))) && self.narrows[*i])
                .collect();
            for i in left {
                let result = self.route(&mut state, i, self.engines[0], false, go_on)?;
                results.insert(i, result);
            }
            rollouts += 1;
            // Score.
            let suggestions = self.suggestions(&results);
            let cost = figures_of(&suggestions).cost();
            if best
                .as_ref()
                .is_none_or(|(_, b)| cost.compare(b) == Ordering::Less)
            {
                best = Some((suggestions, cost));
            }
            // Back up.
            let done = results
                .values()
                .filter(|r| !matches!(r, Some(Err(_))))
                .count();
            let r = reward(done, size, cost.quality);
            let mut up = Some(child);
            while let Some(n) = up {
                nodes[n].visits += 1;
                nodes[n].total += r;
                up = nodes[n].parent;
            }
            // Exhausted.
            if on_path.len() == self.knot.len() {
                nodes[child].exhausted = true;
                let mut up = nodes[child].parent;
                while let Some(n) = up {
                    let done = nodes[n].untried.is_empty()
                        && nodes[n].children.iter().all(|&c| nodes[c].exhausted);
                    if !done {
                        break;
                    }
                    nodes[n].exhausted = true;
                    up = nodes[n].parent;
                }
            }
        }
        Ok(Searched {
            suggestions: best.map_or_else(|| self.given.clone(), |(s, _)| s),
            knot: self.knot.len(),
            rollouts,
            routings: self.routings,
            exhausted: nodes[0].exhausted,
        })
    }

    /// The steps from a node whose path holds the knot connections
    /// `on_path`: every other knot connection, in knot order, each with
    /// every engine.
    fn untried(&self, on_path: &[usize]) -> Vec<(usize, usize)> {
        (0..self.knot.len())
            .filter(|c| !on_path.contains(c))
            .flat_map(|c| (0..self.engines.len()).map(move |e| (c, e)))
            .collect()
    }

    /// The base with every laying on `node`'s path put, in order.
    fn state(&self, nodes: &[Node], node: usize) -> State {
        let mut state = State {
            drawing: self.base.clone(),
            router: Some(self.base_router.clone()),
            pours: Pours::default(),
        };
        for n in path_of(nodes, node) {
            let (Some((c, _)), Some(Ok(laying))) = (nodes[n].step, &nodes[n].result) else {
                continue;
            };
            state.pours.put(&mut state.drawing, laying);
            let request = request(&self.wanted[self.knot[c]]);
            grow(
                &mut state.router,
                &state.drawing,
                self.footprints,
                laying,
                request,
            );
        }
        state
    }

    /// Route connection `i` round what's on `state`'s board with `engine`,
    /// and put it there if it's found; `None` if it's joined already.
    /// With `full_width`, never with narrow ends. Each routing calls
    /// `go_on`.
    fn route(
        &mut self,
        state: &mut State,
        i: usize,
        engine: &'static dyn RouteEngine,
        full_width: bool,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Result<Laying, Why>>, Stopped> {
        let (from, to) = &self.wanted[i];
        if joined(
            &state.drawing,
            self.footprints,
            &mut state.pours,
            from.at,
            to.at,
        ) {
            return Ok(None);
        }
        let request = request(&self.wanted[i]);
        let result = match &state.router {
            Some(router) => plan_connection_in(
                router,
                &state.drawing,
                self.footprints,
                &self.netlist,
                &mut state.pours,
                request,
                Steer::default()
                    .with_engine(Some(engine))
                    .with_push(self.push)
                    .with_full_width(full_width),
            ),
            None => Err(Why::plain("There's no board")),
        };
        if let Ok(laying) = &result {
            state.pours.put(&mut state.drawing, laying);
            grow(
                &mut state.router,
                &state.drawing,
                self.footprints,
                laying,
                request,
            );
        }
        self.routings += 1;
        if !go_on() {
            return Err(Stopped);
        }
        Ok(Some(result))
    }

    /// A rollout's suggestions in `wanted`'s order: the best way's for
    /// those outside the knot, `results` for the knot and the loose (one
    /// joined left out).
    fn suggestions(
        &self,
        results: &HashMap<usize, Option<Result<Laying, Why>>>,
    ) -> Vec<Suggestion> {
        let mut out = Vec::new();
        for (i, (from, to)) in self.wanted.iter().enumerate() {
            let result = match (results.get(&i), &self.was[i]) {
                (Some(Some(result)), _) => result.clone(),
                (Some(None), _) => continue,
                (None, Was::Laid(laying)) => Ok((**laying).clone()),
                (None, Was::Failed(why)) => Err(why.clone()),
                (None, Was::Absent) => {
                    if self.joined[i] {
                        continue;
                    }
                    Err(Why::plain("No way found"))
                }
            };
            out.push(Suggestion {
                from: from.clone(),
                to: to.clone(),
                result,
            });
        }
        out
    }
}

/// The nodes from the root's first child down to `node`, in order.
fn path_of(nodes: &[Node], node: usize) -> Vec<usize> {
    let mut path = Vec::new();
    let mut at = Some(node);
    while let Some(n) = at {
        if nodes[n].step.is_some() {
            path.push(n);
        }
        at = nodes[n].parent;
    }
    path.reverse();
    path
}

/// The route a connection asks for, between its ends.
fn request((from, to): &(End, End)) -> Request {
    Request {
        from: from.at,
        from_layers: None,
        to: to.at,
        to_layers: None,
        width: None,
    }
}
