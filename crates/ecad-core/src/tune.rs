//! Tuning a net's length (P8): meanders added to its tracks until it's as
//! long as it should be: the shorter net of a differential pair made as
//! long as its partner ([`tune_pair`]), or a net made up to its shortest
//! (`NetProps.min_length`, [`tune_net`]).
//!
//! A meander is a row of square bumps on a straight piece of track, off to
//! one side: up, along, down, along, each leg a track and a gap from the
//! next. A bump `height` high adds twice its height. The longest pieces
//! are tried first, either side, kept clear of the corners at their ends,
//! and lower bumps tried where tall ones would come too near other copper.

use std::collections::HashMap;

use uuid::Uuid;

use crate::board::Track;
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::{Router, Start};
use crate::rules::NetLimits;

/// The tallest bump, millimetres.
const TALLEST: f64 = 2.0;
/// Less than this left to add is near enough, millimetres.
const NEAR_ENOUGH: f64 = 0.01;

/// A track with meanders added: its new points, and how much longer it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuned {
    pub track: Uuid,
    pub points: Vec<Pt>,
    pub added: f64,
}

/// Meanders adding `add` millimetres to net `net`'s tracks on the board
/// `router` knows, kept `gap` from each other and the clearance from other
/// copper: each track changed, and how much was added in all (less than
/// `add` when there wasn't room).
pub fn tune(router: &Router, net: usize, add: f64, gap: f64) -> (Vec<Tuned>, f64) {
    let copper = router.copper();
    let base = copper.track_base();
    // The net's tracks, those with the longest straight piece first.
    let mut tracks: Vec<(usize, &Track)> = copper
        .tracks
        .iter()
        .enumerate()
        .filter(|(t, _)| copper.net_of_track(*t) == Some(net))
        .collect();
    let longest = |t: &Track| {
        t.segments()
            .iter()
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f64::max)
    };
    tracks.sort_by(|a, b| longest(b.1).total_cmp(&longest(a.1)));
    let mut left = add;
    let mut out = Vec::new();
    for (t, track) in tracks {
        if left < NEAR_ENOUGH {
            break;
        }
        let start = Start {
            group: Some(copper.group[base + t]),
            net: Some(net),
        };
        let mut points = track.points.clone();
        let added = lengthen(router, start, track, &mut points, left, gap);
        if added > 0.0 {
            left -= added;
            out.push(Tuned {
                track: track.id,
                points,
                added,
            });
        }
    }
    (out, add - left.max(0.0))
}

/// What tuning did: the net lengthened, by how much it was short, and the
/// tracks changed with how much they add.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    pub net: String,
    pub short_by: f64,
    pub tuned: Vec<Tuned>,
    pub added: f64,
}

/// How long each net is as made, its corners rounded if the board's are.
fn made_lengths(
    drawing: &Drawing,
    copper: &BoardCopper,
    limits: &NetLimits,
) -> HashMap<usize, (f64, Pt)> {
    let page = drawing.board_page_index();
    let board = page.and_then(|page| drawing.pages[page].board.as_ref());
    let finished = board.and_then(|board| crate::corners::for_board(board, copper, limits));
    crate::lengths::routed(finished.as_ref().map_or(copper, |f| &f.copper))
}

/// [`tune`], adding `add` to the net as it's made: a bump's rounded corners
/// make it shorter than its points say, so more is asked for until what's
/// lost is made up.
fn tune_made(
    drawing: &Drawing,
    router: &Router,
    net: usize,
    add: f64,
    gap: f64,
) -> (Vec<Tuned>, f64) {
    let length = |copper: &BoardCopper| {
        made_lengths(drawing, copper, router.limits())
            .get(&net)
            .map_or(0.0, |r| r.0)
    };
    let before = length(router.copper());
    let mut ask = add;
    let mut best = (Vec::new(), 0.0);
    for _ in 0..6 {
        let (tuned, _) = tune(router, net, ask, gap);
        let mut copper = router.copper().clone();
        for t in &tuned {
            if let Some(track) = copper.tracks.iter_mut().find(|track| track.id == t.track) {
                track.points = t.points.clone();
            }
        }
        let added = length(&copper) - before;
        // No more room, or over: what was found before is the nearest.
        if added <= best.1 + 1e-9 || added > add + NEAR_ENOUGH {
            break;
        }
        best = (tuned, added);
        if add - added < NEAR_ENOUGH {
            break;
        }
        ask += add - added;
    }
    best
}

