//! The last pass over routes: the turns each can do without taken out, for no
//! more length ([`fewer_turns`]). What an Improve run hands over has its spare
//! copper taken off first ([`spare`](super::spare)). It's done to what a run hands over, never
//! to what the run goes on from, so it can't change what gets routed. The
//! board must then break no more rules and have no more left open (moving a
//! track can cut a pour in two); routes that would are left as they were.
//! A route that goes round a pad of its own net to a via or pad joined to it
//! stops at that pad, or goes through it when it has to get there
//! (`by_its_pad`). One whose end only touches a via of its net goes on to the
//! via's middle (`to_its_via`).
//! After that, tracks are laid more neatly ([`neaten`](super::neaten)), and, when
//! asked for, routes are laid again in bundles ([`Improved::in_bundles`]).
//!
//! Tracks at any angle, those changed by hand, and nets with a pair or a
//! length to keep aren't touched.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::neaten::{bundled, neatened};
use super::spare::without_spare;
use super::whole::{board_of, loose, Whole};
use super::{BoardScore, Improved, Scope, Shorten};
use crate::band::{fewer_turns, Style};
use crate::board::Track;
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::geometry::{path_length, Pt};
use crate::laid::{pad_ref, record_again, LaidRoute};
use crate::model::Drawing;
use crate::neat::neatness;
use crate::netlist::Netlist;
use crate::own_pad::into_a_pad;
use crate::route::Router;
use crate::suggest::candidates::{Candidate, Judge};
use crate::suggest::{lay, Suggestion};
use crate::track_edit::nearest_on;

/// The most boards judged in one pass, so one where many routes can't be
/// changed ends.
pub(super) const LOOKS: usize = 40;
/// How much longer a whole board counts as no longer, millimetres: rounding,
/// track by track.
const SAME_LENGTH: f64 = 1e-3;
/// The least neatness must drop for a board to be offered for that alone.
const NEATER: f64 = 1e-3;

/// The board in `drawing` with `changes` made, in order, to the routes made of `may`,
/// where `ok` says it's no worse. `None` when nothing changed.
fn tidied(
    changes: &[Change],
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    may: &HashSet<Uuid>,
    ok: &mut dyn FnMut(&Drawing) -> bool,
) -> Option<Drawing> {
    let routes = board_of(drawing)?.routes.iter();
    let routes =
        routes.filter(|r| !r.style.any_angle() && r.tracks.iter().all(|t| may.contains(t)));
    let ids: Vec<Uuid> = routes.map(|r| r.id).collect();
    let mut now: Option<Drawing> = None;
    for &change in changes {
        let next = by_halves(
            now.as_ref().unwrap_or(drawing),
            ids.clone(),
            &mut |now, ids| changed_by(change, now, footprints, ids),
            ok,
        );
        now = next.or(now);
    }
    now
}

/// What's done to routes first.
const FIRST: &[Change] = &[Change::Meet, Change::Stop, Change::Straighten];
/// And once nothing else will move them: through a pad can be a turn more than
/// round it, and less neat.
const LAST: &[Change] = &[Change::Through];

/// What's done to a route to tidy it.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// Taken on to the middle of a via of its net its end only touches.
    Meet,
    /// Ended at a pad of its own net it goes round.
    Stop,
    /// Taken through such a pad, on to where it went: when it has to get
    /// there.
    Through,
    /// Its needless turns taken out.
    Straighten,
}

