//! A track that runs close beside a pad of its own net and goes on past it:
//! the way into that pad in its place, or in and on through it
//! ([`into_a_pad`]). What a run hands over is tidied by it
//! (`suggest/improve/turns.rs`), and the rounded-corners finish does it to any
//! track still going round ([`crate::square_entry`]).

use crate::board::Track;
use crate::board_copper::PadSite;
use crate::clearance::Router;
use crate::geometry::{path_length, Pt};
use crate::track_style::Style;

/// How much longer a way counts as no longer, millimetres: rounding.
const SAME_LENGTH: f64 = 1e-3;

/// `points`, of `track`, turned into the first pad of its own net they run
/// close beside, where that's shorter than going on, and that pad; or with
/// `through`, on from its middle to where they went, where that's no longer.
pub(crate) fn into_a_pad(
    router: &Router,
    track: &Track,
    points: &[Pt],
    (style, through): (Style, bool),
) -> Option<(Vec<Pt>, usize)> {
    let copper = router.copper();
    let at = copper.tracks.iter().position(|t| t.id == track.id)?;
    let item = copper.track_base() + at;
    let (start, half) = (router.start_of(item), track.width / 2.0);
    let (first, last) = (points[0], *points.last()?);
    let whole = path_length(points);
    let close = half + router.pad_gap().max(track.width);
    let beside = |pad: &PadSite| {
        let mut legs = points.windows(2);
        legs.any(|w| pad.exact_distance_to_segment(w[0], w[1]) <= close)
    };
    let pads = copper.pads.iter().enumerate().filter(|(p, pad)| {
        copper.group[*p] == copper.group[item]
            && !pad.unplated
            && pad.has_layer(track.layer)
            && !pad.contains(first)
            && !pad.contains(last)
            && beside(pad)
    });
    let clear = |from: Pt, way: &[Pt], to: Pt| {
        let hit = router.in_the_way(start, track.layer, half, from, way, to);
        hit.is_none() && router.clear_of_edge(half, from, way)
    };
    let mut best: Option<(f64, Vec<Pt>, usize)> = None;
    let most = if through {
        whole + SAME_LENGTH
    } else {
        whole - track.width
    };
    for (p, pad) in pads {
        // On from its middle, the shortest way; they're all as long.
        let on = if through {
            let mut ways = style.ways(pad.center, last).into_iter();
            let Some(on) = ways.find(|way| clear(pad.center, way, last)) else {
                continue;
            };
            on
        } else {
            Vec::new()
        };
        for i in 0..points.len() - 1 {
            for way in style.ways(points[i], pad.center) {
                let mut next = points[..=i].to_vec();
                next.extend(way.iter().chain(&on));
                let length = path_length(&next);
                let least = best.as_ref().map_or(most, |b| b.0);
                // One that leaves little of it is by the pad it came from. No
                // turning back on itself where it leaves its old line.
                let back = i > 0 && (points[i] - points[i - 1]).dot(way[0] - points[i]) < 0.0;
                if length < least
                    && length > whole / 2.0
                    && !back
                    && clear(points[i], &way, pad.center)
                {
                    best = Some((length, next, p));
                }
            }
        }
    }
    best.map(|(_, points, pad)| (points, pad))
}
