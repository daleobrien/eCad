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
use std::sync::Arc;

use uuid::Uuid;

use super::whole::{Seen, Whole};
use super::{beats, BoardScore};
use crate::board_copper::BoardCopper;
use crate::connections::{Connections, End, Routability, Score};
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::suggest::{best_first, candidates_every, lay, Suggestion as Way};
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

/// Where Swap All has got to: the swaps it's working down, and which it's
/// on.
#[derive(Clone, Debug)]
pub struct SwapStage {
    pub doing: SwapDoing,
    /// The swaps it's working down, best first.
    pub list: Arc<Vec<Suggestion>>,
    /// The one of `list` it's on; `None` when it's on all of them.
    pub at: Option<usize>,
    /// How many swaps are made: this round while swapping, else kept.
    pub made: usize,
}

/// What Swap All is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwapDoing {
    /// Making one swap after another.
    Swapping,
    /// Routing again what a round of swaps, `list`, opened.
    Routing,
    /// Making one swap and routing again, to see if it's better.
    Trying,
}

/// Make the swaps worth making on the board in `drawing`, routing what they
/// open with `engines`. `go_on` is called before each swap and after each
/// connection routed; `None` when it stopped the work. `tell` hears where
/// it's got to.
pub fn swap_all(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    engines: &[&'static dyn RouteEngine],
    go_on: &mut dyn FnMut() -> bool,
    tell: &mut dyn FnMut(SwapStage),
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
    let (swapped, taken) = swaps(drawing.clone(), &whole, &HashSet::new(), go_on, tell)?;
    out.drawing = swapped;
    out.made = taken.len();
    let mut now = whole.look(&out.drawing);
    loop {
        let (next, taken) = swaps(out.drawing.clone(), &whole, &now.loose, go_on, tell)?;
        if !taken.iter().any(Suggestion::rips) {
            break;
        }
        let made = taken.len();
        tell(SwapStage {
            doing: SwapDoing::Routing,
            list: Arc::new(taken),
            at: None,
            made: out.made,
        });
        let mut better = again(&whole, &now, next, engines, go_on)?.map(|kept| (kept, made));
        if better.is_none() && made > 1 {
            let mut singles = suggest(&out.drawing, &now.copper);
            singles.retain(|swap| only(swap, &now.loose));
            let singles = Arc::new(singles);
            for (i, swap) in singles.iter().enumerate() {
                tell(SwapStage {
                    doing: SwapDoing::Trying,
                    list: singles.clone(),
                    at: Some(i),
                    made: out.made,
                });
                let mut next = out.drawing.clone();
                take(&mut next, swap);
                if let Some(kept) = again(&whole, &now, next, engines, go_on)? {
                    better = Some((kept, 1));
                    break;
                }
            }
        }
        let Some((kept, made)) = better else {
            out.put_back = true;
            break;
        };
        out.drawing = kept.drawing;
        out.made += made;
        out.routed += kept.routed;
        now = kept.seen;
    }
    out.after = routability(&now.copper);
    out.scores = Some((given.score, now.score));
    Some(out)
}

/// A board with swaps made and routed again, better than it was.
pub(super) struct Again {
    pub drawing: Drawing,
    pub seen: Seen,
    /// The routes laid, as [`lay`] takes them, and how many it laid.
    pub routes: Vec<Way>,
    pub routed: usize,
}

/// `next`, `now`'s board with swaps made, with what they opened (not what
/// was open already) routed the best way, if it beats `now`. The outer
/// `None` when `go_on` stopped it.
pub(super) fn again(
    whole: &Whole,
    now: &Seen,
    mut next: Drawing,
    engines: &[&'static dyn RouteEngine],
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Option<Again>> {
    let mut wanted: Vec<(End, End)> = whole.look(&next).open;
    wanted.retain(|pair| !now.open.contains(pair));
    let prints = whole.footprints;
    let found = candidates_every(&next, prints, &wanted, engines, None, go_on, &mut |_| {});
    if !go_on() {
        return None;
    }
    let routes = match best_first(&found).first() {
        Some(&best) => found[best].suggestions.clone(),
        None => Vec::new(),
    };
    let routed = lay(&mut next, &routes);
    let seen = whole.look(&next);
    Some(beats(&seen.score, &now.score).then_some(Again {
        drawing: next,
        seen,
        routes,
        routed,
    }))
}

/// Whether `swap` deletes only copper in `loose`.
fn only(swap: &Suggestion, loose: &HashSet<Uuid>) -> bool {
    let mut going = swap.rip_tracks.iter().chain(&swap.rip_vias);
    going.all(|id| loose.contains(id))
}

pub(super) fn routability(copper: &BoardCopper) -> Routability {
    Connections::new(copper).routability()
}

/// `drawing` with swaps made, best first, until none is left that deletes
/// only copper in `loose` (none, when that's empty), and the swaps made. Each that deletes any leaves less copper to delete, and
/// each other one a better ratsnest, so it ends.
fn swaps(
    mut drawing: Drawing,
    whole: &Whole,
    loose: &HashSet<Uuid>,
    go_on: &mut dyn FnMut() -> bool,
    tell: &mut dyn FnMut(SwapStage),
) -> Option<(Drawing, Vec<Suggestion>)> {
    let mut copper = whole.copper(&drawing);
    let mut refused: HashSet<String> = HashSet::new();
    let mut made: Vec<Suggestion> = Vec::new();
    loop {
        if !go_on() {
            return None;
        }
        let mut list = suggest(&drawing, &copper);
        list.retain(|s| only(s, loose) && !refused.contains(&s.key()));
        let Some(next) = list.first().cloned() else {
            return Some((drawing, made));
        };
        tell(SwapStage {
            doing: SwapDoing::Swapping,
            list: Arc::new(list),
            at: Some(0),
            made: made.len(),
        });
        let mut tried = drawing.clone();
        let changed = take(&mut tried, &next);
        let then = whole.copper(&tried);
        let better = || Score::better_than(routability(&copper), routability(&then), 0.0);
        if changed && (next.rips() || better()) {
            drawing = tried;
            copper = then;
            made.push(next);
        } else {
            refused.insert(next.key());
        }
    }
}
