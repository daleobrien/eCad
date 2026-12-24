//! Laying a route: its plan banded into tracks and vias, with the record
//! of the obstacles it wraps.

use uuid::Uuid;

use super::{fingerprint, Anchor, LaidLeg, LaidRoute, PadRef, Wrap};
use crate::band::{finish, pull, Style};
use crate::board::{CopperLayer, Track, Via};
use crate::board_copper::{layer_bit, BoardCopper};
use crate::copper_index::Item;
use crate::engine::neck::leg_lines;
use crate::geometry::{Pt, Rect};
use crate::request::pads_at;
use crate::route::{Router, Start};
use crate::shove::Shoved;
use crate::topo::{Leg, Map, Plan};

/// How near a bend must be to the room an obstacle needs to count as
/// wrapping it, millimetres.
const ON_ROOM: f64 = 0.05;

/// Where a route starts and ends, and the pads there, if any.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Ends {
    pub from: Pt,
    pub from_pad: Option<PadRef>,
    pub to: Pt,
    pub to_pad: Option<PadRef>,
}

/// What laying a route adds to the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Laying {
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub route: LaidRoute,
    /// Routes beyond the first: a connection made through a pour can lay
    /// a short stub at each end.
    pub more: Vec<LaidRoute>,
    /// Other nets' copper laying it pushes aside (R16b): put first, with
    /// it. Empty for a route that found its way without pushing.
    pub shoved: Shoved,
}

impl Laying {
    /// Its routes' records, to keep on the board: the first unless it
    /// has no copper (a connection made by a via in a pad alone), then the
    /// rest.
    pub fn records(&self) -> impl Iterator<Item = &LaidRoute> {
        let first = (!self.route.tracks.is_empty()).then_some(&self.route);
        first.into_iter().chain(&self.more)
    }

    /// Add `part`, another piece of the same connection.
    pub(crate) fn join(&mut self, part: Laying) {
        self.more.extend(part.records().cloned());
        self.tracks.extend(part.tracks);
        self.vias.extend(part.vias);
    }

    /// How long its tracks are in all, millimetres.
    pub fn length(&self) -> f64 {
        self.tracks
            .iter()
            .flat_map(|t| t.points.windows(2))
            .map(|w| w[0].distance(w[1]))
            .sum()
    }
}

/// `points` laid as one track on `layer`, `width` wide in `style`, from
/// `ends.from` to `ends.to`, with the record to re-flow it by: each
/// inner corner's wrap as [`lay`] finds them. For copper placed rather
/// than found: a bus's lanes.
pub fn lay_points(
    router: &Router,
    start: Start,
    (layer, style, width): (CopperLayer, Style, f64),
    ends: Ends,
    points: Vec<Pt>,
) -> Laying {
    let inner = points.get(1..points.len().saturating_sub(1)).unwrap_or(&[]);
    let wraps = inner
        .iter()
        .map(|&q| {
            let (around, centre) = anchor_at(router, start, (layer, width / 2.0), q);
            Wrap {
                around,
                offset: q - centre,
            }
        })
        .collect();
    let tracks = vec![Track::new(layer, width, points)];
    let route = LaidRoute {
        id: Uuid::new_v4(),
        style,
        width,
        from: ends.from,
        from_pad: ends.from_pad,
        to: ends.to,
        to_pad: ends.to_pad,
        legs: vec![LaidLeg { layer, wraps }],
        tracks: tracks.iter().map(|t| t.id).collect(),
        vias: Vec::new(),
        fingerprint: fingerprint(&tracks, &[]),
        extra: Default::default(),
    };
    Laying {
        tracks,
        vias: Vec::new(),
        route,
        more: Vec::new(),
        shoved: Shoved::default(),
    }
}

/// The pad centred at `at` on any of `layers` (a bitmask), as a reference
/// that moves with its footprint.
pub(crate) fn pad_ref(copper: &BoardCopper, at: Pt, layers: u32) -> Option<PadRef> {
    pads_at(copper, at)
        .find(|&i| copper.pads[i].layers & layers != 0)
        .map(|i| PadRef {
            placement: copper.pads[i].placement,
            pad: copper.pads[i].index,
        })
}

