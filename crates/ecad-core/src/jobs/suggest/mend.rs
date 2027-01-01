//! Mending: what's open once a way of Route's is laid and the pours are
//! filled again, routed on the board as the way left it.
//!
//! A way is asked for the connections open at the start. One a pour joins
//! isn't among them, but a track laid later can cut that pour, and then it's
//! open with nothing left to route it. So the best ways are looked at whole:
//! the pours filled, each connection open that was joined or asked for
//! routed with rip-up ([`super::suggest_rip_up`]; only what the mending
//! itself laid is taken up), and again while that leaves fewer open, as
//! what mends one pour may cut another.
//!
//! What's open after that is mostly a pad shut in by the way's own routes.
//! So the best few are gone over once more at the end, those routes taken
//! up and laid again too ([`Mender::take_up`]). It takes a good deal
//! longer, so not every way has it.

use std::collections::HashMap;

use uuid::Uuid;

use super::rip_up::take_up;
use super::{lay, suggest_rip_up, Suggestion};
use crate::board_copper::BoardCopper;
use crate::connections::{Connections, End};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{fill_board_with, FillMemo};
use crate::topo::Steer;
use crate::tuning;

/// A pad: its placement, and its place in its footprint.
type PadKey = (Uuid, usize);

fn key(end: &End) -> PadKey {
    (end.placement, end.pad)
}

/// Mends ways found on one board for one lot of connections.
pub(super) struct Mender<'a> {
    drawing: &'a Drawing,
    footprints: &'a HashMap<String, Footprint>,
    netlist: Netlist,
    /// Which pads are to be joined in the end: those with the same number,
    /// joined at the start or through what was asked for. Any other
    /// connection was open and not asked for, so it's left.
    whole: HashMap<PadKey, usize>,
    memo: FillMemo,
}

impl<'a> Mender<'a> {
    pub fn new(
        drawing: &'a Drawing,
        footprints: &'a HashMap<String, Footprint>,
        wanted: &[(End, End)],
    ) -> Self {
        let mut mender = Self {
            drawing,
            footprints,
            netlist: Netlist::new(drawing),
            whole: HashMap::new(),
            memo: FillMemo::default(),
        };
        let mut whole = groups(&mender.copper(drawing));
        for (a, b) in wanted {
            let ends = (whole.get(&key(a)).copied(), whole.get(&key(b)).copied());
            if let (Some(a), Some(b)) = ends {
                whole.values_mut().filter(|g| **g == b).for_each(|g| *g = a);
            }
        }
        mender.whole = whole;
        mender
    }

    /// The copper on `drawing`'s board, its pours filled.
    fn copper(&mut self, drawing: &Drawing) -> BoardCopper {
        let memo = Some(&mut self.memo);
        let fills = fill_board_with(drawing, self.footprints, &self.netlist, memo);
        BoardCopper::with_netlist(drawing, self.footprints, Some(&fills), &self.netlist)
    }

    /// The connections open in `copper` that are the way's to make, the
    /// shortest first.
    fn open(&self, copper: &BoardCopper) -> Vec<(End, End)> {
        let mut open = Connections::pairs(&Connections::new(copper).list);
        open.retain(|(a, b)| {
            let (a, b) = (self.whole.get(&key(a)), self.whole.get(&key(b)));
            a.is_some() && a == b
        });
        let far = |(a, b): &(End, End)| Pt::distance(a.at, b.at);
        open.sort_by(|a, b| far(a).total_cmp(&far(b)));
        open
    }

    /// `found`, a way's suggestions, with what it leaves open routed too:
    /// those added at the end, with why for any there's no way for; those
    /// that failed but are joined now left out. `Some(None)` when nothing
    /// can be mended, `None` when `go_on` stopped it.
    #[allow(clippy::option_option)]
    pub fn mend(
        &mut self,
        found: &[Suggestion],
        steer: Steer<'_>,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Option<Option<Vec<Suggestion>>> {
        let mut drawing = self.drawing.clone();
        lay(&mut drawing, found);
        let mut copper = self.copper(&drawing);
        let mut open = self.open(&copper);
        let mut added: Vec<Suggestion> = Vec::new();
        let mut failed: Vec<Suggestion> = Vec::new();
        for _ in 0..tuning::current().best.mend_rounds {
            if open.is_empty() {
                break;
            }
            let tried = suggest_rip_up(&drawing, self.footprints, &open, steer, go_on)?;
            let (laid, not): (Vec<_>, Vec<_>) = tried.into_iter().partition(|s| s.result.is_ok());
            let mut next = drawing.clone();
            lay(&mut next, &laid);
            let next_copper = self.copper(&next);
            let left = self.open(&next_copper);
            if left.len() >= open.len() {
                if added.is_empty() {
                    return Some(None);
                }
                failed = not;
                break;
            }
            (drawing, copper, open) = (next, next_copper, left);
            added.extend(laid);
            failed = not;
        }
        if added.is_empty() {
            return Some(None);
        }
        let ways: Vec<Suggestion> = laid_of(found).chain(laid_of(&added)).collect();
        failed.extend(found.iter().filter(|s| s.result.is_err()).cloned());
        Some(Some(with_reasons(&copper, ways, &failed)))
    }

