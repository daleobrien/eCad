//! The moves Improve tries on a board, and making one: the copper it takes
//! up, the swaps it makes and the connections to route after it.
//!
//! - **A swap** the ratsnest says would help ([`crate::swaps::suggest`]),
//!   asked twice: of the board with none of the router's copper on it, where
//!   the whole ratsnest speaks, and of the board as it is.
//! - **Two swaps** of the best few, together: each may only pay with the
//!   other.
//! - **Right of way**: a route much longer than straight is taken up with
//!   the routes across its straight line, and routed before them.
//! - **A way of its own**: a track between two pads that share a way into
//!   their pour ([`crate::suggest::sharing`]) is taken up, so that each can
//!   go straight to it.
//! - **Clear and reroute** ([`super::Improve::clear`]): the routes nearest
//!   the straight line of a connection that's open are taken up, it's
//!   routed, and they are again after it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use uuid::Uuid;

use super::whole::{board_of, length_of, stub_vias, Whole};
use super::Try;
use crate::board::Board;
use crate::board_copper::BoardCopper;
use crate::connections::End;
use crate::geometry::segment_distance;
use crate::geometry::Pt;
use crate::laid::{LaidRoute, PadRef};
use crate::model::Drawing;
use crate::swaps::{self, Swap};
use crate::trim::forget_touched;
use crate::tuning;

/// One thing to try.
pub(super) struct Move {
    /// Names it, on any board of a run.
    pub key: String,
    /// In words, for [`super::Improved::steps`].
    pub text: String,
    pub swaps: Vec<Swap>,
    /// Routes to take up besides what the swaps need gone.
    rip: HashSet<Uuid>,
    /// The pads of the route to lay first.
    first: Option<(PadRef, PadRef)>,
}

impl Move {
    /// `swaps` made, together.
    pub fn swapping(swaps: Vec<Swap>, text: String) -> Self {
        Self {
            key: swaps.iter().map(Swap::key).collect::<Vec<_>>().join("+"),
            text,
            swaps,
            rip: HashSet::new(),
            first: None,
        }
    }

    /// `rip` taken up and what that opens routed, `first` before the rest.
    pub fn rerouting(rip: HashSet<Uuid>, first: Option<(PadRef, PadRef)>) -> Self {
        Self {
            key: String::new(),
            text: String::new(),
            swaps: Vec::new(),
            rip,
            first,
        }
    }
}

/// The moves worth trying on `now`, likeliest first.
pub(super) fn of(now: &Try, whole: &Whole, clear: bool) -> Vec<Move> {
    let limits = &tuning::current().improve;
    let drawing = &now.drawing;
    let mut bare = drawing.clone();
    remove(&mut bare, &now.loose);
    let bare_copper = whole.copper(&bare);
    let mut keys = HashSet::new();
    let singles: Vec<Swap> = [(&bare, &bare_copper), (drawing, &*now.copper)]
        .into_iter()
        .filter(|_| whole.swaps)
        .flat_map(|(d, copper)| {
            let found = swaps::suggest(d, copper);
            found.into_iter().take(limits.swaps)
        })
        .map(|s| s.swap)
        .filter(|s| keys.insert(s.key()))
        .collect();
    let swap = |swaps: Vec<Swap>| {
        let each: Vec<_> = swaps.iter().map(|s| swaps::short(drawing, s)).collect();
        Move::swapping(swaps, each.join(" and "))
    };
    let mut out: Vec<Move> = singles.iter().map(|s| swap(vec![s.clone()])).collect();
    if let Some(board) = board_of(drawing) {
        if clear {
            out.extend(clearings(board, now));
        }
        out.extend(right_of_way(board, &now.loose, &now.copper));
        out.extend(own_ways(board, now));
    }
    let top = &singles[..singles.len().min(limits.paired)];
    for (i, a) in top.iter().enumerate() {
        for b in &top[i + 1..] {
            out.push(swap(vec![a.clone(), b.clone()]));
        }
    }
    out
}