/// A track drawn with the Route tool, `points` on `layer`, `width` wide
/// in `style`, from `start`'s copper, as a laid route: [`lay_points`] with
/// its ends' pads where it starts or ends on one (so it moves with them),
/// its track given `id`. An end that isn't a pad's centre (a corner on
/// another track, a via, the open) is kept as the point.
pub fn lay_drawn(
    router: &Router,
    start: Start,
    (layer, style, width): (CopperLayer, Style, f64),
    id: Uuid,
    points: Vec<Pt>,
) -> Laying {
    let copper = router.copper();
    let bit = layer_bit(layer);
    let from = points.first().copied().unwrap_or(Pt::ORIGIN);
    let to = points.last().copied().unwrap_or(from);
    let ends = Ends {
        from,
        from_pad: pad_ref(copper, from, bit),
        to,
        to_pad: pad_ref(copper, to, bit),
    };
    let mut laying = lay_points(router, start, (layer, style, width), ends, points);
    // The fingerprint doesn't depend on ids, so setting one keeps it.
    for track in &mut laying.tracks {
        track.id = id;
    }
    laying.route.tracks = vec![id];
    laying
}

/// `route` recorded again for its copper `tracks` and `vias` as they are
/// now (pushed aside by a shove), round the copper `router` knows: the
/// same id, style, width and ends, each leg's wraps found again from its
/// track's inner corners as [`lay`] finds them, and the fingerprint of the
/// new copper. Legs and tracks pair up in order: each leg takes the next
/// of the route's tracks on its layer (with a narrow end it runs into); a
/// leg with none (all in a pad)
/// keeps no wraps.
pub fn record_again(
    router: &Router,
    route: &LaidRoute,
    tracks: &[Track],
    vias: &[Via],
) -> LaidRoute {
    // The route's copper in its own order, as it is now.
    let tracks: Vec<&Track> = route
        .tracks
        .iter()
        .filter_map(|id| tracks.iter().find(|t| t.id == *id))
        .collect();
    let vias: Vec<&Via> = route
        .vias
        .iter()
        .filter_map(|id| vias.iter().find(|v| v.id == *id))
        .collect();
    let copper = router.copper();
    let start = tracks
        .first()
        .and_then(|first| copper.tracks.iter().position(|t| t.id == first.id))
        .map(|t| router.start_of(copper.track_base() + t))
        .unwrap_or_else(|| {
            let layer = route.legs.first().map_or(CopperLayer::Top, |l| l.layer);
            router.start_at(route.from, layer)
        });
    let lines = leg_lines(route, &tracks);
    let mut next = 0;
    let legs = route
        .legs
        .iter()
        .map(|leg| {
            let line = lines[next.min(lines.len())..]
                .iter()
                .position(|(layer, _)| *layer == leg.layer)
                .map(|i| next + i);
            let Some(t) = line else {
                return LaidLeg {
                    layer: leg.layer,
                    wraps: Vec::new(),
                };
            };
            next = t + 1;
            let points = &lines[t].1;
            let inner = points.get(1..points.len().saturating_sub(1)).unwrap_or(&[]);
            let wraps = inner
                .iter()
                .map(|&q| {
                    let (around, centre) =
                        anchor_at(router, start, (leg.layer, route.width / 2.0), q);
                    Wrap {
                        around,
                        offset: q - centre,
                    }
                })
                .collect();
            LaidLeg {
                layer: leg.layer,
                wraps,
            }
        })
        .collect();
    LaidRoute {
        legs,
        fingerprint: fingerprint(tracks, vias),
        ..route.clone()
    }
}

/// `plan` (found on `map`) laid as tracks `width` wide in `style`, with
/// vias `via` (diameter, drill), and the record to re-flow it by.
pub fn lay(
    router: &Router,
    map: &Map,
    plan: &Plan,
    (style, width): (Style, f64),
    ends: Ends,
    via: (f64, f64),
) -> Laying {
    let start = map.start();
    let half = map.half();
    let plan = &vias_to_pads(router, map, plan, &ends, via.0);
    let mut tracks = Vec::new();
    let mut legs = Vec::new();
    for leg in &plan.legs {
        let tight = pull(leg);
        let inner = tight.get(1..tight.len().saturating_sub(1)).unwrap_or(&[]);
        let wraps = inner
            .iter()
            .map(|&q| {
                let (around, centre) = anchor_at(router, start, (leg.layer, half), q);
                Wrap {
                    around,
                    offset: q - centre,
                }
            })
            .collect();
        legs.push(LaidLeg {
            layer: leg.layer,
            wraps,
        });
        let (points, _) = finish(router, start, (leg.layer, half), tight, style);
        // A leg that's all in a pad (to a via in its middle) has no track.
        let long = points.windows(2).any(|w| w[0].distance(w[1]) > 1e-6);
        if points.len() >= 2 && long {
            tracks.push(Track::new(leg.layer, width, points));
        }
    }
    let vias: Vec<Via> = plan
        .vias()
        .into_iter()
        .map(|at| Via {
            id: Uuid::new_v4(),
            at,
            diameter: via.0,
            drill: via.1,
            span: None,
            net: None,
        })
        .collect();
    let route = LaidRoute {
        id: Uuid::new_v4(),
        style,
        width,
        from: ends.from,
        from_pad: ends.from_pad,
        to: ends.to,
        to_pad: ends.to_pad,
        legs,
        tracks: tracks.iter().map(|t| t.id).collect(),
        vias: vias.iter().map(|v| v.id).collect(),
        fingerprint: fingerprint(&tracks, &vias),
        extra: Default::default(),
    };
    Laying {
        tracks,
        vias,
        route,
        more: Vec::new(),
        shoved: Shoved::default(),
    }
}

