//! Copper a board can do without: a track the router laid between things
//! joined some other way (mostly by a pour, laid before there was one), or
//! that leads nowhere, and the vias that leaves going nowhere. Taken off what
//! a run hands over ([`Improved::tidy`](super::Improved::tidy)).
//!
//! What touches what is worked out once ([`BoardCopper::links`]), with the
//! pours filled. Then each track, the longest first, goes if nothing comes
//! apart without it: no pad, piece of a pour or track that has to stay. A
//! pour can fill otherwise once a track is gone, so the board is looked at
//! again with them off; where it's worse, with each half of them, down to one.
//!
//! Copper whose edges only just meet ([`MEET`]) isn't joined well enough for
//! the track between them to go, though it counts as joined elsewhere: the
//! least change to a coordinate can part it.
//!
//! Only tracks a move may take up go ([`Whole::look`]'s `loose`), so not those
//! drawn or changed by hand. A route that keeps some of its tracks is recorded
//! again as those, so it still follows its parts and can be routed again.

use std::collections::HashSet;

use uuid::Uuid;

use super::turns::LOOKS;
use super::whole::{board_of, length_of, Whole};
use crate::board::{Board, Track, Via};
use crate::board_copper::BoardCopper;
use crate::geometry::{segment_distance, Geometry, Pt};
use crate::laid::{fingerprint, lay_drawn, LaidRoute};
use crate::model::Drawing;
use crate::route::Router;
use crate::trim::stitching_vias;

/// How far two pieces of copper must overlap for a track that also joins
/// them to go, millimetres; for narrow copper, a quarter of its width.
const MEET: f64 = 0.05;

/// The board in `drawing` without its spare copper, where `ok` says it's no
/// worse. `None` when nothing went.
pub(super) fn without_spare(
    drawing: &Drawing,
    whole: &Whole,
    ok: &mut dyn FnMut(&Drawing) -> bool,
) -> Option<Drawing> {
    let (fills, copper) = whole.filled(drawing);
    let board = board_of(drawing)?;
    let (links, nodes) = copper.links(board, &fills);
    let mut touching = Touching::new(&copper, &links, nodes);
    touching.stitching = stitching_vias(board, &copper);
    let loose = whole.look(drawing).loose;
    let spare = touching.spare_tracks(&loose);

    let mut now: Option<Drawing> = None;
    let mut gone: HashSet<usize> = HashSet::new();
    let mut left = vec![spare];
    let mut looks = 0;
    while let Some(tracks) = left.pop() {
        let mut going = gone.clone();
        going.extend(&tracks);
        let vias = touching.lone_vias(&going, &loose, whole.unheld());
        going.extend(vias);
        if going.len() == gone.len() {
            continue;
        }
        if looks == LOOKS {
            break;
        }
        looks += 1;
        let next = without(drawing, whole, &touching.ids(&going))?;
        if ok(&next) {
            (now, gone) = (Some(next), going);
        } else if tracks.len() > 1 {
            let (a, b) = tracks.split_at(tracks.len() / 2);
            left.extend([b.to_vec(), a.to_vec()]);
        }
    }
    now
}

/// A board's copper as a graph: its items by their index in
/// [`BoardCopper::group`], then its pours' pieces.
struct Touching<'a> {
    copper: &'a BoardCopper,
    beside: Vec<Vec<usize>>,
    /// The pairs that overlap by less than [`MEET`], lower index first.
    barely: HashSet<(usize, usize)>,
    /// The vias in pours of one net on two layers, which stay: a pour only
    /// they reach isn't filled, so it isn't in the graph.
    stitching: HashSet<Uuid>,
}

impl<'a> Touching<'a> {
    fn new(copper: &'a BoardCopper, links: &[(usize, usize)], nodes: usize) -> Self {
        let mut beside = vec![Vec::new(); nodes];
        for &(a, b) in links {
            beside[a].push(b);
            beside[b].push(a);
        }
        for list in &mut beside {
            list.sort_unstable();
            list.dedup();
        }
        let mut out = Self {
            copper,
            beside,
            barely: HashSet::new(),
            stitching: HashSet::new(),
        };
        let pairs = links.iter().map(|&(a, b)| (a.min(b), a.max(b)));
        out.barely = pairs.filter(|&(a, b)| out.only_just(a, b)).collect();
        out
    }