    /// `found`, a way's suggestions, with what it leaves open routed by
    /// taking up the way's own routes that are in its way and laying them
    /// again ([`super::rip_up::take_up`]), up to
    /// `tuning.best.take_up_rounds` times while that leaves fewer open;
    /// `None` when it never does. And whether it got to its end: stopped by
    /// `go_on`, what it had gained is kept.
    pub fn take_up(
        &mut self,
        found: &[Suggestion],
        steer: Steer<'_>,
        go_on: &mut dyn FnMut() -> bool,
    ) -> (Option<Vec<Suggestion>>, bool) {
        let mut ways: Vec<Suggestion> = laid_of(found).collect();
        let mut drawing = self.drawing.clone();
        lay(&mut drawing, &ways);
        let mut copper = self.copper(&drawing);
        let mut open = self.open(&copper);
        let mut failed: Vec<Suggestion> = Vec::new();
        let (mut better, mut ended) = (false, true);
        for _ in 0..tuning::current().best.take_up_rounds {
            if open.is_empty() || !ended {
                break;
            }
            let (tried, to_end) = take_up(
                self.drawing,
                self.footprints,
                &self.netlist,
                &ways,
                &open,
                steer,
                go_on,
            );
            ended = to_end;
            let (laid, not): (Vec<_>, Vec<_>) = tried.into_iter().partition(|s| s.result.is_ok());
            let mut next = self.drawing.clone();
            lay(&mut next, &laid);
            let next_copper = self.copper(&next);
            let left = self.open(&next_copper);
            if left.len() >= open.len() {
                break;
            }
            (ways, copper, open, failed) = (laid, next_copper, left, not);
            better = true;
        }
        failed.extend(found.iter().filter(|s| s.result.is_err()).cloned());
        let told = better.then(|| with_reasons(&copper, ways, &failed));
        (told, ended)
    }
}

/// Those of `found` that have a way.
fn laid_of(found: &[Suggestion]) -> impl Iterator<Item = Suggestion> + '_ {
    found.iter().filter(|s| s.result.is_ok()).cloned()
}

/// `ways`, and after them why there's none for each connection in `failed`
/// that's still apart in `copper`: the first reason there for each.
fn with_reasons(
    copper: &BoardCopper,
    ways: Vec<Suggestion>,
    failed: &[Suggestion],
) -> Vec<Suggestion> {
    let group = groups(copper);
    let apart = |s: &Suggestion| group.get(&key(&s.from)) != group.get(&key(&s.to));
    let mut all = ways;
    for s in failed.iter().filter(|s| apart(s)) {
        let same = |o: &Suggestion| {
            let ends = (key(&o.from), key(&o.to));
            ends == (key(&s.from), key(&s.to)) || ends == (key(&s.to), key(&s.from))
        };
        if !all.iter().any(same) {
            all.push(s.clone());
        }
    }
    all
}

