//! Pads of one net that overlap on opposite faces (footprints back to
//! back, or one on each side of the board): the connection between them
//! is made by one via lying all inside both pads' copper, with no track.
//! [`super::route_along`] tries it before any engine routes.

use uuid::Uuid;

use crate::band::Style;
use crate::board::Via;
use crate::board_copper::PadSite;
use crate::footprint::PadShape;
use crate::geometry::Pt;
use crate::laid::{LaidRoute, Laying, PadRef};
use crate::route::Router;
use crate::topo::via_fits;

use crate::request::{end_pads, Request, Setup};

/// How finely the overlap is searched for a spot, millimetres.
const STEP: f64 = 0.05;
/// The most spots tried along each side of the overlap.
const MOST: f64 = 200.0;

/// Whether a disc `r` round centred at `p` lies all inside `pad`'s copper
/// (clear of its notches).
pub(crate) fn holds_disc(pad: &PadSite, p: Pt, r: f64) -> bool {
    if pad.unplated || pad.cuts.iter().any(|&(at, cut)| p.distance(at) < cut + r) {
        return false;
    }
    if !pad.polygon.is_empty() {
        return pad.contains(p) && crate::pad_polygon::edge_distance(&pad.polygon, p) >= r;
    }
    let Some(c) = pad.corners else {
        return p.distance(pad.center) + r <= pad.radius;
    };
    // In the pad's own frame, from its corners (so a turned or mirrored
    // footprint needs no care): half its sides, and how far `p` is along
    // each from its middle.
    let (across, down) = (c[1] - c[0], c[3] - c[0]);
    let (w, h) = (across.length() / 2.0, down.length() / 2.0);
    if w < 1e-9 || h < 1e-9 {
        return false;
    }
    let d = p - pad.center;
    let x = (d.dot(across) / (2.0 * w)).abs();
    let y = (d.dot(down) / (2.0 * h)).abs();
    if x > w - r || y > h - r {
        return false;
    }
    let round = match pad.shape {
        PadShape::Rect => 0.0,
        PadShape::RoundRect => pad.corner_radius,
        PadShape::Oval | PadShape::Circle => w.min(h),
    }
    .min(w.min(h));
    // In a rounded corner, inside the corner's circle.
    let (cx, cy) = (x - (w - round), y - (h - round));
    cx <= 0.0 || cy <= 0.0 || cx.hypot(cy) <= round - r
}

/// The box round `pad`'s copper: left, top, right, bottom.
fn bounds(pad: &PadSite) -> (f64, f64, f64, f64) {
    match pad.corners {
        Some(c) => c.iter().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(l, t, r, b), p| (l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)),
        ),
        None => (
            pad.center.x - pad.radius,
            pad.center.y - pad.radius,
            pad.center.x + pad.radius,
            pad.center.y + pad.radius,
        ),
    }
}

/// Where a via joins pads `a` and `b`: surface pads of one net on layers
/// apart that overlap enough for the whole via to lie inside both, at the
/// spot nearest halfway between their middles where it fits (clear of
/// other nets' copper, the board's edge and keep-outs). `None` when
/// they're no such pair or it fits nowhere.
pub(crate) fn overlap_via(router: &Router, setup: &Setup, (a, b): (usize, usize)) -> Option<Pt> {
    let copper = router.copper();
    let (pa, pb) = (&copper.pads[a], &copper.pads[b]);
    let surface = |p: &PadSite| p.drill.is_none() && !p.unplated;
    if a == b
        || pa.net.is_none()
        || pa.net != pb.net
        || pa.layers & pb.layers != 0
        || !surface(pa)
        || !surface(pb)
    {
        return None;
    }
    let (al, at, ar, ab) = bounds(pa);
    let (bl, bt, br, bb) = bounds(pb);
    let (left, top, right, bottom) = (al.max(bl), at.max(bt), ar.min(br), ab.min(bb));
    if left > right || top > bottom {
        return None;
    }
    let r = setup.via.0 / 2.0;
    let step = STEP.max((right - left).max(bottom - top) / MOST);
    let (nx, ny) = (
        ((right - left) / step) as usize,
        ((bottom - top) / step) as usize,
    );
    let mut spots: Vec<Pt> = (0..=nx)
        .flat_map(|i| (0..=ny).map(move |j| Pt::new(left + i as f64 * step, top + j as f64 * step)))
        .filter(|&p| holds_disc(pa, p, r) && holds_disc(pb, p, r))
        .collect();
    if spots.is_empty() {
        return None;
    }
    let halfway = (pa.center + pb.center) * 0.5;
    spots.sort_by(|p, q| p.distance(halfway).total_cmp(&q.distance(halfway)));
    let layer = setup.stack.iter().copied().find(|l| pa.has_layer(*l))?;
    let start = router.start_at(pa.center, layer);
    spots
        .into_iter()
        .find(|&p| via_fits(router, start, r, &setup.outline, p))
}

