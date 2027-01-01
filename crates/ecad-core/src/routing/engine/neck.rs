//! Narrow ends: a connection with no way at its net's width, because a pad
//! at either end is too tight for it (fine-pitch pins, a pad deep in a
//! part), laid narrow from that pad to the first place its full width fits,
//! and full width from there. Only where its net may
//! ([`crate::rules::NarrowEnds`]), and never narrow further than
//! `tuning.narrow.reach` from the pad. A hop so short that all of it is
//! that near a tight pad, with no room for the full width between (two pins
//! of one chip), is narrow all the way.
//!
//! It's one route: its record's tracks are the narrow piece at the start,
//! if any, then those at full width, then the narrow piece at the end, so
//! what takes a route up, lays it again or undoes it takes all of it.

use super::{route_along, thread_layers, Job, RouteEngine, Run, THREAD_SLACK};
use crate::band::{Piece, Style};
use crate::board::{Board, CopperLayer, Track, Via};
use crate::board_copper::layer_bit;
use crate::geometry::Pt;
use crate::laid::{fingerprint, lay, lay_points, pad_ref, Ends, LaidRoute, Laying};
use crate::request::{end_pads, Request, Setup, Why};
use crate::route::{Router, Start};
use crate::rules::NetLimits;
use crate::topo::{Map, Steer};
use crate::tuning;

/// How far apart the places looked at along a way are, millimetres.
const STEP: f64 = 0.05;

/// How much further than the first place its full width fits to turn to
/// full width, tried in turn, millimetres: the first can be a pocket.
const PAST: [f64; 3] = [0.0, 0.5, 1.5];

/// The room to spare where a track turns to full width, millimetres: right
/// on the limit, a search from there finds no way.
const SPARE: f64 = 0.02;

/// Which of the places to try at each end, in turn. An end whose full width
/// fits at its pad stays at the pad in the first three; in the last two it
/// may be narrow too (a big pad with only a tight way out).
const TRIES: [(usize, bool); 5] = [(0, true), (1, true), (2, true), (1, false), (2, false)];

/// How much a narrow piece is widened at a time, millimetres.
const WIDER: f64 = 0.05;

/// The narrowest net `net`'s tracks may be at a tight pad, if they may be
/// narrower than `width`.
pub(crate) fn narrowest(limits: &NetLimits, net: usize, width: f64) -> Option<f64> {
    let least = limits.narrow_ends(Some(net))?.width;
    (tuning::current().narrow.reach > 0.0 && least < width - 1e-6).then_some(least)
}

/// Whether a connection of net `net` with no way at the net's width may
/// have one with narrow ends.
pub(crate) fn may_narrow(limits: &NetLimits, net: usize) -> bool {
    let width = limits.width(Some(net));
    width.is_some_and(|width| narrowest(limits, net, width).is_some())
}

/// Whether `route`, its copper on `board`, has a narrow end.
pub(crate) fn has_narrow_end(route: &LaidRoute, board: &Board) -> bool {
    let tracks = board.tracks.iter();
    let ends = [route.tracks.first(), route.tracks.last()];
    tracks
        .filter(|t| ends.contains(&Some(&t.id)))
        .any(|t| t.width < route.width - 1e-6)
}

/// Whether a track `half` either side fits at `p`, with a little to spare.
fn fits_at(router: &Router, start: Start, (layer, half): (CopperLayer, f64), p: Pt) -> bool {
    let half = half + SPARE;
    router.in_the_way(start, layer, half, p, &[p], p).is_none()
        && router.clear_of_edge(half, p, &[p])
}

/// `tracks`, a way at a narrow width with every bit of it within reach of
/// an end where `full` doesn't fit, each as wide as fits up to less than
/// that; `None` when it's longer, as it is with room at both its pads.
fn narrow_all_the_way(
    router: &Router,
    start: Start,
    full: f64,
    mut tracks: Vec<Track>,
) -> Option<Vec<Track>> {
    let long = |t: &Track| -> f64 { t.points.windows(2).map(|w| w[0].distance(w[1])).sum() };
    let (first, last) = (tracks.first()?, tracks.last()?);
    let ends = [
        (first.layer, *first.points.first()?),
        (last.layer, *last.points.last()?),
    ];
    let tight = ends
        .into_iter()
        .filter(|&(layer, p)| !fits_at(router, start, (layer, full / 2.0), p))
        .count();
    let reach = tuning::current().narrow.reach * tight as f64;
    if tracks.iter().map(long).sum::<f64>() > reach {
        return None;
    }
    for track in &mut tracks {
        let (&from, rest) = track.points.split_first()?;
        let to = *rest.last()?;
        while track.width + WIDER < full - 1e-6 {
            let half = (track.width + WIDER) / 2.0;
            let clash = router.in_the_way(start, track.layer, half, from, rest, to);
            if clash.is_some() || !router.clear_of_edge(half, from, rest) {
                break;
            }
            track.width += WIDER;
        }
    }
    Some(tracks)
}

