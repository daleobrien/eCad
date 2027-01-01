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
//!
//! Going over the best ways last ([`take_up`]), what's near where a
//! connection got stuck may not be what's in its way. So with
//! `tuning.rip_up.squeeze` it's first routed leaving other tracks and vias
//! less than their gap, or none at all, and the routes it then comes too
//! near are those taken up and laid again round it, all by the real rules
//! ([`Pass::squeeze`]).
//!
//! A connection with no way leaves the board as it was, so where many in a
//! row have none, the ones after are tried at the same time on threads with
//! nothing else to do ([`super::run_ahead`]). What's laid doesn't depend on
//! it.

use std::collections::{HashMap, HashSet, VecDeque};

use uuid::Uuid;

use super::run_ahead::Ahead;
use super::{end_pads, grow, joined, plan_connection_in, Pours, Request, Suggestion, Why};
use crate::board::Via;
use crate::board_copper::BoardCopper;
use crate::connections::End;
use crate::engine::small_via::has_last_resort;
use crate::engine::Needed;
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
    pass.left_over = true;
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
        left_over: true,
    };
    let mut on = true;
    let mut i = ways.len();
    // They had no way when the others were laid: most have none now.
    let mut ahead = Ahead::new(true);
    while on && i < n {
        let left: Vec<usize> = (i..n).collect();
        let mut failed = Vec::new();
        let way = pass.next_way(&mut ahead, &left, false, &mut |j, tried| {
            i = j + 1;
            failed.extend(tried.err().map(|why| (j, why)));
            on = go_on();
            on
        });
        for (j, why) in failed {
            pass.failed[j] = Some(why);
        }
        if let Some((j, laying)) = way {
            i = j + 1;
            pass.run.put(j, &laying);
            pass.laid[j] = Some(laying);
            pass.order.push(j);
            on = go_on();
        }
    }
    let squeeze = &tuning::current().rip_up.squeeze;
    let ended = on && pass.squeeze(squeeze, go_on).is_some() && pass.retry(go_on).is_some();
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
    /// Whether these are what other runs left open: most can't have room
    /// made for them either, so they're run ahead ([`Ahead`]).
    left_over: bool,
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
            left_over: false,
        };
        let mut ahead = Ahead::new(false);
        let mut i = 0;
        while i < n {
            let left: Vec<usize> = (i..n).collect();
            let mut skipped = Vec::new();
            let mut failed = Vec::new();
            let mut on = true;
            let way = pass.next_way(&mut ahead, &left, true, &mut |j, tried| {
                i = j + 1;
                let Err(why) = tried else {
                    skipped.push(j);
                    return true;
                };
                failed.push((j, why.clone()));
                let (from, to) = wanted[j].clone();
                let result = Err(why);
                on = each(Suggestion { from, to, result });
                on
            });
            for j in skipped {
                pass.skipped[j] = true;
            }
            for (j, why) in failed {
                pass.failed[j] = Some(why);
            }
            if let Some((j, laying)) = way {
                i = j + 1;
                pass.run.put(j, &laying);
                pass.laid[j] = Some(laying.clone());
                pass.order.push(j);
                let (from, to) = wanted[j].clone();
                let result = Ok(laying);
                on = each(Suggestion { from, to, result });
            }
            if !on {
                return None;
            }
        }
        Some(pass)
    }

    /// The first of the connections `of`, tried in order on the board as it
    /// is, that has a way, not laid yet; with `ask`, but for those joined
    /// already. `hear` is told of those before it,
    /// `Ok` for one joined already or why there's no way, and stops it when it
    /// says no.
    fn next_way(
        &mut self,
        ahead: &mut Ahead,
        of: &[usize],
        ask: bool,
        hear: &mut dyn FnMut(usize, Result<(), Why>) -> bool,
    ) -> Option<(usize, Laying)> {
        let mut way = None;
        let mut hear = |i: usize, tried: Tried| match tried {
            Tried::Joined => hear(i, Ok(())),
            Tried::NoWay(why) => hear(i, Err(why)),
            Tried::Way(laying) => {
                way = Some((i, *laying));
                false
            }
        };
        let run = &mut self.run;
        let mut left = of;
        // One by one until some have changed nothing.
        while let Some((&i, rest)) = left.split_first() {
            let helpers = ahead.helpers();
            if helpers > 0 && !rest.is_empty() {
                // What's to be shared is asked for the first, most often what
                // the rest need too.
                let (from, to) = &run.wanted[i];
                let ends = (from.at, to.at);
                run.pours.make_ready(&run.drawing, run.footprints, ends);
                let run = &*run;
                ahead.run(helpers, left, &|i, _| run.tried_apart(i, ask), &mut hear);
                break;
            }
            left = rest;
            ahead.heard(false);
            if !hear(i, run.tried(i, ask)) {
                break;
            }
        }
        if way.is_some() {
            ahead.heard(true);
        }
        way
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
        let (mut taken, mut made) = (0, 0);
        let mut ahead = Ahead::new(self.left_over);
        let mut i = 0;
        while i < n && taken < tuning::current().rip_up.most {
            if !self.failed[i].as_ref().is_some_and(|w| w.at.is_some()) {
                i += 1;
                continue;
            }
            let helpers = ahead.helpers();
            if helpers == 0 {
                // On this board itself, each try heard as it's made.
                let mut won = false;
                for _ in 0..tuning::current().rip_up.retries {
                    if won || taken >= tuning::current().rip_up.most {
                        break;
                    }
                    let Some(room) = self.make_room(i, go_on)? else {
                        break;
                    };
                    (taken, made, won) = (taken + room.up, made + 1, room.won);
                    if !go_on() {
                        return None;
                    }
                }
                ahead.heard(won);
                i += 1;
                continue;
            }
            // Each on a board of its own, then heard as if on this one.
            let failed: Vec<usize> = (i..n)
                .filter(|&j| self.failed[j].as_ref().is_some_and(|w| w.at.is_some()))
                .collect();
            let pass = &*self;
            let mut reasons: Vec<(usize, Why)> = Vec::new();
            let mut change = None;
            let mut on = true;
            ahead.run(
                helpers,
                &failed,
                &|j, needed| pass.share().retried(j, needed),
                &mut |j, (tries, won)| {
                    i = j + 1;
                    for room in tries {
                        if taken >= tuning::current().rip_up.most {
                            // It wouldn't have been tried, nor would the rest.
                            return false;
                        }
                        on = (0..room.steps).all(|_| go_on());
                        if !on {
                            return false;
                        }
                        (taken, made) = (taken + room.up, made + 1);
                        reasons.extend(room.why.map(|why| (j, why)));
                        on = go_on();
                        if room.won {
                            // It's the last of them.
                            break;
                        }
                        if !on {
                            return false;
                        }
                    }
                    change = won.map(|won| (j, won));
                    on && change.is_none()
                },
            );
            for (j, why) in reasons {
                self.failed[j] = Some(why);
            }
            if let Some((j, won)) = change {
                ahead.heard(true);
                self.take_over(j, *won);
            }
            if !on {
                return None;
            }
        }
        Some(made)
    }

    /// The same run on a board of its own.
    fn share(&self) -> Self {
        Self {
            run: Run {
                drawing: self.run.drawing.clone(),
                router: self.run.router.clone(),
                pours: self.run.pours.share(),
                ..self.run
            },
            nets: self.nets.clone(),
            skipped: self.skipped.clone(),
            laid: self.laid.clone(),
            failed: self.failed.clone(),
            order: self.order.clone(),
            left_over: self.left_over,
        }
    }

    /// Every try at making room for `i`, as [`Pass::retry`] makes them; and
    /// this, when the last did. Cut short when it's not `needed`.
    fn retried(mut self, i: usize, needed: Needed) -> (Vec<Room>, Option<Box<Self>>) {
        let mut tries: Vec<Room> = Vec::new();
        for _ in 0..tuning::current().rip_up.retries {
            let mut steps = 0;
            let room = self.make_room(i, &mut || {
                steps += 1;
                needed()
            });
            let Some(Some(room)) = room.filter(|_| needed()) else {
                break;
            };
            let won = room.won;
            tries.push(Room { steps, ..room });
            if won {
                return (tries, Some(Box::new(self)));
            }
        }
        (tries, None)
    }

    /// Carry on from `won`, this run but for room made for `i`.
    fn take_over(&mut self, i: usize, won: Self) {
        self.failed[i] = None;
        self.laid = won.laid;
        self.order = won.order;
        self.run.drawing = won.run.drawing;
        self.run.router = won.run.router;
        self.run.pours.changed();
    }

    /// Try to route `i`, which failed, by taking up what this run laid in its
    /// way; undone unless all of it routes again. `Some(None)` when there's
    /// nothing to take up, `None` when `go_on` stopped it.
    #[allow(clippy::option_option)]
    fn make_room(&mut self, i: usize, go_on: &mut dyn FnMut() -> bool) -> Option<Option<Room>> {
        let Some(at) = self.failed[i].as_ref().and_then(|w| w.at) else {
            return Some(None);
        };
        let blockers = in_the_way(at, i, &self.nets, &self.laid);
        self.room_by(i, blockers, None, go_on)
    }

    /// Try each connection still open by a way that comes nearer other
    /// tracks and vias than it may (`tuning.rip_up.squeeze`): the routes
    /// it comes too near are taken up, so that way keeps the real rules, and
    /// they're laid again round it; undone unless all of them are.
    /// [`Pass::retry`] takes up what's near where the connection got stuck
    /// instead, which may not be what's in its way. `go_on` is called after
    /// each search and try; `None` when that stopped it.
    fn squeeze(&mut self, shares: &[f64], go_on: &mut dyn FnMut() -> bool) -> Option<()> {
        let mut taken = 0;
        for i in 0..self.failed.len() {
            let mut tried: Vec<Vec<usize>> = Vec::new();
            for share in shares {
                if self.failed[i].is_none() || taken >= tuning::current().rip_up.most {
                    break;
                }
                let found = self.squeezed(i, *share);
                if !go_on() {
                    return None;
                }
                let Some((way, blockers)) = found else {
                    continue;
                };
                if blockers.is_empty() {
                    // It's clear after all: leaving less room on Maze's grid
                    // found what pulled tight keeps the rules.
                    self.run.put(i, &way);
                    self.laid[i] = Some(way);
                    self.failed[i] = None;
                    self.order.push(i);
                    break;
                }
                if tried.contains(&blockers) {
                    continue;
                }
                tried.push(blockers.clone());
                if let Some(room) = self.room_by(i, blockers, Some(way), go_on)? {
                    taken += room.up;
                }
                if !go_on() {
                    return None;
                }
            }
        }
        Some(())
    }

    /// A way for `i` leaving other tracks and vias only `share` of their
    /// gap, and the routes of this run it comes too near.
    fn squeezed(&mut self, i: usize, share: f64) -> Option<(Laying, Vec<usize>)> {
        let real = self.run.router.take()?;
        let laid = self.laid.iter().flatten();
        let gone: HashSet<Uuid> = laid
            .flat_map(|l| {
                let tracks = l.tracks.iter().map(|t| t.id);
                tracks.chain(l.vias.iter().map(|v| v.id))
            })
            .collect();
        let nearer = if share > 0.0 {
            real.relaxed(share)
        } else {
            let mut bare = real.without(&gone, None);
            bare.refile();
            bare
        };
        self.run.router = Some(nearer);
        let way = self.run.with_pours(|run, pours| run.plan(i, pours));
        let near = way.ok().and_then(|way| {
            let request = self.run.request(i);
            let pad = end_pads(real.copper(), request.from, request.to).0?;
            let mut ids = real.too_near(real.start_of(pad), &way);
            let mut blockers = Vec::new();
            for (j, laid) in self.laid.iter().enumerate() {
                let Some(laid) = laid else { continue };
                let tracks = laid.tracks.iter().map(|t| t.id);
                let mut near = false;
                for id in tracks.chain(laid.vias.iter().map(|v| v.id)) {
                    near |= ids.remove(&id);
                }
                if near {
                    blockers.push(j);
                }
            }
            // What's left of them was on the board before this run.
            ids.is_empty().then_some((way, blockers))
        });
        self.run.router = Some(real);
        near
    }

    /// Try to route `i`, by `way` if it's given, with the routes `blockers`
    /// taken up; undone unless all of it routes again.
    /// `Some(None)` when they can't be taken up, `None` when `go_on` stopped
    /// it.
    #[allow(clippy::option_option)]
    fn room_by(
        &mut self,
        i: usize,
        mut blockers: Vec<usize>,
        way: Option<Laying>,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Option<Option<Room>> {
        let laid: Vec<_> = self.laid.iter().map(Option::as_ref).collect();
        let leaning = leaning(&blockers, &self.nets, &laid);
        // One that pushed copper aside can't be taken up.
        let stays = |j: &usize| laid[*j].is_some_and(|l| !l.shoved.is_empty());
        if blockers.is_empty() || blockers.iter().chain(&leaning).any(stays) {
            return Some(None);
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
        let kept_pours = self.run.pours.share();
        for &j in &up {
            if let Some(laying) = self.laid[j].take() {
                take_away(&mut self.run.drawing, &laying);
            }
        }
        // Taken up from the middle of the run: the router is made
        // again, once a try.
        self.run.router = Router::new(&self.run.drawing, self.run.footprints);
        self.run.pours.changed();
        let mut room = Room {
            up: up.len(),
            won: true,
            why: None,
            steps: 0,
        };
        let routed = match way {
            Some(way) => {
                self.run.put(i, &way);
                Ok(way)
            }
            None => self.run.route(i),
        };
        match routed {
            Ok(laying) => self.laid[i] = Some(laying),
            Err(why) => {
                room.won = false;
                if why.at.is_some() {
                    self.failed[i] = Some(why.clone());
                    room.why = Some(why);
                }
            }
        }
        let mut again = Vec::new();
        let mut stopped = false;
        if room.won {
            match self.lay_again(i, &up, go_on) {
                Some(Some(laid)) => again = laid,
                Some(None) => room.won = false,
                None => (room.won, stopped) = (false, true),
            }
        }
        if room.won {
            self.failed[i] = None;
            self.order.retain(|j| !again.contains(j));
            self.order.push(i);
            self.order.extend(again);
            self.run.pours.changed();
        } else {
            self.run.drawing = kept_drawing;
            self.run.router = kept_router;
            self.laid = kept_laid;
            self.run.pours.back_to(kept_pours);
        }
        (!stopped).then_some(Some(room))
    }

    /// Try each connection still open once more, with narrow ends where its
    /// net may have them. `go_on` is called after each; `None` when that
    /// stopped it. Nothing is taken up, so none that's laid is lost.
    pub(crate) fn narrow(&mut self, go_on: &mut dyn FnMut() -> bool) -> Option<()> {
        let n = self.failed.len();
        let full_width = self.run.steer;
        // Most that had no way have none with narrow ends either.
        let mut ahead = Ahead::new(true);
        let mut i = 0;
        while i < n {
            let router = self.run.router.as_ref();
            let may = |i: &usize| {
                let net = self.nets[*i].filter(|_| self.failed[*i].is_some());
                let narrows = |net| router.is_some_and(|r| has_last_resort(r.limits(), net));
                net.is_some_and(narrows)
            };
            let left: Vec<usize> = (i..n).filter(may).collect();
            if left.is_empty() {
                break;
            }
            self.run.steer = full_width.with_full_width(false);
            let mut joined = Vec::new();
            let mut on = true;
            let way = self.next_way(&mut ahead, &left, true, &mut |j, tried| {
                i = j + 1;
                if tried.is_ok() {
                    joined.push(j);
                    return true;
                }
                on = go_on();
                on
            });
            self.run.steer = full_width;
            for j in joined {
                self.failed[j] = None;
                self.skipped[j] = true;
            }
            if let Some((j, laying)) = way {
                i = j + 1;
                self.run.put(j, &laying);
                self.laid[j] = Some(laying);
                self.failed[j] = None;
                self.order.push(j);
                on = go_on();
            }
            if !on {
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

/// How a try at a connection on the board as it is came out.
enum Tried {
    /// The board joins it already.
    Joined,
    NoWay(Why),
    /// A way, not laid yet.
    Way(Box<Laying>),
}

/// How a try at making room for a connection came out ([`Pass::make_room`]).
struct Room {
    /// How many routes it took up.
    up: usize,
    /// Whether they all routed again, and the connection with them.
    won: bool,
    /// Why the connection had no way with them gone, where that says more.
    why: Option<Why>,
    /// How many times it asked whether to go on.
    steps: usize,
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
    fn request(&self, i: usize) -> Request {
        let (from, to) = &self.wanted[i];
        Request {
            from: from.at,
            from_layers: None,
            to: to.at,
            to_layers: None,
            width: None,
        }
    }

    /// The way to route connection `i` round what's on the working board,
    /// `pours` being that board's.
    fn plan(&self, i: usize, pours: &mut Pours) -> Result<Laying, Why> {
        let Some(router) = &self.router else {
            return Err(Why::plain("There's no board"));
        };
        plan_connection_in(
            router,
            &self.drawing,
            self.footprints,
            self.netlist,
            pours,
            self.request(i),
            self.steer,
        )
    }

    /// Put the way found for connection `i` on the working board.
    fn put(&mut self, i: usize, laying: &Laying) {
        self.pours.put(&mut self.drawing, laying);
        let request = self.request(i);
        grow(
            &mut self.router,
            &self.drawing,
            self.footprints,
            laying,
            request,
        );
    }

    /// Route connection `i` round what's on the working board, and put it
    /// there if it's found.
    fn route(&mut self, i: usize) -> Result<Laying, Why> {
        let result = self.with_pours(|run, pours| run.plan(i, pours));
        if let Ok(laying) = &result {
            self.put(i, laying);
        }
        result
    }

    /// Connection `i` tried on the working board, and nothing laid; with
    /// `ask`, whether it's joined already asked first.
    fn tried(&mut self, i: usize, ask: bool) -> Tried {
        self.with_pours(|run, pours| run.tried_with(i, ask, pours))
    }

    /// [`Run::tried`], going by the pours as they're known: for more than
    /// one at a time.
    fn tried_apart(&self, i: usize, ask: bool) -> Tried {
        self.tried_with(i, ask, &mut self.pours.share())
    }

    fn tried_with(&self, i: usize, ask: bool, pours: &mut Pours) -> Tried {
        let (from, to) = &self.wanted[i];
        if ask && joined(&self.drawing, self.footprints, pours, from.at, to.at) {
            return Tried::Joined;
        }
        match self.plan(i, pours) {
            Ok(laying) => Tried::Way(Box::new(laying)),
            Err(why) => Tried::NoWay(why),
        }
    }

    fn with_pours<R>(&mut self, with: impl FnOnce(&Self, &mut Pours) -> R) -> R {
        let mut pours = std::mem::take(&mut self.pours);
        let out = with(self, &mut pours);
        self.pours = pours;
        out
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

#[cfg(test)]
mod tests {
    use super::super::run_ahead::HELPERS;
    use super::*;
    use crate::board_copper::BoardCopper;
    use crate::connections::Connections;
    use crate::engine::MAZE;
    use crate::footprints::for_board;
    use crate::suggest::candidates::Judge;
    use crate::trim::clear_tracks_and_vias;

    /// A sample board with no tracks and one layer of copper, too few for
    /// all its connections.
    fn too_full() -> (Drawing, HashMap<String, Footprint>) {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let path = format!("{root}/Samples/macro-pad/macro-pad.ecad");
        let mut drawing = crate::document::load_drawing(path).expect("the sample");
        clear_tracks_and_vias(&mut drawing);
        let page = drawing.board_page_index().unwrap();
        let board = drawing.pages[page].board.as_mut().unwrap();
        board.layer_count = 1;
        board.zones.clear();
        let library = format!("{root}/Library");
        let footprints = for_board(&drawing, Some(library.as_ref()));
        (drawing, footprints)
    }

    /// Each connection's copper, or why it has none.
    fn told(found: &[Suggestion]) -> Vec<Result<Vec<Vec<Pt>>, String>> {
        let copper = |laying: &Laying| {
            let tracks = laying.tracks.iter().map(|t| t.points.clone());
            tracks.collect()
        };
        let told = |s: &Suggestion| match &s.result {
            Ok(laying) => Ok(copper(laying)),
            Err(why) => Err(why.reason.clone()),
        };
        found.iter().map(told).collect()
    }

    /// Run ahead or not, stopped anywhere, the same is laid and the same
    /// steps are counted.
    #[test]
    fn running_ahead_changes_nothing() {
        let (drawing, footprints) = too_full();
        let netlist = Netlist::new(&drawing);
        let copper = BoardCopper::new(&drawing, &footprints);
        let wanted = Connections::pairs(&Connections::new(&copper).list);
        let steer = Steer::default().with_engine(Some(&MAZE));
        let run = |helpers: usize, most: usize| {
            HELPERS.set(Some(helpers));
            let mut steps = 0;
            let found = suggest_rip_up(&drawing, &footprints, &wanted, steer, &mut || {
                steps += 1;
                steps < most
            });
            let ways = found.as_deref().unwrap_or_default().iter();
            let ways: Vec<Suggestion> = ways.filter(|s| s.result.is_ok()).cloned().collect();
            let failed = found.iter().flatten().filter(|s| s.result.is_err());
            let open: Vec<(End, End)> = failed.map(|s| (s.from.clone(), s.to.clone())).collect();
            let mut more = 0;
            let (again, ended) = take_up(
                &drawing,
                &footprints,
                &netlist,
                &ways,
                &open,
                steer,
                &mut || {
                    more += 1;
                    more < most
                },
            );
            HELPERS.set(None);
            (found.as_deref().map(told), steps, told(&again), ended, more)
        };
        let alone = run(0, usize::MAX);
        let ways = alone.0.as_ref().expect("not stopped");
        let laid = ways.iter().filter(|w| w.is_ok()).count();
        assert!(
            laid > 3 && ways.len() - laid > 3,
            "{laid} of {}",
            ways.len()
        );
        assert!(alone.1 > wanted.len(), "it made room for none");
        assert_eq!(run(3, usize::MAX), alone);
        for most in [2, wanted.len() + 1, alone.1 - 1] {
            assert_eq!(run(3, most), run(0, most), "stopped after {most}");
        }
    }

    /// What squeezing by lays keeps the real rules, loses nothing laid, and
    /// is the same when made again; stopped anywhere, too.
    #[test]
    fn squeezing_by_makes_room_and_breaks_no_rule() {
        let (drawing, footprints) = too_full();
        let netlist = Netlist::new(&drawing);
        let copper = BoardCopper::new(&drawing, &footprints);
        let wanted = Connections::pairs(&Connections::new(&copper).list);
        let steer = Steer::default().with_engine(Some(&MAZE));
        let run = |shares: &[f64], most: usize| {
            let mut pass =
                Pass::first(&drawing, &footprints, &netlist, &wanted, steer, &mut |_| {
                    true
                })
                .expect("not stopped");
            let mut steps = 0;
            pass.squeeze(shares, &mut || {
                steps += 1;
                steps < most
            });
            // In the order they're laid.
            let all = pass.suggestions();
            let laid: Vec<Suggestion> = pass.order.iter().map(|&i| all[i].clone()).collect();
            assert!(laid.iter().all(|s| s.result.is_ok()));
            (laid, steps)
        };
        let clashes = |laid: &[Suggestion]| {
            let mut judge = Judge::new(&drawing, &footprints);
            judge.score("", laid.to_vec()).clashes
        };
        let (plain, none) = run(&[], usize::MAX);
        assert_eq!(none, 0);
        let (more, steps) = run(&[0.8, 0.6, 0.0], usize::MAX);
        assert!(more.len() > plain.len(), "{} laid", more.len());
        assert_eq!((clashes(&plain), clashes(&more)), (0, 0));
        assert_eq!(told(&run(&[0.8, 0.6, 0.0], usize::MAX).0), told(&more));
        for most in [1, steps / 2, steps - 1] {
            let (part, _) = run(&[0.8, 0.6, 0.0], most);
            assert!(part.len() >= plain.len() && part.len() <= more.len());
            assert_eq!(clashes(&part), 0);
        }
    }
}
