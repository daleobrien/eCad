//! Rip-up and retry (R11): a second way of routing connections in turn.
//! A connection that fails takes up the routes laid earlier in the same
//! run that are in its way, is routed first, and they are laid again
//! after it (and with them any route ending at a via of theirs). One of
//! those that has no way any more may take up others in its way in turn
//! (`tuning.rip_up.chain`). That's kept only when every one of them routes
//! again, so it never makes the board worse and never loops. Copper already
//! on the board is never taken up.
//!
//! All of that is at full width. Those still open after it are tried once
//! more with narrow ends at tight pads ([`super::neck`]), last: laid in
//! turn, one would take room the others need, and wouldn't have room made
//! for it. So narrow ends never leave more open than none would.

use std::collections::{HashMap, HashSet, VecDeque};

use uuid::Uuid;

use super::{end_pads, grow, joined, plan_connection_in, Pours, Request, Suggestion, Why};
use crate::board::Via;
use crate::board_copper::BoardCopper;
use crate::connections::End;
use crate::engine::neck::may_narrow;
use crate::footprint::Footprint;
use crate::geometry::{Geometry, Pt};
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
use crate::topo::Steer;
use crate::tuning;

/// `wanted` routed in order as [`super::suggest_steered`] does, except that
/// a connection that fails takes up the routes this run laid in its way,
/// is routed first, and they are laid again after it; that's kept only
/// when all of them route again. Those left are then tried with narrow
/// ends. The results in `wanted`'s order (none
/// for a connection the board already joins), or `None` when `go_on`
/// stopped it.
pub fn suggest_rip_up(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    steer: Steer<'_>,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Vec<Suggestion>> {
    let netlist = Netlist::new(drawing);
    let each = &mut |_| go_on();
    let mut pass = Pass::first(drawing, footprints, &netlist, wanted, steer, each)?;
    pass.retry(go_on)?;
    pass.narrow(go_on)?;
    Some(pass.into_suggestions())
}

/// What's `open` on the board in `drawing` once `ways` (all of them laid)
/// are on it, routed by taking up `ways` too: with narrow ends, as `ways`
/// may have them. All of them again, in the order they're laid, then those
/// there's no way for; and whether it got to its end. Stopped by `go_on`,
/// what it had made room for so far is kept.
pub(super) fn take_up(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    ways: &[Suggestion],
    open: &[(End, End)],
    steer: Steer<'_>,
    go_on: &mut dyn FnMut() -> bool,
) -> (Vec<Suggestion>, bool) {
    let ends = |s: &Suggestion| (s.from.clone(), s.to.clone());
    let wanted: Vec<(End, End)> = ways.iter().map(ends).chain(open.iter().cloned()).collect();
    let mut drawing = drawing.clone();
    super::lay(&mut drawing, ways);
    let n = wanted.len();
    let router = Router::new(&drawing, footprints);
    let nets = match &router {
        Some(router) => wanted.iter().map(|w| net_of(router.copper(), w)).collect(),
        None => vec![None; n],
    };
    let mut laid: Vec<Option<Laying>> = ways.iter().map(|s| s.result.clone().ok()).collect();
    laid.resize(n, None);
    let mut pass = Pass {
        run: Run {
            drawing,
            router,
            footprints,
            netlist,
            pours: Pours::default(),
            steer: steer.with_full_width(false),
            wanted: &wanted,
        },
        nets,
        skipped: vec![false; n],
        laid,
        failed: vec![None; n],
        order: (0..ways.len()).collect(),
    };
    let mut on = true;
    for i in ways.len()..n {
        match pass.run.route(i) {
            Ok(laying) => {
                pass.laid[i] = Some(laying);
                pass.order.push(i);
            }
            Err(why) => pass.failed[i] = Some(why),
        }
        on = go_on();
        if !on {
            break;
        }
    }
    let ended = on && pass.retry(go_on).is_some();
    // In the order they're laid, as one may end at another's via.
    let all = pass.suggestions();
    let laid = pass.order.iter().map(|&i| all[i].clone());
    let not = all.iter().filter(|s| s.result.is_err()).cloned();
    (laid.chain(not).collect(), ended)
}

/// A run of routing `wanted` in turn: its working board, and for each
/// connection whether the board already joined it, its laying, or why
/// it failed. [`Pass::first`] is the plain way (as `suggest_steered`, but
/// at full width only); [`Pass::retry`] carries on from it with rip-up, so
/// Best of all routes each way once for both; [`Pass::narrow`] ends it.
pub(crate) struct Pass<'a> {
    run: Run<'a>,
    nets: Vec<Option<usize>>,
    skipped: Vec<bool>,
    laid: Vec<Option<Laying>>,
    failed: Vec<Option<Why>>,
    /// The connections laid, in the order they were laid.
    order: Vec<usize>,
}