/// The start of `line` up to each place, from the first where a track
/// `half` either side fits, to turn to full width at: in the order to try
/// them. Its first point alone when it fits there.
fn starts(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    line: &[Pt],
) -> Vec<Vec<Pt>> {
    let reach = tuning::current().narrow.reach;
    let fits = |p: Pt| fits_at(router, start, (layer, half), p);
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let mut before: Vec<Pt> = line.first().copied().into_iter().collect();
    let (mut gone, mut first) = (0.0, None);
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        let n = (long / STEP).ceil().max(1.0) as usize;
        for i in 0..=n {
            let along = i as f64 / n as f64;
            let at = gone + long * along;
            if at > reach || out.len() == PAST.len() {
                return out;
            }
            let p = w[0] + (w[1] - w[0]) * along;
            let next = first.map_or(0.0, |first: f64| first + PAST[out.len()] - 1e-9);
            if at >= next && fits(p) {
                first.get_or_insert(at);
                let mut piece = before.clone();
                if piece.last().is_some_and(|q| q.distance(p) > 1e-9) {
                    piece.push(p);
                }
                out.push(piece);
            }
        }
        gone += long;
        before.push(w[1]);
    }
    out
}

/// The narrow piece from a pad along `line`, as wide as fits from `least`
/// up to less than `full`. `None` for a line with no length: the full
/// width fits at the pad.
fn narrow_piece(
    job: &Job,
    start: Start,
    (layer, style): (CopperLayer, Style),
    (least, full): (f64, f64),
    line: &[Pt],
) -> Option<Laying> {
    let (&from, rest) = line.split_first()?;
    let &to = rest.last()?;
    let router = job.router;
    let fits = |width: f64| {
        let half = width / 2.0;
        let clash = router.in_the_way(start, layer, half, from, rest, to);
        clash.is_none() && router.clear_of_edge(half, from, rest)
    };
    let mut width = least;
    while width + WIDER < full - 1e-6 && fits(width + WIDER) {
        width += WIDER;
    }
    let ends = Ends {
        from,
        from_pad: pad_ref(router.copper(), from, layer_bit(layer)),
        to,
        to_pad: None,
    };
    let line = line.to_vec();
    Some(lay_points(router, start, (layer, style, width), ends, line))
}

/// One route from `main`, at full width, and the narrow pieces from its
/// pads out to where it starts and ends.
fn join(main: Laying, head: Option<Laying>, tail: Option<Laying>) -> Laying {
    let Laying {
        mut tracks,
        vias,
        mut route,
        ..
    } = main;
    if let Some(head) = head {
        route.from = head.route.from;
        route.from_pad = head.route.from_pad;
        if let (Some(leg), Some(own)) = (route.legs.first_mut(), head.route.legs.first()) {
            leg.wraps.splice(0..0, own.wraps.iter().copied());
        }
        tracks.splice(0..0, head.tracks);
    }
    if let Some(tail) = tail {
        route.to = tail.route.from;
        route.to_pad = tail.route.from_pad;
        if let (Some(leg), Some(own)) = (route.legs.last_mut(), tail.route.legs.first()) {
            leg.wraps.extend(own.wraps.iter().rev().copied());
        }
        // Laid from the pad out; the route runs the other way.
        tracks.extend(tail.tracks.into_iter().map(|mut track| {
            track.points.reverse();
            track
        }));
    }
    route.tracks = tracks.iter().map(|t| t.id).collect();
    route.fingerprint = fingerprint(&tracks, &vias);
    Laying {
        tracks,
        vias,
        route,
        more: Vec::new(),
        shoved: Default::default(),
    }
}

/// `track`'s corners from `end`, one of its ends.
fn out_from(track: &Track, end: Pt) -> Option<Vec<Pt>> {
    let mut points = track.points.clone();
    if points.first()?.distance(end) > 1e-6 {
        points.reverse();
    }
    (points.first()?.distance(end) <= 1e-6).then_some(points)
}