/// `plan` with a via that lands on the pad at either end (`ends`) moved to
/// the pad's middle, where it fits and the leg on its other layer still has
/// a clear way from there: the search puts a via in the middle of
/// a triangle of free space, which near a pad can be anywhere on it, with
/// a stub of track from the pad's middle out to it. A via on a one-sided
/// pad, `via` across, goes in its middle with no track.
fn vias_to_pads(router: &Router, map: &Map, plan: &Plan, ends: &Ends, via: f64) -> Plan {
    let mut plan = plan.clone();
    let n = plan.legs.len();
    if n < 2 {
        return plan;
    }
    let pad_of = |pad: Option<PadRef>| {
        let pad = pad?;
        router
            .copper()
            .pads
            .iter()
            .find(|p| p.placement == pad.placement && p.index == pad.pad)
    };
    // Where a via between legs `i` and `i + 1` would go instead, if it's
    // on `pad` (on leg `on`'s layer).
    let snap = |plan: &Plan, i: usize, on: usize, pad: Option<&crate::board_copper::PadSite>| {
        let pad = pad?;
        let at = plan.legs[i].to;
        let one_sided = pad.drill.is_none() && !pad.unplated;
        let touches = pad.distance_to_segment(at, at) < via / 2.0;
        let mid = pad.center;
        (one_sided
            && pad.has_layer(plan.legs[on].layer)
            && touches
            && at.distance(mid) > 1e-6
            && map.via_fits(router, mid))
        .then_some(mid)
    };
    // The leg on the via's far side starts (or ends) somewhere it wasn't
    // found from: its way there must still be clear, as other copper can
    // run between the two spots.
    let clear = |leg: &Leg| {
        let tight = pull(leg);
        let half = map.half();
        router
            .in_the_way(map.start(), leg.layer, half, leg.from, &tight, leg.to)
            .is_none()
            && router.clear_of_edge(half, leg.from, &tight)
    };
    if let Some(mid) = snap(&plan, 0, 0, pad_of(ends.from_pad)) {
        let mut next = plan.legs[1].clone();
        next.from = mid;
        if clear(&next) {
            plan.legs[1] = next;
            let first = &mut plan.legs[0];
            first.to = mid;
            first.from = mid;
            first.portals.clear();
        }
    }
    if let Some(mid) = snap(&plan, n - 2, n - 1, pad_of(ends.to_pad)) {
        let mut before = plan.legs[n - 2].clone();
        before.to = mid;
        if clear(&before) {
            plan.legs[n - 2] = before;
            let last = &mut plan.legs[n - 1];
            last.from = mid;
            last.to = mid;
            last.portals.clear();
        }
    }
    plan
}

/// The obstacle a bend at `q` on `layer` wraps (the other net's copper
/// whose room, for a track `half` either side, it's on), and the point it's
/// measured from; or the board, for a bend round nothing that moves.
pub(super) fn anchor_at(
    router: &Router,
    start: Start,
    (layer, half): (CopperLayer, f64),
    q: Pt,
) -> (Anchor, Pt) {
    let index = router.index();
    let copper = router.copper();
    let reach = router.limits().widest_gap() + half + 1.0;
    let nearest = index
        .near(layer_bit(layer), Rect::from_corners(q, q).inset(reach))
        .into_iter()
        .map(|s| &index.shapes[s])
        .filter(|shape| !start.owns(shape))
        .map(|shape| {
            let room = router.needs(start, shape) + half;
            ((shape.distance_to_segment(q, q) - room).abs(), shape)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match nearest {
        Some((off, shape)) if off < ON_ROOM => match shape.item {
            Item::Pad(p) => {
                let pad = &copper.pads[p];
                let anchor = Anchor::Pad {
                    placement: pad.placement,
                    pad: pad.index,
                };
                (anchor, pad.center)
            }
            Item::Via(v) => {
                let via = &copper.vias[v];
                (Anchor::Via { id: via.id }, via.at)
            }
            Item::Track { track, .. } => {
                let track = &copper.tracks[track];
                let first = track.points.first().copied().unwrap_or(q);
                (Anchor::Track { id: track.id }, first)
            }
            Item::Keepout(_) => (Anchor::Board, Pt::ORIGIN),
        },
        _ => (Anchor::Board, Pt::ORIGIN),
    }
}