/// Meanders making the shorter of the pair of nets `a` and `b` as long as
/// the other, on the board in `drawing`; `None` without a board, or when
/// they already match within [`crate::lengths::SKEW`].
pub fn tune_pair(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    (a, b): (usize, usize),
) -> Option<Tuning> {
    let router = Router::new(drawing, footprints)?;
    let routed = made_lengths(drawing, router.copper(), router.limits());
    let length = |n: usize| routed.get(&n).map_or(0.0, |r| r.0);
    let (short, long) = if length(a) < length(b) {
        (a, b)
    } else {
        (b, a)
    };
    let short_by = length(long) - length(short);
    if short_by <= crate::lengths::SKEW / 4.0 {
        return None;
    }
    let gap = router.limits().gap(Some(short));
    let (tuned, added) = tune_made(drawing, &router, short, short_by, gap);
    let names = Netlist::new(drawing);
    Some(Tuning {
        net: names
            .nets
            .get(short)
            .map(|n| n.name.clone())
            .unwrap_or_default(),
        short_by,
        tuned,
        added,
    })
}

/// Meanders making net `net` as long as its shortest, no longer than its
/// longest, on the board in `drawing`; `None` without a board, or when it
/// needs none.
pub fn tune_net(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    net: usize,
) -> Option<Tuning> {
    let router = Router::new(drawing, footprints)?;
    let names = Netlist::new(drawing);
    let name = names.nets.get(net)?.name.clone();
    let props = drawing.net_props(&name);
    let routed = made_lengths(drawing, router.copper(), router.limits())
        .get(&net)
        .map_or(0.0, |r| r.0);
    let room = props.length.map_or(f64::MAX, |l| l - routed);
    let short_by = props.min_length.map_or(0.0, |m| m - routed).min(room);
    if short_by <= NEAR_ENOUGH {
        return None;
    }
    let gap = router.limits().gap(Some(net));
    let (tuned, added) = tune_made(drawing, &router, net, short_by, gap);
    Some(Tuning {
        net: name,
        short_by,
        tuned,
        added,
    })
}

/// Give the board's tracks in `tuned` their new points. Returns whether
/// any changed.
pub fn apply(drawing: &mut Drawing, tuned: &[Tuned]) -> bool {
    let Some(page) = drawing.board_page_index() else {
        return false;
    };
    let Some(board) = drawing.pages[page].board.as_mut() else {
        return false;
    };
    let mut changed = false;
    for t in tuned {
        if let Some(track) = board.tracks.iter_mut().find(|track| track.id == t.track) {
            track.points = t.points.clone();
            changed = true;
        }
    }
    changed
}

/// Add up to `add` millimetres of bumps to `points` (track `track`'s),
/// piece by piece; how much it added.
fn lengthen(
    router: &Router,
    start: Start,
    track: &Track,
    points: &mut Vec<Pt>,
    add: f64,
    gap: f64,
) -> f64 {
    let pitch = track.width + gap;
    let mut left = add;
    // Each original piece once, longest first.
    let mut pieces: Vec<(Pt, Pt)> = track.segments();
    pieces.sort_by(|a, b| b.0.distance(b.1).total_cmp(&a.0.distance(a.1)));
    for (a, b) in pieces {
        if left < NEAR_ENOUGH {
            break;
        }
        let Some(at) = points.windows(2).position(|w| w[0] == a && w[1] == b) else {
            continue;
        };
        let Some((bumps, added)) = fit(router, start, track, (a, b), left, pitch) else {
            continue;
        };
        points.splice(at + 1..at + 1, bumps);
        left -= added;
    }
    add - left
}