/// The connection `request` asks for with narrow ends, by `engine`, for
/// one with no way at its net's width; `None` if its net may not have
/// them, it was asked for at another width, or that doesn't help.
///
/// A narrow way is found first. The full width then starts and ends at
/// places on it, and finds its own way between them; where it can't, a way
/// near enough its pads stays narrow ([`narrow_all_the_way`]).
pub(super) fn with_narrow_ends(
    job: &Job,
    engine: &dyn RouteEngine,
    request: Request,
    steer: Steer<'_>,
) -> Option<Laying> {
    let router = job.router;
    let (Some(a), Some(b)) = end_pads(router.copper(), request.from, request.to) else {
        return None;
    };
    let net = router.copper().pads[a].net?;
    let full = router.limits().width(Some(net))?;
    if request.width.is_some_and(|w| (w - full).abs() > 1e-6) {
        return None;
    }
    let floor = narrowest(router.limits(), net, full)?;
    // The board's own width first, where the net's is wider, then the least.
    let usual = Some(job.setup.track_width).filter(|w| *w > floor + 1e-6 && *w < full - 1e-6);
    let style = (job.style_of)(net);
    usual.into_iter().chain([floor]).find_map(|narrow| {
        let thin = Request {
            width: Some(narrow),
            ..request
        };
        let way = engine.route(job, thin, steer).ok()?;
        let (first, last) = (way.tracks.first()?, way.tracks.last()?);
        let start = router.start_at(way.route.from, first.layer);
        let heads = out_from(first, way.route.from)?;
        let heads = starts(router, start, (first.layer, full / 2.0), &heads);
        let tails = out_from(last, way.route.to)?;
        let tails = starts(router, start, (last.layer, full / 2.0), &tails);
        let at_pad = |lines: &[Vec<Pt>]| lines.first().is_some_and(|line| line.len() == 1);
        let stays = at_pad(&heads) || at_pad(&tails);
        let most = heads.len().max(tails.len());
        let tries = TRIES
            .into_iter()
            .filter(|&(k, stay)| k < most && (stay || stays));
        let wide_between = tries.into_iter().find_map(|(k, stay)| {
            let piece = |lines: &[Vec<Pt>], layer: CopperLayer| {
                let k = if stay && at_pad(lines) { 0 } else { k };
                let line = lines.get(k).or(lines.last())?;
                Some(narrow_piece(
                    job,
                    start,
                    (layer, style),
                    (narrow, full),
                    line,
                ))
            };
            let (head, tail) = (piece(&heads, first.layer)?, piece(&tails, last.layer)?);
            if head.is_none() && tail.is_none() {
                return None;
            }
            // The full width starts and ends on the narrow pieces, so they
            // have to be on the board it's found on.
            let mut with = router.clone();
            let mut main = Request {
                width: Some(full),
                ..request
            };
            if let Some(head) = &head {
                with.add(&head.tracks, &head.vias, a);
                main.from = head.route.to;
                main.from_layers = Some(layer_bit(first.layer));
            }
            if let Some(tail) = &tail {
                with.add(&tail.tracks, &tail.vias, b);
                main.to = tail.route.to;
                main.to_layers = Some(layer_bit(last.layer));
            }
            with.refile();
            if main.from.distance(main.to) < 1e-6 {
                return None;
            }
            let job = Job {
                router: &with,
                ..*job
            };
            let main = engine.route(&job, main, steer).ok()?;
            Some(join(main, head, tail))
        });
        wide_between.or_else(|| {
            let mut way = way;
            way.tracks = narrow_all_the_way(router, start, full, way.tracks)?;
            way.route.width = full;
            way.route.fingerprint = fingerprint(&way.tracks, &way.vias);
            Some(way)
        })
    })
}