/// The board in `drawing` with what `make` makes of routes `ids`, where `ok`
/// says it's no worse; `None` when nothing changed. All are tried at once;
/// where that's worse, each half, down to a route.
pub(super) fn by_halves(
    drawing: &Drawing,
    ids: Vec<Uuid>,
    make: &mut dyn FnMut(&Drawing, &[Uuid]) -> Option<Drawing>,
    ok: &mut dyn FnMut(&Drawing) -> bool,
) -> Option<Drawing> {
    // Each with the split it's the second half of, if it is.
    let mut left = vec![(ids, None)];
    let mut now = None;
    let (mut looks, mut splits) = (0, 0);
    // The split whose first half was taken as it was: with the second it would
    // be the board already refused.
    let mut refused = None;
    while let Some((ids, second)) = left.pop() {
        let known = second.is_some() && second == refused;
        if !known {
            let Some(next) = make(now.as_ref().unwrap_or(drawing), &ids) else {
                continue;
            };
            if looks == LOOKS {
                break;
            }
            looks += 1;
            if ok(&next) {
                now = Some(next);
                // Its other half is on top now.
                let other = left.last().and_then(|l: &(Vec<Uuid>, Option<usize>)| l.1);
                refused = if second.is_none() { other } else { None };
                continue;
            }
        }
        if ids.len() > 1 {
            let (a, b) = ids.split_at(ids.len() / 2);
            splits += 1;
            left.push((b.to_vec(), Some(splits)));
            left.push((a.to_vec(), None));
        }
    }
    now
}

/// `drawing` with `change` made to routes `ids`, each clear of all the copper
/// there is, those already done among it. `None` when it changes none.
fn changed_by(
    change: Change,
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    ids: &[Uuid],
) -> Option<Drawing> {
    let mut out = drawing.clone();
    let mut router = Router::new(drawing, footprints)?;
    let page = drawing.board_page_index()?;
    let board = out.pages[page].board.as_mut()?;
    let mut changed: HashSet<Uuid> = HashSet::new();
    for route in board.routes.iter_mut().filter(|r| ids.contains(&r.id)) {
        if change != Change::Straighten {
            let done = match change {
                Change::Meet => to_its_via(&mut router, route, &mut board.tracks),
                _ => by_its_pad(change, &mut router, route, &mut board.tracks),
            };
            if done {
                changed.insert(route.id);
            }
            continue;
        }
        for track in board.tracks.iter_mut() {
            if !route.tracks.contains(&track.id) {
                continue;
            }
            if let Some(points) = with_fewer(&router, track, route.style) {
                track.points = points;
                router.shift(std::slice::from_ref(track), &[]);
                changed.insert(route.id);
            }
        }
    }
    if changed.is_empty() {
        return None;
    }
    for route in board.routes.iter_mut().filter(|r| changed.contains(&r.id)) {
        *route = record_again(&router, route, &board.tracks, &board.vias);
    }
    Some(out)
}

/// Whether either end of `route` that touched a via of its net, and nothing
/// else held, is now at its middle: its track among `tracks`, and where the
/// route says it goes, changed.
fn to_its_via(router: &mut Router, route: &mut LaidRoute, tracks: &mut [Track]) -> bool {
    let mut changed = false;
    for at_end in [false, true] {
        let id = if at_end {
            route.tracks.last()
        } else {
            route.tracks.first()
        };
        let pad = if at_end { route.to_pad } else { route.from_pad };
        let Some(track) = id.and_then(|id| tracks.iter_mut().find(|t| t.id == *id)) else {
            continue;
        };
        let mut points = track.points.clone();
        if !at_end {
            points.reverse();
        }
        if pad.is_some() {
            continue;
        }
        let Some((mut points, at)) = onto_a_via(router, track, &points, route.style) else {
            continue;
        };
        if at_end {
            route.to = at;
        } else {
            route.from = at;
            points.reverse();
        }
        track.points = points;
        router.shift(std::slice::from_ref(track), &[]);
        changed = true;
    }
    changed
}