/// A move for each of the shortest connections open on `now`: the routes
/// nearest its straight line taken up, and it routed first.
pub(super) fn clearings(board: &Board, now: &Try) -> Vec<Move> {
    let limits = &tuning::current().improve;
    let segments: HashMap<Uuid, Vec<(Pt, Pt)>> = board
        .tracks
        .iter()
        .map(|t| (t.id, t.points.windows(2).map(|w| (w[0], w[1])).collect()))
        .collect();
    let own = |r: &LaidRoute| r.tracks.iter().chain(&r.vias).copied().collect::<Vec<_>>();
    let routes: Vec<&LaidRoute> = board
        .routes
        .iter()
        .filter(|r| own(r).iter().all(|id| now.loose.contains(id)))
        .collect();
    let mut open: Vec<&(End, End)> = now.open.iter().collect();
    let length = |(a, b): &(End, End)| a.at.distance(b.at);
    open.sort_by(|a, b| length(a).total_cmp(&length(b)));
    open.into_iter()
        .take(limits.clearings)
        .filter_map(|(from, to)| {
            let mut near: Vec<(f64, &LaidRoute)> = routes
                .iter()
                .map(|r| {
                    let gap = r
                        .tracks
                        .iter()
                        .filter_map(|id| segments.get(id))
                        .flatten()
                        .map(|(a, b)| segment_distance(from.at, to.at, *a, *b))
                        .fold(f64::INFINITY, f64::min);
                    (gap, *r)
                })
                .filter(|(gap, _)| *gap <= limits.window)
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.truncate(limits.cleared);
            if near.is_empty() {
                return None;
            }
            let pad = |end: &End| PadRef {
                placement: end.placement,
                pad: end.pad,
            };
            let name = format!("{} to {}", from.label(), to.label());
            Some(Move {
                key: format!("clear:{name}"),
                text: format!("Clear the way for {name}"),
                swaps: Vec::new(),
                rip: near.iter().flat_map(|(_, r)| own(r)).collect(),
                first: Some((pad(from), pad(to))),
            })
        })
        .collect()
}

/// A move for each of the poorest routes: it and the routes across its
/// straight line taken up, and it laid first.
pub(super) fn right_of_way(
    board: &Board,
    loose: &HashSet<Uuid>,
    copper: &BoardCopper,
) -> Vec<Move> {
    let limits = &tuning::current().improve;
    let via_mm = tuning::current().cost.via_mm;
    let pad_at = |pad: Option<PadRef>| {
        let pad = pad?;
        copper
            .pads
            .iter()
            .find(|p| p.placement == pad.placement && p.index == pad.pad)
    };
    let track = |id: &Uuid| board.tracks.iter().find(|t| t.id == *id);
    let pieces = |route: &LaidRoute| -> Vec<(Pt, Pt)> {
        route
            .tracks
            .iter()
            .filter_map(track)
            .flat_map(|t| t.points.windows(2).map(|w| (w[0], w[1])))
            .collect()
    };
    // Each route that may be taken up, and how much it's over straight.
    let routes: Vec<(&LaidRoute, f64)> = board
        .routes
        .iter()
        .filter(|r| r.tracks.iter().chain(&r.vias).all(|id| loose.contains(id)))
        .map(|r| {
            let length: f64 = pieces(r).iter().map(|(a, b)| a.distance(*b)).sum();
            let over = length + via_mm * r.vias.len() as f64 - r.from.distance(r.to);
            (r, over)
        })
        .collect();
    let mut worst: Vec<_> = routes
        .iter()
        .filter(|(r, over)| *over >= limits.over && r.from_pad.is_some() && r.to_pad.is_some())
        .collect();
    worst.sort_by(|a, b| b.1.total_cmp(&a.1));
    worst
        .into_iter()
        .take(limits.worst)
        .filter_map(|(route, _)| {
            let ends = (route.from_pad?, route.to_pad?);
            let (from, to) = (pad_at(route.from_pad)?, pad_at(route.to_pad)?);
            let mut across: Vec<(f64, &LaidRoute)> = routes
                .iter()
                .filter(|(r, _)| r.id != route.id)
                .filter(|(r, _)| pad_at(r.from_pad.or(r.to_pad)).is_none_or(|p| p.net != from.net))
                .map(|(r, _)| {
                    let gap = pieces(r)
                        .iter()
                        .map(|(a, b)| segment_distance(route.from, route.to, *a, *b))
                        .fold(f64::INFINITY, f64::min);
                    (gap, *r)
                })
                .filter(|(gap, _)| *gap <= limits.near)
                .collect();
            across.sort_by(|a, b| a.0.total_cmp(&b.0));
            across.truncate(limits.across);
            let rip = across
                .iter()
                .map(|(_, r)| *r)
                .chain([*route])
                .flat_map(|r| r.tracks.iter().chain(&r.vias).copied())
                .collect();
            let name = format!(
                "{}.{} to {}.{}",
                from.reference, from.number, to.reference, to.number
            );
            Some(Move {
                key: format!("way:{name}"),
                text: format!("Reroute {name}"),
                swaps: Vec::new(),
                rip,
                first: Some(ends),
            })
        })
        .collect()
}

