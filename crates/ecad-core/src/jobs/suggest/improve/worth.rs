//! Whether a swap the board suggests ([`crate::swaps::suggest`]) leaves the
//! whole board better, before it's offered. A suggestion is judged by
//! straight lines, a routed pin as though it were unrouted; once routed
//! again the board may be worse than it was.
//!
//! So a swap that deletes tracks, or opens a connection, is made on a copy
//! and what it opened routed again every way, and the board must score
//! better ([`super::beats`]), as in Swap All. One that only trades pins not
//! routed yet has no routing to score: it must break no more rules, and
//! leave fewer connections crossing, or as few and shorter, once the pours
//! follow the nets.
//!
//! The app's Swaps list and the server's `swaps` both keep a
//! [`SwapsJudged`], and make a swap with [`Worthy::make`].

use std::collections::HashMap;

use super::swap_all::{again, routability};
use super::whole::{Seen, Whole};
use crate::connections::Score;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::suggest::{lay, Suggestion as Way};
use crate::swaps::{take, Suggestion};

/// A swap that leaves the whole board better.
#[derive(Clone, Debug)]
pub struct Worthy {
    pub swap: Suggestion,
    /// What it opens, routed the way it was judged by: laid
    /// after the swap ([`Worthy::make`]), it gives the board that was
    /// better. Empty when it opens nothing.
    pub routes: Vec<Way>,
}

impl Worthy {
    /// Make the swap on `drawing`, the one it was judged on, deleting the
    /// copper that goes with it, and with `reroute` lay the routes it was
    /// judged by. How many it laid; `None` when there was nothing to swap.
    pub fn make(&self, drawing: &mut Drawing, reroute: bool) -> Option<usize> {
        if !take(drawing, &self.swap) {
            return None;
        }
        Some(if reroute {
            lay(drawing, &self.routes)
        } else {
            0
        })
    }
}

/// How far down a list of suggested swaps the judging has got, and what it
/// kept. It may be stopped and carried on, on the same board and list.
#[derive(Clone, Debug, Default)]
pub struct SwapsJudged {
    /// How many of the list are judged, from its start.
    pub checked: usize,
    /// Those of them that leave the whole board better, in the list's order.
    pub kept: Vec<Worthy>,
}

impl SwapsJudged {
    /// Whether `list` needs no more judging to give `most` swaps.
    pub fn done(&self, list: &[Suggestion], most: usize) -> bool {
        self.checked >= list.len() || self.kept.len() >= most
    }

    /// Judge the rest of `list`, the swaps suggested on the board in
    /// `drawing`, until `most` are kept. What they open is routed with
    /// `engines`. `go_on` is given how many are checked, before each swap
    /// and after each connection routed; when it says no the work stops,
    /// the swap it was on not counted. `tell` hears after each swap.
    #[allow(clippy::too_many_arguments)]
    pub fn carry_on(
        &mut self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
        engines: &[&'static dyn RouteEngine],
        list: &[Suggestion],
        most: usize,
        go_on: &mut dyn FnMut(usize) -> bool,
        tell: &mut dyn FnMut(&Self),
    ) {
        if self.done(list, most) {
            return;
        }
        let Some(whole) = Whole::new(drawing, footprints) else {
            self.checked = list.len();
            return;
        };
        let now = whole.look(drawing);
        while !self.done(list, most) {
            let checked = self.checked;
            let mut go_on = || go_on(checked);
            if !go_on() {
                return;
            }
            let swap = &list[checked];
            let Some(found) = judge(&whole, &now, drawing, swap, engines, &mut go_on) else {
                return;
            };
            self.checked += 1;
            self.kept.extend(found);
            tell(self);
        }
    }
}

/// `swap` if it leaves `now`, `drawing`'s board, better. The outer `None`
/// when `go_on` stopped it.
fn judge(
    whole: &Whole,
    now: &Seen,
    drawing: &Drawing,
    swap: &Suggestion,
    engines: &[&'static dyn RouteEngine],
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Option<Worthy>> {
    let mut next = drawing.clone();
    if !take(&mut next, swap) {
        return Some(None);
    }
    let worthy = |routes| Worthy {
        swap: swap.clone(),
        routes,
    };
    let then = whole.look(&next);
    if !swap.rips() && then.score.open <= now.score.open {
        let better = then.score.broken <= now.score.broken
            && Score::better_than(routability(&now.copper), routability(&then.copper), 0.0);
        return Some(better.then(|| worthy(Vec::new())));
    }
    let kept = again(whole, now, next, engines, go_on)?;
    Some(kept.map(|kept| worthy(kept.routes)))
}
