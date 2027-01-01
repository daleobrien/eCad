//! Finished routes laid again to run in bundles that turn together
//! ([`bundled`], N5 in `docs/roadmap.md`): the Route button's **Neater**,
//! done to the board a run hands over, after the rest of [`super`]. It spends
//! a little length and a few bends on looks, so it's done only when asked for.
//!
//! 1. **Lanes** ([`lane`]): each track is tried along lines beside its
//!    neighbours, between the same ends.
//! 2. **Again** ([`again`]): each route is taken up and laid again, layers and
//!    vias too, in the piece of board round it, then its tracks are tried along
//!    lanes. It's kept if the board is neater by enough.
//! 3. Lanes once more near what the second changed, and the moves of
//!    [`super`] with them. Then tracks still leaving their pads on a slant go
//!    straight out across the row of pads instead, a little longer for it
//!    ([`super::exits`]).
//!
//! What's kept has to make the board neater by more than the length and bends
//! it adds are worth, a bend counting as `bundle.bend_mm` of track. In all the
//! board gets at most `bundle.longer` longer. It never has more open, broken,
//! vias, sharp corners or pads that share a way into their pour, and no track
//! is left with less room than it had.

mod again;
mod lane;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::Range;

use uuid::Uuid;

use self::lane::{Laned, LANE_REACH};
use super::{boxes, comes_near, movable, put_on, Neaten};
use crate::footprint::Footprint;
use crate::geometry::{Pt, Rect};
use crate::model::Drawing;
use crate::neat::marks;
use crate::suggest::improve::whole::{board_of, Seen, Whole};
use crate::suggest::improve::BoardScore;
use crate::tuning;

/// How much neatness a track along a lane must gain for the share of the
/// board's length it adds, the dearest first: the best use of the length to
/// spare.
const PRICES: [f64; 2] = [2.0, 0.5];
/// How much of the work each step is, about.
const FIRST_LANES: Range<f32> = 0.0..0.15;
const AGAIN: Range<f32> = 0.15..0.85;
const LAST_LANES: Range<f32> = 0.85..1.0;
/// Rounding let by in a board's length, millimetres.
const SAME_LENGTH: f64 = 1e-3;

/// The board in `drawing` with the routes `whole` lets a run take up lying in
/// bundles, and its score; `None` when none can be neater. `go_on` hears how
/// much is done, 0 to 1, and says whether to: if not, `None` too.
pub(in crate::jobs::suggest::improve) fn bundled(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    whole: &Whole,
    go_on: &mut dyn FnMut(f32) -> bool,
) -> Option<(Drawing, BoardScore)> {
    let mut now = Standing {
        drawing: drawing.clone(),
        seen: whole.look(drawing),
    };
    let was = marks(&now.seen.copper, None).neatness().sum();
    let given = now.seen.score;
    let mut pass = Pass {
        drawing,
        footprints,
        whole,
        given,
        longest: given.length * (1.0 + tuning::current().bundle.longer) + SAME_LENGTH,
        go_on,
    };
    pass.along_lanes(&mut now, None, FIRST_LANES)?;
    let before = now.drawing.clone();
    pass.lay_again(&mut now, AGAIN)?;
    let near = changed_between(&before, &now.drawing);
    pass.along_lanes(&mut now, Some(&near), LAST_LANES)?;
    let neater = marks(&now.seen.copper, None).neatness().sum() < was;
    neater.then_some((now.drawing, now.seen.score))
}

/// The board as it stands, and how it was seen.
struct Standing {
    drawing: Drawing,
    seen: Seen,
}

/// What's asked of [`bundled`].
struct Pass<'a> {
    drawing: &'a Drawing,
    footprints: &'a HashMap<String, Footprint>,
    whole: &'a Whole<'a>,
    given: BoardScore,
    /// The longest the board may get, millimetres.
    longest: f64,
    go_on: &'a mut dyn FnMut(f32) -> bool,
}

/// The length there is to spend.
#[derive(Clone, Copy, Debug)]
struct Spare {
    left: f64,
    /// The board's length as it was given: what a length is a share of.
    whole: f64,
}

/// The length `extra` millimetres and `bends` more of them count as.
fn spent(extra: f64, bends: i64) -> f64 {
    extra.max(0.0) + bends.max(0) as f64 * tuning::current().bundle.bend_mm
}