impl<'a> Pass<'a> {
    /// Route `wanted` in turn on a copy of `drawing`, as
    /// [`super::suggest_steered`] does but with no narrow ends, handing
    /// `each` every suggestion as it's found; `None` when that stopped it.
    pub(crate) fn first(
        drawing: &Drawing,
        footprints: &'a HashMap<String, Footprint>,
        netlist: &'a Netlist,
        wanted: &'a [(End, End)],
        steer: Steer<'a>,
        each: &mut dyn FnMut(Suggestion) -> bool,
    ) -> Option<Self> {
        let router = Router::new(drawing, footprints);
        let n = wanted.len();
        let nets = match &router {
            Some(router) => wanted.iter().map(|w| net_of(router.copper(), w)).collect(),
            None => vec![None; n],
        };
        let mut pass = Pass {
            run: Run {
                drawing: drawing.clone(),
                router,
                footprints,
                netlist,
                pours: Pours::default(),
                steer: steer.with_full_width(true),
                wanted,
            },
            nets,
            skipped: vec![false; n],
            laid: vec![None; n],
            failed: vec![None; n],
            order: Vec::new(),
        };
        for (i, (from, to)) in wanted.iter().enumerate() {
            let run = &mut pass.run;
            if joined(&run.drawing, footprints, &mut run.pours, from.at, to.at) {
                pass.skipped[i] = true;
                continue;
            }
            let result = run.route(i);
            match result.clone() {
                Ok(laying) => {
                    pass.laid[i] = Some(laying);
                    pass.order.push(i);
                }
                Err(why) => pass.failed[i] = Some(why),
            }
            let (from, to) = (from.clone(), to.clone());
            if !each(Suggestion { from, to, result }) {
                return None;
            }
        }
        Some(pass)
    }

    /// Lay the routes `up` again, in turn, those of `i` staying where they
    /// are. One that has no way may take up those in its way, and they join
    /// the end of the line, `tuning.rip_up.chain` times in all and none of
    /// them more than twice. What was laid, in order; `Some(None)` when one
    /// couldn't be, `None` when `go_on` (called for each taking up) says to
    /// stop.
    #[allow(clippy::option_option)]
    fn lay_again(
        &mut self,
        i: usize,
        up: &[usize],
        go_on: &mut dyn FnMut() -> bool,
    ) -> Option<Option<Vec<usize>>> {
        let mut line: VecDeque<usize> = up.iter().copied().collect();
        let mut times: HashMap<usize, usize> = HashMap::new();
        let mut again: Vec<usize> = Vec::new();
        let mut left = tuning::current().rip_up.chain;
        while let Some(j) = line.pop_front() {
            let why = match self.run.route(j) {
                Ok(laying) => {
                    self.laid[j] = Some(laying);
                    again.push(j);
                    continue;
                }
                Err(why) => why,
            };
            let Some(at) = why.at.filter(|_| left > 0) else {
                return Some(None);
            };
            left -= 1;
            let mut more = in_the_way(at, j, &self.nets, &self.laid);
            more.retain(|k| *k != i && times.get(k).copied().unwrap_or(0) < 2);
            let laid: Vec<_> = self.laid.iter().map(Option::as_ref).collect();
            let leaning = leaning(&more, &self.nets, &laid);
            let stays = |k: &usize| *k == i || laid[*k].is_some_and(|l| !l.shoved.is_empty());
            if more.is_empty() || leaning.iter().any(stays) {
                return Some(None);
            }
            more.extend(leaning);
            for &k in &more {
                *times.entry(k).or_default() += 1;
                if let Some(laying) = self.laid[k].take() {
                    take_away(&mut self.run.drawing, &laying);
                }
            }
            again.retain(|k| !more.contains(k));
            self.run.router = Router::new(&self.run.drawing, self.run.footprints);
            self.run.pours.changed();
            line.push_front(j);
            line.extend(more);
            if !go_on() {
                return None;
            }
        }
        Some(Some(again))
    }

    /// Whether any connection failed.
    pub(crate) fn left_unrouted(&self) -> bool {
        self.failed.iter().any(Option::is_some)
    }