/// The connection `request` asks for as one via in both its end pads,
/// when they overlap on opposite faces and a via fits all inside both
/// (see [`overlap_via`]). Its route has no copper of its own, so it
/// isn't kept (as a via in a pad down to a pour isn't).
pub(crate) fn overlap_laying(
    router: &Router,
    setup: &Setup,
    style: impl Fn(usize) -> Style,
    request: Request,
) -> Option<Laying> {
    let copper = router.copper();
    let (Some(a), Some(b)) = end_pads(copper, request.from, request.to) else {
        return None;
    };
    let on =
        |layers: Option<u32>, pad: usize| layers.is_none_or(|l| l & copper.pads[pad].layers != 0);
    if !on(request.from_layers, a) || !on(request.to_layers, b) {
        return None;
    }
    let at = overlap_via(router, setup, (a, b))?;
    let net = copper.pads[a].net?;
    let pad_ref = |p: usize| PadRef {
        placement: copper.pads[p].placement,
        pad: copper.pads[p].index,
    };
    let route = LaidRoute {
        id: Uuid::new_v4(),
        style: style(net),
        width: request.width.unwrap_or(setup.track_width),
        from: copper.pads[a].center,
        from_pad: Some(pad_ref(a)),
        to: copper.pads[b].center,
        to_pad: Some(pad_ref(b)),
        legs: Vec::new(),
        tracks: Vec::new(),
        vias: Vec::new(),
        fingerprint: 0,
        extra: Default::default(),
    };
    Some(Laying {
        tracks: Vec::new(),
        vias: vec![Via {
            id: Uuid::new_v4(),
            at,
            diameter: setup.via.0,
            drill: setup.via.1,
            span: None,
            net: None,
        }],
        route,
        more: Vec::new(),
        shoved: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;
    use crate::footprint::PadShape;
    use crate::model::Size;

    fn pad(shape: PadShape, size: (f64, f64), turn: f64) -> PadSite {
        let (w, h) = (size.0 / 2.0, size.1 / 2.0);
        let corners = (shape != PadShape::Circle).then(|| {
            [
                Pt::new(-w, -h),
                Pt::new(w, -h),
                Pt::new(w, h),
                Pt::new(-w, h),
            ]
            .map(|c| c.rotated(turn, Pt::ORIGIN))
        });
        PadSite {
            placement: Uuid::nil(),
            part: Uuid::nil(),
            index: 0,
            reference: String::new(),
            number: 1,
            center: Pt::ORIGIN,
            corners,
            polygon: Vec::new(),
            radius: w.min(h),
            layers: crate::board_copper::layer_bit(CopperLayer::Top),
            net: Some(0),
            shape,
            size: Size::new(size.0, size.1),
            rotation: turn,
            drill: None,
            bottom: false,
            unplated: false,
            clearance: None,
            hole: Pt::ORIGIN,
            slot: None,
            corner_radius: 0.25,
            mask_grow: None,
            paste_grow: None,
            cuts: Vec::new(),
        }
    }

    #[test]
    fn a_disc_is_held_only_all_inside_the_pad() {
        let rect = pad(PadShape::Rect, (2.0, 1.0), 0.0);
        assert!(holds_disc(&rect, Pt::new(0.6, 0.0), 0.3));
        assert!(holds_disc(&rect, Pt::new(0.7, 0.2), 0.3));
        assert!(!holds_disc(&rect, Pt::new(0.8, 0.0), 0.3));
        assert!(!holds_disc(&rect, Pt::new(0.0, 0.25), 0.3));
        // Turned a quarter, its long side runs up.
        let turned = pad(PadShape::Rect, (2.0, 1.0), std::f64::consts::FRAC_PI_2);
        assert!(holds_disc(&turned, Pt::new(0.0, 0.6), 0.3));
        assert!(!holds_disc(&turned, Pt::new(0.6, 0.0), 0.3));
    }

    #[test]
    fn rounded_corners_and_notches_hold_less() {
        // Square, so the rectangle's corner spot is in an oval's rounding.
        let square = pad(PadShape::Rect, (2.0, 2.0), 0.0);
        let oval = pad(PadShape::Oval, (2.0, 2.0), 0.0);
        let corner = Pt::new(0.65, 0.65);
        assert!(holds_disc(&square, corner, 0.3));
        assert!(!holds_disc(&oval, corner, 0.3));
        let round = pad(PadShape::Circle, (2.0, 2.0), 0.0);
        assert!(holds_disc(&round, Pt::new(0.7, 0.0), 0.3));
        assert!(!holds_disc(&round, Pt::new(0.75, 0.0), 0.3));
        let mut notched = square.clone();
        notched.cuts.push((Pt::ORIGIN, 0.2));
        assert!(!holds_disc(&notched, Pt::new(0.4, 0.0), 0.3));
        assert!(holds_disc(&notched, Pt::new(0.6, 0.0), 0.3));
    }
}