    /// Whether `a` and `b`, which touch, overlap by less than [`MEET`]. Never
    /// so of two pads, which don't move, nor of a pour, which is filled again
    /// once a track is gone.
    fn only_just(&self, a: usize, b: usize) -> bool {
        let (a, b) = (a.min(b), a.max(b));
        let short = |gap: f64, reach: f64, width: f64| reach - gap < MEET.min(width / 4.0);
        let pad = self.copper.pads.get(a);
        let legs =
            |t: &Track| -> Vec<(Pt, Pt)> { t.points.windows(2).map(|w| (w[0], w[1])).collect() };
        let least = |gaps: &mut dyn Iterator<Item = f64>| gaps.fold(f64::INFINITY, f64::min);
        match (pad, self.track(a), self.track(b), self.via(b)) {
            (Some(pad), _, Some(t), _) => {
                let gap = least(&mut legs(t).iter().map(|l| pad.distance_to_segment(l.0, l.1)));
                short(gap, t.width / 2.0, t.width)
            }
            (Some(pad), _, _, Some(v)) => {
                let gap = pad.distance_to_segment(v.at, v.at);
                short(gap, v.diameter / 2.0, v.diameter)
            }
            (_, Some(s), Some(t), _) => {
                let (s_legs, t_legs) = (legs(s), legs(t));
                let pairs = s_legs
                    .iter()
                    .flat_map(|p| t_legs.iter().map(move |q| (p, q)));
                let gap = least(&mut pairs.map(|(p, q)| segment_distance(p.0, p.1, q.0, q.1)));
                short(gap, (s.width + t.width) / 2.0, s.width.min(t.width))
            }
            (_, Some(t), _, Some(v)) => {
                let legs = legs(t);
                let gaps = legs
                    .iter()
                    .map(|l| Geometry::distance_to_segment(v.at, l.0, l.1));
                let gap = gaps.fold(f64::INFINITY, f64::min);
                short(gap, (t.width + v.diameter) / 2.0, t.width.min(v.diameter))
            }
            _ => false,
        }
    }

    fn track(&self, node: usize) -> Option<&Track> {
        let at = node.checked_sub(self.copper.track_base())?;
        self.copper.tracks.get(at)
    }

    fn via_base(&self) -> usize {
        self.copper.track_base() + self.copper.tracks.len()
    }

    fn via(&self, node: usize) -> Option<&Via> {
        self.copper.vias.get(node.checked_sub(self.via_base())?)
    }

    fn ids(&self, nodes: &HashSet<usize>) -> HashSet<Uuid> {
        let id = |&n: &usize| {
            let track = self.track(n).map(|t| t.id);
            track.or_else(|| self.via(n).map(|v| v.id))
        };
        nodes.iter().filter_map(id).collect()
    }

    /// The tracks of `loose` that can all go with nothing coming apart, the
    /// longest first.
    fn spare_tracks(&self, loose: &HashSet<Uuid>) -> Vec<usize> {
        let base = self.copper.track_base();
        let tracks = self.copper.tracks.iter().enumerate();
        let mut may: Vec<(f64, usize)> = tracks
            .filter(|(_, t)| loose.contains(&t.id))
            .map(|(t, track)| (length_of(track), base + t))
            .collect();
        may.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut gone = HashSet::new();
        let mut out = Vec::new();
        for (_, t) in may {
            gone.insert(t);
            if self.holds(t, &gone, loose) {
                gone.remove(&t);
            } else {
                out.push(t);
            }
        }
        out
    }

    /// Whether track `t`, one of `gone`, holds together two things that
    /// have to stay joined: with it gone they'd be apart, or only just meet.
    fn holds(&self, t: usize, gone: &HashSet<usize>, loose: &HashSet<Uuid>) -> bool {
        let matters = |n: usize| {
            n < self.copper.track_base()
                || n >= self.copper.group.len()
                || self.track(n).is_some_and(|t| !loose.contains(&t.id))
        };
        // Whether what's reached from `start`, and not in `seen` yet, matters.
        let reaches = |start: usize, seen: &mut HashSet<usize>, by_a_touch: bool| {
            let mut found = false;
            let mut next = vec![start];
            while let Some(n) = next.pop() {
                found |= matters(n);
                for &m in &self.beside[n] {
                    let barely = self.barely.contains(&(n.min(m), n.max(m)));
                    if !gone.contains(&m) && (by_a_touch || !barely) && seen.insert(m) {
                        next.push(m);
                    }
                }
            }
            found
        };
        let mut seen: HashSet<usize> = HashSet::new();
        let mut parts = 0;
        let mut loose_ends = Vec::new();
        for &start in &self.beside[t] {
            if gone.contains(&start) || !seen.insert(start) {
                continue;
            }
            if reaches(start, &mut seen, false) {
                parts += 1;
            } else {
                loose_ends.push(start);
            }
        }
        // A side with nothing firmly on it may still be all that joins
        // something that only just meets it, other than the sides above.
        for start in loose_ends {
            parts += usize::from(reaches(start, &mut seen, true));
        }
        parts > 1
    }