impl Pass<'_> {
    /// Whether a board with `score` may be had for its looks.
    fn fine(&self, score: &BoardScore) -> bool {
        let given = &self.given;
        score.broken <= given.broken
            && score.open <= given.open
            && score.length <= self.longest
            && score.vias <= given.vias
            && score.sharp <= given.sharp
            && score.shared <= given.shared
    }

    /// Whether to go on, `done` of `all` along `part` of the work.
    fn goes_on(&mut self, part: &Range<f32>, done: usize, all: usize) -> bool {
        let share = done as f32 / all.max(1) as f32;
        (self.go_on)(part.start + (part.end - part.start) * share)
    }

    /// `now`'s tracks along lanes, each tried at each price; those near `only`
    /// if it's given, with the moves of [`super`] too. `None` when told to
    /// stop.
    fn along_lanes(
        &mut self,
        now: &mut Standing,
        only: Option<&[Rect]>,
        part: Range<f32>,
    ) -> Option<()> {
        let routes = movable(&now.drawing, &now.seen.loose);
        let Some(mut neaten) = Neaten::new(&now.drawing, self.footprints, routes) else {
            return Some(());
        };
        let room = neaten.rooms();
        let was = neaten.marks.neatness().sum();
        let mut spare = Spare {
            left: self.longest - now.seen.score.length,
            whole: self.given.length,
        };
        let mut changes: Vec<Rect> = Vec::new();
        // For each track that stayed where it was, the most one of its ways was
        // worth, and how many changes there had been. It isn't tried again for
        // more than that until something near it changes.
        let first = |points: &[Pt]| {
            let far = only.is_some_and(|only| !comes_near(points, LANE_REACH, only));
            far.then_some((0.0, 0))
        };
        let tracks = neaten.router.copper().tracks.iter();
        let mut stayed: Vec<Option<(f64, usize)>> = tracks.map(|t| first(&t.points)).collect();
        let all = PRICES.len() * neaten.routes.len();
        for (p, price) in PRICES.into_iter().enumerate() {
            for r in 0..neaten.routes.len() {
                if !self.goes_on(&part, p * neaten.routes.len() + r, all) {
                    return None;
                }
                for i in 0..neaten.routes[r].len() {
                    let t = neaten.routes[r][i];
                    let points = neaten.router.copper().tracks[t].points.clone();
                    let known = stayed[t].is_some_and(|(worth, when)| {
                        worth < price && !comes_near(&points, LANE_REACH + 1.0, &changes[when..])
                    });
                    if known {
                        continue;
                    }
                    stayed[t] = match neaten.lane(r, t, price, &mut spare) {
                        Laned::Moved => {
                            changes.extend(boxes(&points, 0.0));
                            changes.extend(boxes(&neaten.router.copper().tracks[t].points, 0.0));
                            None
                        }
                        Laned::Stayed { worth } => Some((worth, changes.len())),
                    };
                }
            }
        }
        if only.is_some() {
            let mut near = changed_between(self.drawing, &now.drawing);
            let reach = tuning::current().neat.gap_reach;
            near.extend(changes.iter().map(|c| c.inset(reach)));
            neaten.run(Some(&near));
            let squared = neaten.square_exits(&mut spare.left);
            neaten.run(Some(&squared));
        }
        // The last board it says yes to is the one that's put on.
        let mut seen = None;
        let next = put_on(
            &now.drawing,
            self.footprints,
            &neaten.moved,
            &room,
            &mut |next| {
                let look = self.whole.look(next);
                let fine = self.fine(&look.score);
                if fine {
                    seen = Some(look);
                }
                fine
            },
        );
        if let (Some(drawing), Some(seen)) = (next, seen) {
            if marks(&seen.copper, None).neatness().sum() < was {
                *now = Standing { drawing, seen };
            }
        }
        Some(())
    }
}

/// The boxes round each track on one of two boards and not the other, and as
/// far out as its neighbours count.
fn changed_between(a: &Drawing, b: &Drawing) -> Vec<Rect> {
    let tracks = |drawing| {
        let tracks = board_of(drawing).map_or(&[][..], |board| &board.tracks);
        let tracks = tracks.iter().map(|t| (t.id, &t.points[..]));
        tracks.collect::<HashMap<Uuid, &[Pt]>>()
    };
    let (a, b) = (tracks(a), tracks(b));
    let reach = tuning::current().neat.gap_reach;
    let changed = |of: &HashMap<Uuid, &[Pt]>, other: &HashMap<Uuid, &[Pt]>| {
        let changed = of
            .iter()
            .filter(|(id, points)| other.get(id) != Some(points));
        changed
            .flat_map(|(_, points)| boxes(points, reach))
            .collect::<Vec<_>>()
    };
    let mut out = changed(&a, &b);
    out.extend(changed(&b, &a));
    out
}
