//! Copper a placed KiCad footprint draws rather than has as pads (a logo, an
//! antenna's trace), as pads on no net, so that routing, pours and Design
//! Check keep clear of it.

use super::custom_pad::{primitive, rectangle, with_outline};
use super::*;
use crate::pad_polygon;

/// How far from the footprint's own pads its artwork is left out,
/// millimetres: near one it would stop the pad's own tracks, and what joins
/// two pads (a net tie, a bridged jumper) is no obstacle.
const OFF_PADS: f64 = 0.5;

/// The least piece kept, square millimetres.
const LEAST: f64 = 1e-3;

/// The copper drawn on either face of the footprint `item`, whose pads are
/// `pads`: a pad for each piece, number 0, under the mask.
pub(crate) fn drawn_copper(item: &SExpr, pads: &[Pad]) -> Vec<Pad> {
    let mut out = Vec::new();
    for (layer, back) in [("F.Cu", false), ("B.Cu", true)] {
        let drawn: Vec<Vec<Pt>> = item
            .items()
            .iter()
            .filter(|child| child.child("layer").and_then(|l| l.atom(1)) == Some(layer))
            .flat_map(primitive)
            .collect();
        if drawn.is_empty() {
            continue;
        }
        let near: Vec<Vec<Pt>> = pads
            .iter()
            .filter(|pad| !pad.unplated && (pad.drill.is_some() || pad.back == back))
            .flat_map(room)
            .collect();
        let anchor = Pad {
            back,
            no_mask: true,
            no_paste: true,
            ..Pad::default()
        };
        for mut piece in pad_polygon::less(&drawn, &near) {
            for p in &mut piece {
                *p = round(*p);
            }
            if area(&piece) >= LEAST {
                out.push(with_outline(&anchor, &piece));
            }
        }
    }
    out
}

/// The outline of `pad`'s copper grown by [`OFF_PADS`].
fn room(pad: &Pad) -> Vec<Vec<Pt>> {
    let (w, h) = (pad.size.0, pad.size.1);
    let outline = if pad.polygon.is_empty() {
        rectangle(Rect::new(-w / 2.0, -h / 2.0, w, h))
    } else {
        pad.polygon.clone()
    };
    let placed: Vec<Pt> = outline
        .iter()
        .map(|p| pad.center + p.rotated(pad.rotation, Pt::ORIGIN))
        .collect();
    pad_polygon::grown(&placed, OFF_PADS)
        .into_iter()
        .filter_map(|shape| shape.into_iter().next())
        .collect()
}

/// The area inside `outline`.
fn area(outline: &[Pt]) -> f64 {
    let n = outline.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    twice.abs() / 2.0
}
