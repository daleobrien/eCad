//! Laying a route: its plan banded into tracks and vias, with the record
//! of the obstacles it wraps.

use uuid::Uuid;

use super::{fingerprint, Anchor, LaidLeg, LaidRoute, PadRef, Wrap};
use crate::band::{finish, pull, Style};
use crate::board::{CopperLayer, Track, Via};
use crate::board_copper::layer_bit;
use crate::copper_index::Item;
use crate::geometry::{Pt, Rect};
use crate::route::{Router, Start};
use crate::topo::{Map, Plan};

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
}

impl Laying {
    /// Its routes' records, to keep on the board: the first unless it
    /// has no copper (a connection made by a via in a pad alone), then the
    /// rest.
    pub fn records(&self) -> impl Iterator<Item = &LaidRoute> {
        let first = (!self.route.tracks.is_empty()).then_some(&self.route);
        first.into_iter().chain(&self.more)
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
        if points.len() >= 2 {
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
    }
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
        },
        _ => (Anchor::Board, Pt::ORIGIN),
    }
}