/// The piece of copper each pad is on.
fn groups(copper: &BoardCopper) -> HashMap<PadKey, usize> {
    let pads = copper.pads.iter().enumerate();
    pads.map(|(i, pad)| ((pad.placement, pad.index), copper.group[i]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{CopperLayer, Zone};
    use crate::engine::MAZE;
    use crate::suggest::breaks::tests::{bare, board, walled};
    use crate::suggest::candidates::{lay_best_again, Candidate, Judge};
    use crate::suggest::suggest;

    fn maze() -> Steer<'static> {
        Steer {
            engine: Some(&MAZE),
            ..Steer::default()
        }
    }

    fn pairs(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Vec<(End, End)> {
        let copper = BoardCopper::new(drawing, footprints);
        Connections::pairs(&Connections::new(&copper).list)
    }

    #[test]
    fn a_pour_a_way_cuts_is_joined_again() {
        // GND joined by a pour on top, and /A laid as a wall across it.
        let (mut drawing, footprints) = bare();
        let zone = Zone::new("GND", CopperLayer::Top);
        board(&mut drawing).zones.push(zone);
        let wanted = pairs(&drawing, &footprints);
        let round = suggest(&drawing, &footprints, &wanted);
        let cut = walled(&mut drawing, &round);
        let mut judge = Judge::new(&drawing, &footprints);
        assert!(judge.score("cut", cut.clone()).open > 0);

        let mut mender = Mender::new(&drawing, &footprints, &wanted);
        let mended = mender.mend(&cut, maze(), &mut || true).unwrap();
        let mended = judge.score("mended", mended.expect("a way to mend it"));
        assert_eq!((mended.clashes, mended.open), (0, 0));
        assert_eq!(mended.routed, mended.suggestions.len());
        assert!(mended.suggestions.len() > cut.len());
        // The way itself is as it was.
        assert_eq!(mended.suggestions[0], cut[0]);

        // Told to stop, it gives nothing; with nothing open, neither.
        assert_eq!(mender.mend(&cut, maze(), &mut || false), None);
        assert_eq!(mender.mend(&round, maze(), &mut || true), Some(None));
    }

    #[test]
    fn only_what_was_asked_for_or_joined_is_mended() {
        // No pour: both nets open, and one asked for.
        let (drawing, footprints) = bare();
        let all = pairs(&drawing, &footprints);
        assert_eq!(all.len(), 2);
        let found = suggest(&drawing, &footprints, &all[..1]);
        let mut mender = Mender::new(&drawing, &footprints, &all[..1]);
        assert_eq!(mender.mend(&found, maze(), &mut || true), Some(None));
        // Asked for, it's routed, though the way has nothing on it.
        let mut mender = Mender::new(&drawing, &footprints, &all);
        let mended = mender.mend(&found, maze(), &mut || true).unwrap();
        assert_eq!(mended.expect("the other").len(), 2);
    }
    #[test]
    fn a_ways_own_route_shutting_another_in_is_laid_again() {
        // One layer, and one net laid as a wall the other can't pass.
        let (mut drawing, footprints) = bare();
        board(&mut drawing).layer_count = 1;
        let wanted = pairs(&drawing, &footprints);
        let round = suggest(&drawing, &footprints, &wanted);
        let mut shut = walled(&mut drawing, &round);
        shut.truncate(1);
        let mut judge = Judge::new(&drawing, &footprints);
        assert_eq!(judge.score("shut", shut.clone()).open, 1);

        // Mending leaves the wall where it is, so finds no way.
        let mut mender = Mender::new(&drawing, &footprints, &wanted);
        assert_eq!(mender.mend(&shut, maze(), &mut || true), Some(None));
        let mut steps = 0_usize;
        let (again, ended) = mender.take_up(&shut, maze(), &mut || {
            steps += 1;
            true
        });
        assert!(ended && steps > 0);
        let again = judge.score("again", again.expect("room for it"));
        assert_eq!((again.clashes, again.open, again.routed), (0, 0, 2));

        // Stopped at any step, it has all it had or more, and says so.
        for most in 0..steps {
            let mut left = most;
            let (part, ended) = mender.take_up(&shut, maze(), &mut || {
                left = left.saturating_sub(1);
                left > 0
            });
            assert!(!ended);
            if let Some(part) = part {
                let part = judge.score("part", part);
                assert_eq!((part.clashes, part.open), (0, 0));
            }
        }
        // With nothing open there's nothing to do.
        assert_eq!(mender.take_up(&round, maze(), &mut || true), (None, true));
    }

    #[test]
    fn the_best_ways_are_laid_again_and_the_best_of_that_kept() {
        let (mut drawing, footprints) = bare();
        board(&mut drawing).layer_count = 1;
        let wanted = pairs(&drawing, &footprints);
        let round = suggest(&drawing, &footprints, &wanted);
        let mut shut = walled(&mut drawing, &round);
        shut.truncate(1);
        let mut judge = Judge::new(&drawing, &footprints);
        let shut = judge.score("Shut", shut);
        let nothing = judge.score("Nothing", Vec::new());
        let round = judge.score("Round", round);
        assert_eq!(round.open, 0);
        let again = |found: &[Candidate], most: usize| {
            let mut left = most;
            let go_on = &mut || {
                left = left.saturating_sub(1);
                left > 0
            };
            lay_best_again(&drawing, &footprints, &wanted, &[&MAZE], found, go_on)
        };
        let both = [nothing, shut.clone()];
        let laid = again(&both, usize::MAX).expect("room for it");
        assert_eq!(laid.name, "Shut \u{b7} Re-laid");
        assert_eq!((laid.clashes, laid.open), (0, 0));
        // Nothing to add to a way with nothing open, or with no way at all.
        assert_eq!(again(&[shut.clone(), round], usize::MAX), None);
        assert_eq!(again(&[], usize::MAX), None);
        // One laid again before a stop doesn't change what's found after it.
        let carried_on = again(&[shut.clone(), laid.clone()], usize::MAX);
        assert_eq!(carried_on.map(|c| (c.name, c.open)), Some((laid.name, 0)));

        // One stopped part way says so, and it's better than what there was.
        for most in 1..20 {
            if let Some(part) = again(std::slice::from_ref(&shut), most) {
                assert!(part.name.starts_with("Shut \u{b7} Re-laid"));
                assert!(part.open < shut.open);
            }
        }
    }
}