/// A move for each of the longest routes between two pads that share a way
/// into their pour: it taken up.
fn own_ways(board: &Board, now: &Try) -> Vec<Move> {
    let name = |pad: PadRef| {
        let mut pads = now.copper.pads.iter();
        let pad = pads.find(|p| p.placement == pad.placement && p.index == pad.pad)?;
        Some(format!("{}.{}", pad.reference, pad.number))
    };
    let mut found: Vec<(f64, Move)> = Vec::new();
    for route in &board.routes {
        let (Some(from), Some(to)) = (route.from_pad, route.to_pad) else {
            continue;
        };
        let rip: HashSet<Uuid> = route.tracks.iter().chain(&route.vias).copied().collect();
        if rip.is_empty() || !rip.is_subset(&now.sharing) || !rip.is_subset(&now.loose) {
            continue;
        }
        let (Some(from), Some(to)) = (name(from), name(to)) else {
            continue;
        };
        let own = board.tracks.iter().filter(|t| rip.contains(&t.id));
        let length = own.map(length_of).sum();
        let text = format!("Join {from} and {to} each to the pour");
        let key = format!("own:{from}:{to}");
        let m = Move::rerouting(rip, None);
        found.push((length, Move { key, text, ..m }));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(tuning::current().improve.own_ways);
    found.into_iter().map(|(_, m)| m).collect()
}

/// Take the tracks and vias `ids` off `drawing`'s board, with the vias their
/// stubs into a pour ended at, and the records of the routes they made.
pub(super) fn remove(drawing: &mut Drawing, ids: &HashSet<Uuid>) {
    let Some(page) = drawing.board_page_index() else {
        return;
    };
    if let Some(board) = drawing.pages[page].board.as_mut() {
        let stubs = stub_vias(board, ids);
        board.tracks.retain(|t| !ids.contains(&t.id));
        board
            .vias
            .retain(|v| !ids.contains(&v.id) && !stubs.contains(&v.id));
        forget_touched(board, ids);
    }
}

/// The routes to take up so that nothing breaks a rule `now` breaks: of
/// each rule's routes, the one laid last, unless another is going already.
/// Empty when no loose route is at fault.
pub(super) fn at_fault(now: &Try) -> HashSet<Uuid> {
    let mut out: HashSet<Uuid> = HashSet::new();
    let Some(board) = board_of(&now.drawing) else {
        return out;
    };
    for ids in &now.breaks {
        if ids.iter().any(|id| out.contains(id)) {
            continue;
        }
        let last = board.routes.iter().rev().find(|r| {
            let mut own = r.tracks.iter().chain(&r.vias);
            own.clone().any(|id| ids.contains(id)) && own.all(|id| now.loose.contains(id))
        });
        if let Some(route) = last {
            out.extend(route.tracks.iter().chain(&route.vias));
        }
    }
    out
}

/// Make `m`'s swaps on `drawing`, a copy of `now`'s, taking up the copper
/// that must go with them and what `m` itself takes up. Gives the pieces
/// of track taken up; `None` when it can't be made: it needs copper gone
/// that isn't loose, or changes nothing.
pub(super) fn take_up(
    drawing: &mut Drawing,
    m: &Move,
    whole: &Whole,
    now: &Try,
) -> Option<Vec<(Pt, Pt)>> {
    let loose = &now.loose;
    let mut gone = m.rip.clone();
    remove(drawing, &m.rip);
    for (i, swap) in m.swaps.iter().enumerate() {
        let copper = if i == 0 && m.rip.is_empty() {
            now.copper.clone()
        } else {
            Arc::new(whole.copper(drawing))
        };
        let moving = swaps::moving(drawing, &copper, swap)?;
        let mut rip = moving.rip;
        // A route from a moved pad into its net's pour reaches no other
        // pad, but it was only there for the old net.
        if let Some(board) = board_of(drawing) {
            let moved = |pad: &Option<PadRef>| {
                pad.is_some_and(|p| moving.pads.contains(&(p.placement, p.pad)))
            };
            for r in &board.routes {
                let stub = r.from_pad.is_none() != r.to_pad.is_none();
                if stub && (moved(&r.from_pad) || moved(&r.to_pad)) {
                    let own = r.tracks.iter().chain(&r.vias);
                    rip.extend(own.filter(|id| loose.contains(id)));
                }
            }
        }
        if !rip.is_subset(loose) {
            return None;
        }
        remove(drawing, &rip);
        gone.extend(rip);
        if !swaps::apply(drawing, swap) {
            return None;
        }
    }
    let tracks = now.copper.tracks.iter().filter(|t| gone.contains(&t.id));
    let pieces = tracks.flat_map(|t| t.points.windows(2).map(|w| (w[0], w[1])));
    Some(pieces.collect())
}

/// The connections to route once `m` is made on `drawing`: the one with
/// the right of way (or that room was cleared for), then those it opened, shortest first, then a few that
/// were `open` before with a piece of what it took up (`freed`) near their
/// straight line, which may have a way now.
pub(super) fn wanted(
    drawing: &Drawing,
    m: &Move,
    whole: &Whole,
    open: &[(End, End)],
    freed: &[(Pt, Pt)],
) -> Vec<(End, End)> {
    let is = |e: &End, p: PadRef| e.placement == p.placement && e.pad == p.pad;
    let mut list = whole.open(drawing);
    list.sort_by(|a, b| a.length().total_cmp(&b.length()));
    let first_net = m.first.and_then(|(a, b)| {
        list.iter()
            .find(|c| [a, b].iter().any(|p| is(&c.from, *p) || is(&c.to, *p)))
            .map(|c| c.net)
    });
    let was_open = |from: &End, to: &End| {
        open.iter()
            .any(|(a, b)| (a == from && b == to) || (a == to && b == from))
    };
    // One open already that the move is for (a route that had the right of
    // way was joined).
    let asked = |from: &End, to: &End| {
        m.first
            .is_some_and(|(a, b)| (is(from, a) && is(to, b)) || (is(from, b) && is(to, a)))
    };
    let (mut first, mut new, mut old) = (Vec::new(), Vec::new(), Vec::new());
    for c in list {
        let into = if asked(&c.from, &c.to) {
            &mut first
        } else if was_open(&c.from, &c.to) {
            &mut old
        } else if Some(c.net) == first_net {
            &mut first
        } else {
            &mut new
        };
        into.push((c.from, c.to));
    }
    let reach = tuning::current().rip_up.reach;
    old.retain(|(from, to): &(End, End)| {
        let near = |(a, b): &(Pt, Pt)| segment_distance(from.at, to.at, *a, *b) <= reach;
        freed.iter().any(near)
    });
    old.truncate(tuning::current().improve.others);
    first.into_iter().chain(new).chain(old).collect()
}