/// `route`, which has narrow ends, laid again the same way round: `pieces`
/// is its way at its narrow width, pad to pad, on the board as it is now.
/// `None` if its full width doesn't fit along that, and it's too long to
/// be narrow all the way.
pub(crate) fn along_again(
    (router, setup): (&Router, &Setup),
    start: Start,
    route: &LaidRoute,
    pieces: &[Piece],
) -> Option<Laying> {
    let net = start.net?;
    let least = narrowest(router.limits(), net, route.width)?;
    let style_of = |_: usize| route.style;
    let job = Job {
        router,
        setup,
        style_of: &style_of,
    };
    let half = route.width / 2.0;
    let runs: Vec<Run> = pieces
        .iter()
        .map(|piece| Run {
            layer: piece.layer,
            line: piece.points.clone(),
        })
        .collect();
    let copper = router.copper();
    let vias: Option<Vec<Via>> = route
        .vias
        .iter()
        .map(|id| copper.vias.iter().find(|v| v.id == *id).cloned())
        .collect();
    let vias = vias?;
    let map = Map::when_needed(start, half, setup.via.0, &setup.outline, &setup.stack);
    // The narrow start of a run, cut off it at the `k`th place to try.
    let cut = |run: &mut Run, k: usize| -> Option<Option<Laying>> {
        let mut lines = starts(router, start, (run.layer, half), &run.line);
        let k = if lines.first()?.len() == 1 { 0 } else { k };
        let line = lines.swap_remove(k.min(lines.len() - 1));
        let on = (run.layer, route.style);
        let piece = narrow_piece(&job, start, on, (least, route.width), &line);
        let mut rest = vec![*line.last()?];
        rest.extend(run.line.iter().skip(line.len().saturating_sub(1).max(1)));
        rest.dedup_by(|a, b| a.distance(*b) < 1e-9);
        run.line = rest;
        (run.line.len() >= 2).then_some(piece)
    };
    let wide_between = (0..PAST.len()).find_map(|k| {
        let mut runs = runs.clone();
        let head = cut(runs.first_mut()?, k)?;
        let last = runs.last_mut()?;
        last.line.reverse();
        let tail = cut(last, k)?;
        last.line.reverse();
        let ends = Ends {
            from: *runs.first()?.line.first()?,
            from_pad: head.is_none().then_some(route.from_pad).flatten(),
            to: *runs.last()?.line.last()?,
            to_pad: tail.is_none().then_some(route.to_pad).flatten(),
        };
        let plan = thread_layers(&job, &map, &runs, THREAD_SLACK).ok()?;
        let wide = (route.style, route.width);
        let mut main = lay(router, &map, &plan, wide, ends, setup.via);
        // Its vias stay as they are: other routes may bend round them.
        if main.vias.len() != vias.len() {
            return None;
        }
        if !main.tracks.iter().all(|t| route.style.allows(&t.points)) {
            return None;
        }
        main.route.vias = route.vias.clone();
        main.vias = vias.clone();
        let mut laying = join(main, head, tail);
        laying.vias.clear();
        Some(laying)
    });
    wide_between.or_else(|| {
        let tracks = pieces
            .iter()
            .filter(|piece| piece.points.len() >= 2)
            .map(|piece| Track::new(piece.layer, least, piece.points.clone()))
            .collect();
        let tracks = narrow_all_the_way(router, start, route.width, tracks)?;
        let mut route = route.clone();
        route.from = *tracks.first()?.points.first()?;
        route.to = *tracks.last()?.points.last()?;
        route.tracks = tracks.iter().map(|t| t.id).collect();
        route.fingerprint = fingerprint(&tracks, &vias);
        Some(Laying {
            tracks,
            vias: Vec::new(),
            route,
            more: Vec::new(),
            shoved: Default::default(),
        })
    })
}

/// `route` found afresh between its pads, at `from` and `to` now, with
/// narrow ends if it needs them and its net may have them.
pub(crate) fn afresh(
    (router, setup): (&Router, &Setup),
    route: &LaidRoute,
    from: Pt,
    to: Pt,
) -> Result<Laying, Why> {
    let on = |leg: Option<&crate::laid::LaidLeg>| leg.map(|leg| layer_bit(leg.layer));
    let request = Request {
        from,
        from_layers: on(route.legs.first()),
        to,
        to_layers: on(route.legs.last()),
        width: Some(route.width),
    };
    route_along(router, setup, |_| route.style, request, Steer::default())
}

/// The lines of `route`'s `tracks` (in its order), one for each leg that
/// has any, a narrow end one line with the full width it runs into.
pub(crate) fn leg_lines(route: &LaidRoute, tracks: &[&Track]) -> Vec<(CopperLayer, Vec<Pt>)> {
    let mut out: Vec<(CopperLayer, Vec<Pt>)> = Vec::new();
    let mut before: Option<&Track> = None;
    for &track in tracks {
        let narrow = |t: &Track| t.width < route.width - 1e-6;
        let runs_on = before.is_some_and(|b| {
            b.layer == track.layer
                && (narrow(b) || narrow(track))
                && b.points
                    .last()
                    .zip(track.points.first())
                    .is_some_and(|(p, q)| p.distance(*q) < 1e-6)
        });
        match out.last_mut().filter(|_| runs_on) {
            // Where they meet is no bend.
            Some((_, line)) => {
                line.pop();
                line.extend(track.points.iter().skip(1));
            }
            None => out.push((track.layer, track.points.clone())),
        }
        before = Some(track);
    }
    out
}