    /// Retry each connection that failed, taking up what this run laid in
    /// its way, kept only when all of it routes again. `go_on` is called
    /// after each try; `None` when that stopped it, with a try cut short
    /// undone. How many tries.
    pub(crate) fn retry(&mut self, go_on: &mut dyn FnMut() -> bool) -> Option<usize> {
        let n = self.failed.len();
        let mut tries = vec![0; n];
        let (mut taken, mut made) = (0, 0);
        for i in 0..n {
            while self.failed[i].is_some()
                && tries[i] < tuning::current().rip_up.retries
                && taken < tuning::current().rip_up.most
            {
                let Some(at) = self.failed[i].as_ref().and_then(|w| w.at) else {
                    break;
                };
                let mut blockers = in_the_way(at, i, &self.nets, &self.laid);
                let laid: Vec<_> = self.laid.iter().map(Option::as_ref).collect();
                let leaning = leaning(&blockers, &self.nets, &laid);
                // One that pushed copper aside can't be taken up.
                let stays = |j: &usize| laid[*j].is_some_and(|l| !l.shoved.is_empty());
                if blockers.is_empty() || leaning.iter().any(stays) {
                    break;
                }
                blockers.extend(leaning);
                // Take them up in the order they were laid.
                let up: Vec<usize> = self
                    .order
                    .iter()
                    .copied()
                    .filter(|j| blockers.contains(j))
                    .collect();
                let kept_drawing = self.run.drawing.clone();
                let kept_router = self.run.router.clone();
                let kept_laid = self.laid.clone();
                for &j in &up {
                    if let Some(laying) = self.laid[j].take() {
                        take_away(&mut self.run.drawing, &laying);
                    }
                }
                // Taken up from the middle of the run: the router is made
                // again, once a try.
                self.run.router = Router::new(&self.run.drawing, self.run.footprints);
                self.run.pours.changed();
                let mut all = true;
                match self.run.route(i) {
                    Ok(laying) => self.laid[i] = Some(laying),
                    Err(why) => {
                        all = false;
                        if why.at.is_some() {
                            self.failed[i] = Some(why);
                        }
                    }
                }
                let mut again = Vec::new();
                let mut stopped = false;
                if all {
                    match self.lay_again(i, &up, go_on) {
                        Some(Some(laid)) => again = laid,
                        Some(None) => all = false,
                        None => (all, stopped) = (false, true),
                    }
                }
                if all {
                    self.failed[i] = None;
                    self.order.retain(|j| !again.contains(j));
                    self.order.push(i);
                    self.order.extend(again);
                } else {
                    self.run.drawing = kept_drawing;
                    self.run.router = kept_router;
                    self.laid = kept_laid;
                }
                self.run.pours.changed();
                if stopped {
                    return None;
                }
                tries[i] += 1;
                taken += up.len();
                made += 1;
                if !go_on() {
                    return None;
                }
            }
        }
        Some(made)
    }

    /// Try each connection still open once more, with narrow ends where its
    /// net may have them. `go_on` is called after each; `None` when that
    /// stopped it. Nothing is taken up, so none that's laid is lost.
    pub(crate) fn narrow(&mut self, go_on: &mut dyn FnMut() -> bool) -> Option<()> {
        for i in 0..self.failed.len() {
            let may = self.failed[i].is_some()
                && self.run.router.as_ref().is_some_and(|router| {
                    self.nets[i].is_some_and(|net| may_narrow(router.limits(), net))
                });
            if !may {
                continue;
            }
            let run = &mut self.run;
            let (from, to) = &run.wanted[i];
            if joined(&run.drawing, run.footprints, &mut run.pours, from.at, to.at) {
                self.failed[i] = None;
                self.skipped[i] = true;
                continue;
            }
            let full_width = run.steer;
            run.steer = full_width.with_full_width(false);
            let result = run.route(i);
            run.steer = full_width;
            if let Ok(laying) = result {
                self.laid[i] = Some(laying);
                self.failed[i] = None;
                self.order.push(i);
            }
            if !go_on() {
                return None;
            }
        }
        Some(())
    }

    /// The results so far, one for each connection the board didn't
    /// already join, in `wanted`'s order.
    pub(crate) fn suggestions(&self) -> Vec<Suggestion> {
        self.run
            .wanted
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.skipped[*i])
            .map(|(i, (from, to))| Suggestion {
                from: from.clone(),
                to: to.clone(),
                result: match (&self.laid[i], &self.failed[i]) {
                    (Some(laying), _) => Ok(laying.clone()),
                    (None, Some(why)) => Err(why.clone()),
                    (None, None) => Err(Why::plain("No way found")),
                },
            })
            .collect()
    }

    /// [`Pass::suggestions`], taking them.
    pub(crate) fn into_suggestions(self) -> Vec<Suggestion> {
        self.suggestions()
    }
}

/// The working board of a run and what routing on it needs.
struct Run<'a> {
    drawing: Drawing,
    /// A router over `drawing`, grown as the run lays routes (`None`
    /// without a board).
    router: Option<Router>,
    footprints: &'a HashMap<String, Footprint>,
    netlist: &'a Netlist,
    pours: Pours,
    steer: Steer<'a>,
    wanted: &'a [(End, End)],
}