/// The bumps for piece `a`–`b` adding up to `add`, clear of other copper:
/// their points (between `a` and `b`), and how much they add.
fn fit(
    router: &Router,
    start: Start,
    track: &Track,
    (a, b): (Pt, Pt),
    add: f64,
    pitch: f64,
) -> Option<(Vec<Pt>, f64)> {
    let length = a.distance(b);
    let along = (b - a).unit()?;
    // Clear of the corners at either end by two pitches.
    let room = length - 4.0 * pitch;
    let most = (room / (2.0 * pitch)).floor();
    if most < 1.0 {
        return None;
    }
    let most = most as usize;
    let half = track.width / 2.0;
    for height in [TALLEST, TALLEST / 2.0, TALLEST / 4.0, pitch] {
        // As few bumps as add it, no taller than `height`.
        let count = ((add / (2.0 * height)).ceil() as usize).clamp(1, most);
        let tall = (add / (2.0 * count as f64)).min(height);
        if tall < 0.05 {
            return None;
        }
        for side in [1.0, -1.0] {
            let out = Pt::new(-along.y, along.x) * (side * tall);
            // Centred on the piece.
            let first = a + along * ((length - 2.0 * pitch * count as f64) / 2.0);
            let bumps = bumps(first, along * pitch, out, count);
            let mut way = bumps.clone();
            way.push(b);
            if router
                .in_the_way(start, track.layer, half, a, &way, b)
                .is_none()
            {
                return Some((bumps, 2.0 * tall * count as f64));
            }
        }
    }
    None
}

/// `count` square bumps from `at`, each leg `step` along apart and `out`
/// high: up, along, down, along.
fn bumps(at: Pt, step: Pt, out: Pt, count: usize) -> Vec<Pt> {
    let mut points = Vec::with_capacity(count * 4);
    let mut p = at;
    for _ in 0..count {
        points.push(p);
        points.push(p + out);
        points.push(p + out + step);
        points.push(p + step);
        p += step * 2.0;
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{FabLimits, NetLimits};
    use crate::test_copper::{copper, pad, track};

    fn length(points: &[Pt]) -> f64 {
        points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// Net 0 from (0, 0) to (20, 0) by a straight track, with `others`
    /// pads of net 1.
    fn board(others: &[(f64, f64)]) -> Router {
        let mut pads = vec![pad("A", 0.0, 0.0, 0), pad("B", 20.0, 0.0, 0)];
        for (i, (x, y)) in others.iter().enumerate() {
            pads.push(pad(&format!("X{i}"), *x, *y, 1));
        }
        let mut c = copper(
            pads,
            vec![(track(&[(0.0, 0.0), (20.0, 0.0)]), Some(0))],
            Vec::new(),
        );
        c.group[1] = 0;
        Router::from_parts(
            c,
            NetLimits::uniform(0.2, FabLimits::default()),
            vec!["DP".into(), "GND".into()],
        )
    }

    #[test]
    fn meanders_add_just_what_was_asked() {
        let r = board(&[]);
        let (tuned, added) = tune(&r, 0, 3.0, 0.2);
        assert!((added - 3.0).abs() < 1e-9, "{added}");
        assert_eq!(tuned.len(), 1);
        let points = &tuned[0].points;
        assert!((length(points) - 23.0).abs() < 1e-9, "{}", length(points));
        // Still from pad to pad.
        assert_eq!(points[0], Pt::new(0.0, 0.0));
        assert_eq!(*points.last().unwrap(), Pt::new(20.0, 0.0));
        // Legs at least a track and a gap apart.
        let xs: Vec<f64> = points.iter().map(|p| p.x).collect();
        assert!(xs.windows(2).all(|w| w[1] >= w[0] - 1e-9));
    }

    #[test]
    fn meanders_go_the_side_with_room() {
        // Copper of another net just above the track's middle.
        let r = board(&[(8.0, 1.0), (10.0, 1.0), (12.0, 1.0)]);
        let (tuned, added) = tune(&r, 0, 2.0, 0.2);
        assert!((added - 2.0).abs() < 1e-9, "{added}");
        assert!(
            tuned[0].points.iter().all(|p| p.y <= 1e-9),
            "{:?}",
            tuned[0].points
        );
    }

    #[test]
    fn no_room_adds_nothing() {
        // Walled in above and below, close.
        let wall: Vec<(f64, f64)> = (0..21)
            .flat_map(|x| [(x as f64, 1.0), (x as f64, -1.0)])
            .collect();
        let r = board(&wall);
        let (tuned, added) = tune(&r, 0, 2.0, 0.2);
        assert!(tuned.is_empty() && added == 0.0);
    }
}
