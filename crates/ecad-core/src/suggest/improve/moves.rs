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

use std::collections::HashSet;
use std::rc::Rc;

use uuid::Uuid;

use super::whole::{board_of, Whole};
use super::Try;
use crate::board::Board;
use crate::board_copper::{segment_distance, BoardCopper};
use crate::connections::End;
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

/// The moves worth trying on `now`, likeliest first.
pub(super) fn of(now: &Try, whole: &Whole) -> Vec<Move> {
    let limits = &tuning::current().improve;
    let drawing = &now.drawing;
    let mut bare = drawing.clone();
    remove(&mut bare, &now.loose);
    let bare_copper = whole.copper(&bare);
    let mut keys = HashSet::new();
    let singles: Vec<Swap> = [(&bare, &bare_copper), (drawing, &*now.copper)]
        .into_iter()
        .flat_map(|(d, copper)| {
            let found = swaps::suggest(d, copper);
            found.into_iter().take(limits.swaps)
        })
        .map(|s| s.swap)
        .filter(|s| keys.insert(s.key()))
        .collect();
    let swap = |swaps: Vec<Swap>| Move {
        key: swaps.iter().map(Swap::key).collect::<Vec<_>>().join("+"),
        text: swaps
            .iter()
            .map(|s| swaps::short(drawing, s))
            .collect::<Vec<_>>()
            .join(" and "),
        swaps,
        rip: HashSet::new(),
        first: None,
    };
    let mut out: Vec<Move> = singles.iter().map(|s| swap(vec![s.clone()])).collect();
    if let Some(board) = board_of(drawing) {
        out.extend(right_of_way(board, &now.loose, &now.copper));
    }
    let top = &singles[..singles.len().min(limits.paired)];
    for (i, a) in top.iter().enumerate() {
        for b in &top[i + 1..] {
            out.push(swap(vec![a.clone(), b.clone()]));
        }
    }
    out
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

/// Take the tracks and vias `ids` off `drawing`'s board, and the records
/// of the routes they made.
pub(super) fn remove(drawing: &mut Drawing, ids: &HashSet<Uuid>) {
    let Some(page) = drawing.board_page_index() else {
        return;
    };
    if let Some(board) = drawing.pages[page].board.as_mut() {
        board.tracks.retain(|t| !ids.contains(&t.id));
        board.vias.retain(|v| !ids.contains(&v.id));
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
            Rc::new(whole.copper(drawing))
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
/// the right of way, then those it opened, shortest first, then a few that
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
    let (mut first, mut new, mut old) = (Vec::new(), Vec::new(), Vec::new());
    for c in list {
        let into = if was_open(&c.from, &c.to) {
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