impl Run<'_> {
    /// Route connection `i` round what's on the working board, and put it
    /// there if it's found.
    fn route(&mut self, i: usize) -> Result<Laying, Why> {
        let (from, to) = &self.wanted[i];
        let request = Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        };
        let result = match &self.router {
            Some(router) => plan_connection_in(
                router,
                &self.drawing,
                self.footprints,
                self.netlist,
                &mut self.pours,
                request,
                self.steer,
            ),
            None => Err(Why::plain("There's no board")),
        };
        if let Ok(laying) = &result {
            self.pours.put(&mut self.drawing, laying);
            grow(
                &mut self.router,
                &self.drawing,
                self.footprints,
                laying,
                request,
            );
        }
        result
    }
}

/// The net of the pad at a connection's `from`.
pub(super) fn net_of(copper: &BoardCopper, (from, to): &(End, End)) -> Option<usize> {
    copper
        .pads
        .iter()
        .find(|p| p.placement == from.placement && p.index == from.pad)
        .and_then(|p| p.net)
        .or_else(|| {
            end_pads(copper, from.at, to.at)
                .0
                .and_then(|p| copper.pads[p].net)
        })
}

/// The routes in `laid` (not `i`'s own, none of its net) with copper
/// within `tuning.rip_up.reach` of `at` on any layer, nearest first, at most
/// `tuning.rip_up.at_once`. A route that pushed copper aside is never offered:
/// taking it up can't put that copper back, and later routes were laid
/// round it where it went.
pub(super) fn in_the_way(
    at: Pt,
    i: usize,
    nets: &[Option<usize>],
    laid: &[Option<Laying>],
) -> Vec<usize> {
    let mut near: Vec<(f64, usize)> = laid
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i && (nets[i].is_none() || nets[*j] != nets[i]))
        .filter_map(|(j, l)| l.as_ref().map(|l| (j, l)))
        .filter(|(_, l)| l.shoved.is_empty())
        .map(|(j, l)| (distance(at, l), j))
        .filter(|(d, _)| *d <= tuning::current().rip_up.reach)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter()
        .take(tuning::current().rip_up.at_once)
        .map(|(_, j)| j)
        .collect()
}

/// The routes in `laid` that end at a via of one of `up`, or of another
/// that does (`engine/share.rs`): with that via taken up they'd come loose,
/// so they go with it.
pub(super) fn leaning(
    up: &[usize],
    nets: &[Option<usize>],
    laid: &[Option<&Laying>],
) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let mut from = up.to_vec();
    while let Some(j) = from.pop() {
        let Some(owner) = laid[j] else { continue };
        for (k, laying) in laid.iter().enumerate() {
            let Some(laying) = laying else { continue };
            if k == j || nets[k] != nets[j] || up.contains(&k) || out.contains(&k) {
                continue;
            }
            let ends = |via: &Via| {
                laying.tracks.iter().any(|t| {
                    let ends = [t.points.first(), t.points.last()];
                    via.on(t.layer)
                        && ends
                            .into_iter()
                            .flatten()
                            .any(|p| p.distance(via.at) <= via.diameter / 2.0)
                })
            };
            if owner.vias.iter().any(ends) {
                out.push(k);
                from.push(k);
            }
        }
    }
    out
}

/// How far `laying`'s copper comes to `at`, from its edges, millimetres.
pub(super) fn distance(at: Pt, laying: &Laying) -> f64 {
    let tracks = laying.tracks.iter().flat_map(|t| {
        t.points
            .windows(2)
            .map(move |w| Geometry::distance_to_segment(at, w[0], w[1]) - t.width / 2.0)
    });
    let vias = laying
        .vias
        .iter()
        .map(|v| at.distance(v.at) - v.diameter / 2.0);
    tracks.chain(vias).fold(f64::INFINITY, f64::min)
}

/// Take `laying`'s copper and route records off the board in `drawing`,
/// as [`super::Reroute::take_away`] does.
fn take_away(drawing: &mut Drawing, laying: &Laying) {
    let Some(page) = drawing.board_page_index() else {
        return;
    };
    let tracks: HashSet<Uuid> = laying.tracks.iter().map(|t| t.id).collect();
    let vias: HashSet<Uuid> = laying.vias.iter().map(|v| v.id).collect();
    let routes: HashSet<Uuid> = laying.records().map(|r| r.id).collect();
    if let Some(board) = drawing.pages[page].board.as_mut() {
        board.tracks.retain(|t| !tracks.contains(&t.id));
        board.vias.retain(|v| !vias.contains(&v.id));
        board.routes.retain(|r| !routes.contains(&r.id));
    }
}