    /// The vias that join nothing with `gone` off the board: those a track
    /// gone met, those of `loose`, and with `any` those that meet no pad or
    /// track at all. One given a net of its own was put there to stay.
    fn lone_vias(&self, gone: &HashSet<usize>, loose: &HashSet<Uuid>, any: bool) -> Vec<usize> {
        let base = self.via_base();
        let vias = self.copper.vias.iter().enumerate();
        vias.map(|(v, via)| (base + v, via))
            .filter(|(v, via)| {
                let beside = &self.beside[*v];
                let left = beside.iter().filter(|n| !gone.contains(n)).count();
                let ours = loose.contains(&via.id)
                    || beside.iter().any(|n| gone.contains(n))
                    || (any && beside.iter().all(|n| *n >= self.copper.group.len()));
                let stays = via.net.is_some() || self.stitching.contains(&via.id);
                !gone.contains(v) && !stays && left < 2 && ours
            })
            .map(|(v, _)| v)
            .collect()
    }
}

/// `drawing` with the tracks and vias `gone` off its board, and the routes
/// they were part of recorded as what's left of them.
fn without(drawing: &Drawing, whole: &Whole, gone: &HashSet<Uuid>) -> Option<Drawing> {
    let mut out = drawing.clone();
    let page = out.board_page_index()?;
    let board = out.pages[page].board.as_mut()?;
    board.tracks.retain(|t| !gone.contains(&t.id));
    board.vias.retain(|v| !gone.contains(&v.id));
    let lost = |r: &LaidRoute| r.tracks.iter().chain(&r.vias).any(|id| gone.contains(id));
    if board.routes.iter().any(lost) {
        let router = Router::new(&out, whole.footprints)?;
        let board = out.pages[page].board.as_mut()?;
        let routes = std::mem::take(&mut board.routes);
        for route in routes {
            if lost(&route) {
                let left = what_is_left(&router, board, &route);
                board.routes.extend(left);
            } else {
                board.routes.push(route);
            }
        }
    }
    Some(out)
}

/// `route`'s records now that some of its copper is off `board`: one for
/// each run of its legs still there.
fn what_is_left(router: &Router, board: &Board, route: &LaidRoute) -> Vec<LaidRoute> {
    let track = |id: &Uuid| board.tracks.iter().find(|t| t.id == *id);
    let via = |id: &Uuid| board.vias.iter().find(|v| v.id == *id);
    let legs = route.legs.len();
    if route.tracks.len() != legs || route.vias.len() + 1 != legs {
        // A leg with a narrow end, or all in a pad, doesn't pair with a
        // track: each track on its own.
        let tracks = route.tracks.iter().filter_map(track);
        return tracks
            .map(|t| {
                let start = router.start_at(t.points[0], t.layer);
                let how = (t.layer, route.style, t.width);
                lay_drawn(router, start, how, t.id, t.points.clone()).route
            })
            .collect();
    }
    let mut out = Vec::new();
    let mut first = 0;
    while first < legs {
        if track(&route.tracks[first]).is_none() {
            first += 1;
            continue;
        }
        let mut last = first;
        while last + 1 < legs
            && via(&route.vias[last]).is_some()
            && track(&route.tracks[last + 1]).is_some()
        {
            last += 1;
        }
        let tracks: Vec<&Track> = route.tracks[first..=last]
            .iter()
            .filter_map(track)
            .collect();
        let vias: Vec<&Via> = route.vias[first..last].iter().filter_map(via).collect();
        let start = tracks.first().and_then(|t| t.points.first());
        let end = tracks.last().and_then(|t| t.points.last());
        let (at_start, at_end) = (first == 0, last + 1 == legs);
        out.push(LaidRoute {
            id: Uuid::new_v4(),
            from: start.copied().filter(|_| !at_start).unwrap_or(route.from),
            from_pad: route.from_pad.filter(|_| at_start),
            to: end.copied().filter(|_| !at_end).unwrap_or(route.to),
            to_pad: route.to_pad.filter(|_| at_end),
            legs: route.legs[first..=last].to_vec(),
            tracks: route.tracks[first..=last].to_vec(),
            vias: route.vias[first..last].to_vec(),
            fingerprint: fingerprint(tracks, vias),
            ..route.clone()
        });
        first = last + 1;
    }
    out
}
