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

use uuid::Uuid;

use super::whole::{board_of, Whole};
use super::Try;
use crate::board::Board;
use crate::board_copper::segment_distance;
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
    let mut keys = HashSet::new();
    let singles: Vec<Swap> = [&bare, drawing]
        .into_iter()
        .flat_map(|d| {
            let found = swaps::suggest(d, &whole.copper(d));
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
        out.extend(right_of_way(board, &now.loose, whole, drawing));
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
fn right_of_way(
    board: &Board,
    loose: &HashSet<Uuid>,
    whole: &Whole,
    drawing: &Drawing,
) -> Vec<Move> {
    let limits = &tuning::current().improve;
    let via_mm = tuning::current().cost.via_mm;
    let copper = whole.copper(drawing);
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

/// Make `m`'s swaps on `drawing`, taking up the copper that must go with
/// them and what `m` itself takes up. `false` when it can't be made: it
/// needs copper gone that isn't `loose`, or changes nothing.
pub(super) fn take_up(
    drawing: &mut Drawing,
    m: &Move,
    whole: &Whole,
    loose: &HashSet<Uuid>,
) -> bool {
    remove(drawing, &m.rip);
    for swap in &m.swaps {
        let copper = whole.copper(drawing);
        let Some(moving) = swaps::moving(drawing, &copper, swap) else {
            return false;
        };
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
            return false;
        }
        remove(drawing, &rip);
        if !swaps::apply(drawing, swap) {
            return false;
        }
    }
    true
}

/// The connections to route once `m` is made on `drawing`: the one with
/// the right of way, then those it opened, shortest first, then a few that
/// were `open` before, which may have a way now.
pub(super) fn wanted(
    drawing: &Drawing,
    m: &Move,
    whole: &Whole,
    open: &[(End, End)],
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
    old.truncate(tuning::current().improve.others);
    first.into_iter().chain(new).chain(old).collect()
}