/// `points`, of `track`, taken on to the middle of the via their end only
/// touches, and where that is; `None` when the end is at a via's middle, in a
/// pad or on another track, or there's no clear way.
fn onto_a_via(
    router: &Router,
    track: &Track,
    points: &[Pt],
    style: Style,
) -> Option<(Vec<Pt>, Pt)> {
    let copper = router.copper();
    let at = copper.tracks.iter().position(|t| t.id == track.id)?;
    let item = copper.track_base() + at;
    let (start, half, end) = (router.start_of(item), track.width / 2.0, *points.last()?);
    let ours = |i: usize| copper.group[i] == copper.group[item];
    let base = copper.track_base() + copper.tracks.len();
    let vias = copper.vias.iter().enumerate();
    let vias = vias.filter(|(v, via)| ours(base + v) && via.on(track.layer));
    let gap = |at: Pt| at.distance(end);
    let via = vias
        .map(|(_, via)| via)
        .filter(|via| gap(via.at) < via.diameter / 2.0 + half)
        .min_by(|a, b| gap(a.at).total_cmp(&gap(b.at)))?;
    let mut pads = copper.pads.iter().enumerate();
    let mut others = copper.tracks.iter().enumerate();
    let held = gap(via.at) < SAME_LENGTH
        || pads.any(|(p, pad)| ours(p) && pad.has_layer(track.layer) && pad.contains(end))
        || others.any(|(t, other)| {
            t != at
                && other.layer == track.layer
                && ours(copper.track_base() + t)
                && nearest_on(&other.points, end).is_some_and(|(p, _)| p.distance(end) < 1e-3)
        });
    if held {
        return None;
    }
    // From its corners, or from its end by the shortest way there is.
    let ways = (0..points.len()).flat_map(|i| {
        let ways = style.ways(points[i], via.at).into_iter();
        ways.map(move |way| (i, way))
    });
    let mut ways: Vec<Vec<Pt>> = ways
        .filter(|(i, way)| {
            let back = *i > 0 && (points[*i] - points[i - 1]).dot(way[0] - points[*i]) < 0.0;
            let hit = router.in_the_way(start, track.layer, half, points[*i], way, via.at);
            !back && hit.is_none() && router.clear_of_edge(half, points[*i], way)
        })
        .map(|(i, way)| points[..=i].iter().copied().chain(way).collect())
        .collect();
    ways.sort_by(|a, b| path_length(a).total_cmp(&path_length(b)));
    ways.into_iter().next().map(|way| (way, via.at))
}

/// Whether either end of `route` now stops at a pad of its own net it passed
/// on its way, in place of going round it to a via or pad beyond, or goes
/// through it on the way there, as `change` says: its track among `tracks`,
/// and what the route says it goes to, changed. Whoever asks sees to it that
/// nothing comes apart.
fn by_its_pad(
    change: Change,
    router: &mut Router,
    route: &mut LaidRoute,
    tracks: &mut [Track],
) -> bool {
    let through = change == Change::Through;
    let mut changed = false;
    for at_end in [false, true] {
        let id = if at_end {
            route.tracks.last()
        } else {
            route.tracks.first()
        };
        let Some(track) = id.and_then(|id| tracks.iter_mut().find(|t| t.id == *id)) else {
            continue;
        };
        // From the far end, on to the one that may stop sooner.
        let mut points = track.points.clone();
        if !at_end {
            points.reverse();
        }
        let goes_to = if at_end { route.to } else { route.from };
        if points.last().is_none_or(|p| p.distance(goes_to) > 1e-6) {
            continue;
        }
        let Some((mut points, pad)) = into_a_pad(router, track, &points, (route.style, through))
        else {
            continue;
        };
        let site = &router.copper().pads[pad];
        let (at, on) = (
            site.center,
            pad_ref(router.copper(), site.center, site.layers),
        );
        match at_end {
            _ if through => {}
            true => (route.to, route.to_pad) = (at, on),
            false => (route.from, route.from_pad) = (at, on),
        }
        if !at_end {
            points.reverse();
        }
        track.points = points;
        router.shift(std::slice::from_ref(track), &[]);
        changed = true;
    }
    changed
}

/// `track`'s corners with fewer turns, in `style`, if it can have fewer.
fn with_fewer(router: &Router, track: &Track, style: Style) -> Option<Vec<Pt>> {
    let copper = router.copper();
    let at = copper.tracks.iter().position(|t| t.id == track.id)?;
    let start = router.start_of(copper.track_base() + at);
    let (half, end) = (track.width / 2.0, *track.points.last()?);
    let points = fewer_turns(track.points.clone(), style, |from, way| {
        router
            .in_the_way(start, track.layer, half, from, way, end)
            .is_none()
            && router.clear_of_edge(half, from, way)
    });
    (points != track.points).then_some(points)
}

