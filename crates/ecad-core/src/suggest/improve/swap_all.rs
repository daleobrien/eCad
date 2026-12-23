//! Swap All: the swaps the board suggests ([`crate::swaps::suggest`]) made
//! one after another, best first, until none is left that helps.
//!
//! First those that delete no copper. After each, the connections (and the
//! pours, which follow the nets) are worked out again, and it must leave
//! fewer crossing, or as few and shorter; one that doesn't is put back and
//! not tried again.
//!
//! Then, in rounds, those that delete tracks too: swaps until none is
//! left, and what they left open routed again every way, the best kept.
//! A swap of routed pins is judged by straight lines, and once the board
//! is routed again there are always more of them, no better than the last.
//! So a round is kept only if the whole board scores better
//! ([`super::beats`]). When it doesn't, the swaps are tried one at a time,
//! and the first that makes the board better is kept and starts the next
//! round; when none does, that's the end. Copper drawn or changed by hand
//! stays, as in Improve.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::whole::{Seen, Whole};
use super::{beats, BoardScore};
use crate::board_copper::BoardCopper;
use crate::connections::{Connections, End, Routability, Score};
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::suggest::{best_first, candidates_every, lay};
use crate::swaps::{suggest, take, Suggestion};

/// What Swap All made.
#[derive(Clone, Debug)]
pub struct SwappedAll {
    pub drawing: Drawing,
    /// How many swaps.
    pub made: usize,
    /// How many connections it routed again.
    pub routed: usize,
    /// Whether it tried a round of swaps that delete tracks and put it
    /// back, the board no better for it.
    pub put_back: bool,
    /// How routable the board was, and is.
    pub before: Routability,
    pub after: Routability,
    /// How the board scored, and does (`None` without a board).
    pub scores: Option<(BoardScore, BoardScore)>,
}

/// Make the swaps worth making on the board in `drawing`, routing what they
/// open with `engines`. `go_on` is called before each swap and after each
/// connection routed; `None` when it stopped the work.
pub fn swap_all(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    engines: &[&'static dyn RouteEngine],
    go_on: &mut dyn FnMut() -> bool,
) -> Option<SwappedAll> {
    let mut out = SwappedAll {
        drawing: drawing.clone(),
        made: 0,
        routed: 0,
        put_back: false,
        before: Routability::default(),
        after: Routability::default(),
        scores: None,
    };
    let Some(whole) = Whole::new(drawing, footprints) else {
        return Some(out);
    };
    let given = whole.look(drawing);
    out.before = routability(&given.copper);
    let (swapped, made, _) = swaps(drawing.clone(), &whole, &HashSet::new(), go_on)?;
    out.drawing = swapped;
    out.made = made;
    let mut now = whole.look(&out.drawing);
    loop {
        let (next, made, ripped) = swaps(out.drawing.clone(), &whole, &now.loose, go_on)?;
        if !ripped {
            break;
        }
        let mut better = again(&whole, &now, next, engines, go_on)?.map(|kept| (kept, made));
        if better.is_none() && made > 1 {
            for swap in suggest(&out.drawing, &now.copper) {
                if !only(&swap, &now.loose) {
                    continue;
                }
                let mut next = out.drawing.clone();
                take(&mut next, &swap);
                if let Some(kept) = again(&whole, &now, next, engines, go_on)? {
                    better = Some((kept, 1));
                    break;
                }
            }
        }
        let Some(((next, then, routed), made)) = better else {
            out.put_back = true;
            break;
        };
        out.drawing = next;
        out.made += made;
        out.routed += routed;
        now = then;
    }
    out.after = routability(&now.copper);
    out.scores = Some((given.score, now.score));
    Some(out)
}

/// `next`, `now`'s board with swaps made, with what they opened (not what
/// was open already) routed the best way: the board, its look and how many
/// were routed, if it beats `now`. The outer `None` when `go_on` stopped it.
#[allow(clippy::type_complexity)]
fn again(
    whole: &Whole,
    now: &Seen,
    mut next: Drawing,
    engines: &[&'static dyn RouteEngine],
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Option<(Drawing, Seen, usize)>> {
    let mut wanted: Vec<(End, End)> = whole.look(&next).open;
    wanted.retain(|pair| !now.open.contains(pair));
    let prints = whole.footprints;
    let found = candidates_every(&next, prints, &wanted, engines, None, go_on, &mut |_| {});
    if !go_on() {
        return None;
    }
    let routed = match best_first(&found).first() {
        Some(&best) => lay(&mut next, &found[best].suggestions),
        None => 0,
    };
    let then = whole.look(&next);
    Some(beats(&then.score, &now.score).then_some((next, then, routed)))
}

/// Whether `swap` deletes only copper in `loose`.
fn only(swap: &Suggestion, loose: &HashSet<Uuid>) -> bool {
    let mut going = swap.rip_tracks.iter().chain(&swap.rip_vias);
    going.all(|id| loose.contains(id))
}

fn routability(copper: &BoardCopper) -> Routability {
    Connections::new(copper).routability()
}

/// `drawing` with swaps made, best first, until none is left that deletes
/// only copper in `loose` (none, when that's empty): how many, and whether
/// any deleted copper. Each of those leaves less copper to delete, and
/// each other one a better ratsnest, so it ends.
fn swaps(
    mut drawing: Drawing,
    whole: &Whole,
    loose: &HashSet<Uuid>,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<(Drawing, usize, bool)> {
    let mut copper = whole.copper(&drawing);
    let mut refused: HashSet<String> = HashSet::new();
    let (mut made, mut ripped) = (0, false);
    loop {
        if !go_on() {
            return None;
        }
        let next = suggest(&drawing, &copper)
            .into_iter()
            .find(|s| only(s, loose) && !refused.contains(&s.key()));
        let Some(next) = next else {
            return Some((drawing, made, ripped));
        };
        let mut tried = drawing.clone();
        let changed = take(&mut tried, &next);
        let then = whole.copper(&tried);
        let better = || Score::better_than(routability(&copper), routability(&then), 0.0);
        if changed && (next.rips() || better()) {
            drawing = tried;
            copper = then;
            made += 1;
            ripped |= next.rips();
        } else {
            refused.insert(next.key());
        }
    }
}