/// Whether a board is no worse than one with `than` in any way it's scored:
/// a neater board is no better, so nothing may be.
fn nothing_worse(score: &BoardScore, than: &BoardScore) -> bool {
    score.broken <= than.broken
        && score.open <= than.open
        && score.length <= than.length + SAME_LENGTH
        && score.vias <= than.vias
        && score.bends <= than.bends
        && score.sharp <= than.sharp
        && score.shared <= than.shared
}

/// The board in `drawing` with its tracks laid more neatly and nothing else
/// done to it, to try [`super::neaten`] on a board already routed.
pub fn laid_neatly(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Drawing {
    let next = Whole::new(drawing, footprints).and_then(|whole| {
        let seen = whole.look(drawing);
        neatened(drawing, footprints, &seen.loose, &mut |next| {
            nothing_worse(&whole.look(next).score, &seen.score)
        })
    });
    next.unwrap_or_else(|| drawing.clone())
}

/// The board in `drawing` with its routes laid again in bundles and nothing
/// else done to it ([`super::neaten::bundle`]); `None` when none can be neater.
pub fn laid_in_bundles(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
) -> Option<Drawing> {
    let whole = Whole::new(drawing, footprints)?;
    bundled(drawing, footprints, &whole, &mut |_| true).map(|found| found.0)
}

impl Improved {
    /// This board with the copper it can do without and its needless turns
    /// gone and its tracks laid more neatly ([`super::neaten`]), from the
    /// routes the run on `given` could take up: what to show and keep. A run is carried on from the board as it was.
    pub fn tidy(
        &self,
        given: &Drawing,
        footprints: &HashMap<String, Footprint>,
        scope: Option<&Scope>,
        shorten: Option<&Shorten>,
    ) -> Improved {
        let mut out = self.clone();
        let scope = scope.filter(|_| shorten.is_none());
        let Some(mut whole) = Whole::scoped(given, footprints, scope) else {
            return out;
        };
        if let Some(only) = shorten.and_then(|s| s.only.as_ref()) {
            whole.keep_to(given, only);
        }
        let mut after = self.after;
        let mut no_worse = |next: &Drawing, strict: bool| {
            let score = whole.look(next).score;
            let ok = if strict {
                nothing_worse(&score, &after)
            } else {
                score.broken <= after.broken && score.open <= after.open
            };
            if ok {
                after = score;
            }
            ok
        };
        let less = without_spare(&self.drawing, &whole, &mut |next| no_worse(next, false));
        let now = less.as_ref().unwrap_or(&self.drawing);
        let may = whole.look(now).loose;
        let straight = tidied(FIRST, now, footprints, &may, &mut |next| {
            no_worse(next, false)
        });
        let now = straight.as_ref().unwrap_or(now);
        let neat = neatened(now, footprints, &may, &mut |next| no_worse(next, true));
        let now = neat.as_ref().unwrap_or(now);
        let through = tidied(LAST, now, footprints, &may, &mut |next| {
            no_worse(next, false)
        });
        let next = through.or(neat).or(straight).or(less);
        if let Some(next) = next {
            (out.drawing, out.after) = (next, after);
        }
        out
    }

    /// This board, tidied already ([`Self::tidy`]), with its routes laid again
    /// in bundles ([`super::neaten::bundle`]): those the run on `given` could
    /// take up. It may be a little longer for it. `None` when none can be
    /// neater, or `go_on`, which hears how much is done, says to stop.
    pub fn in_bundles(
        &self,
        given: &Drawing,
        footprints: &HashMap<String, Footprint>,
        scope: Option<&Scope>,
        go_on: &mut dyn FnMut(f32) -> bool,
    ) -> Option<Improved> {
        let whole = Whole::scoped(given, footprints, scope)?;
        let (drawing, after) = bundled(&self.drawing, footprints, &whole, go_on)?;
        Some(Improved {
            drawing,
            after,
            ..self.clone()
        })
    }

    /// Whether this board, no [`better`](Improved::better) than the one
    /// `given`, is worth having for its looks: nothing about it is worse, and
    /// its tracks are neater.
    pub fn only_neater(&self, given: &Drawing, footprints: &HashMap<String, Footprint>) -> bool {
        let neat = |drawing| neatness(&BoardCopper::new(drawing, footprints)).sum();
        !self.better()
            && nothing_worse(&self.after, &self.before)
            && neat(&self.drawing) < neat(given) - NEATER
    }
}

/// `suggestions` for the board in `drawing`, all of them found, with their
/// needless turns gone.
pub fn suggestions_with_fewer_turns(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    suggestions: Vec<Suggestion>,
) -> Vec<Suggestion> {
    let mut judge = Judge::new(drawing, footprints);
    let as_found = judge.score("", suggestions.clone());
    tidied_way(&mut judge, (drawing, footprints), &as_found, &suggestions).unwrap_or(suggestions)
}

/// `way` of routing the board `judge` judges, with its needless turns gone.
pub(in crate::jobs::suggest) fn way_with_fewer_turns(
    judge: &mut Judge,
    on: (&Drawing, &HashMap<String, Footprint>),
    way: &Candidate,
) -> Candidate {
    match tidied_way(judge, on, way, &way.suggestions) {
        Some(suggestions) => judge.score(&way.name, suggestions),
        None => way.clone(),
    }
}

/// `suggestions` with fewer turns, no worse than `than` by `judge`; `None`
/// when they have none to lose.
fn tidied_way(
    judge: &mut Judge,
    (drawing, footprints): (&Drawing, &HashMap<String, Footprint>),
    than: &Candidate,
    suggestions: &[Suggestion],
) -> Option<Vec<Suggestion>> {
    let mut laid = drawing.clone();
    lay(&mut laid, suggestions);
    let found = suggestions.iter().filter_map(|s| s.result.as_ref().ok());
    let own: HashSet<Uuid> = found.flat_map(|l| l.tracks.iter().map(|t| t.id)).collect();
    let may = {
        let copper = BoardCopper::new(&laid, footprints);
        let mut may = loose(&laid, &Netlist::new(&laid), &copper, board_of(&laid)?);
        may.retain(|id| own.contains(id));
        may
    };
    let all = [FIRST, LAST].concat();
    let next = tidied(&all, &laid, footprints, &may, &mut |next| {
        let now = judge.score("", from_board(next, suggestions));
        now.clashes <= than.clashes && now.open <= than.open && now.routed >= than.routed
    })?;
    Some(from_board(&next, suggestions))
}

/// `suggestions` with their tracks and records as they are on `drawing`.
fn from_board(drawing: &Drawing, suggestions: &[Suggestion]) -> Vec<Suggestion> {
    let mut out = suggestions.to_vec();
    let Some(board) = board_of(drawing) else {
        return out;
    };
    let tracks: HashMap<Uuid, &Track> = board.tracks.iter().map(|t| (t.id, t)).collect();
    let routes: HashMap<Uuid, _> = board.routes.iter().map(|r| (r.id, r)).collect();
    for laying in out.iter_mut().filter_map(|s| s.result.as_mut().ok()) {
        for track in &mut laying.tracks {
            if let Some(now) = tracks.get(&track.id) {
                *track = (*now).clone();
            }
        }
        for route in std::iter::once(&mut laying.route).chain(&mut laying.more) {
            if let Some(now) = routes.get(&route.id) {
                *route = (*now).clone();
            }
        }
    }
    out
}

/// The board in `drawing` with its needless turns gone from the routes that
/// aren't on the one in `before`: those a run has just laid.
pub(in crate::jobs::suggest) fn new_with_fewer_turns(
    before: &Drawing,
    drawing: Drawing,
    footprints: &HashMap<String, Footprint>,
) -> Drawing {
    let Some(whole) = Whole::new(before, footprints) else {
        return drawing;
    };
    let had: HashSet<Uuid> = board_of(before)
        .map(|b| b.tracks.iter().map(|t| t.id).collect())
        .unwrap_or_default();
    let seen = whole.look(&drawing);
    let mut may = seen.loose;
    may.retain(|id| !had.contains(id));
    let than = seen.score;
    tidied(
        &[FIRST, LAST].concat(),
        &drawing,
        footprints,
        &may,
        &mut |next| {
            let score = whole.look(next).score;
            score.broken <= than.broken && score.open <= than.open
        },
    )
    .unwrap_or(drawing)
}
