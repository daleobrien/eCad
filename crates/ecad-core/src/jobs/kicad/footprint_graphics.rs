//! The drawing and text on a KiCad footprint's layers.

use super::footprint::{atoms, xy};
use super::*;
use crate::board::{FootprintGraphic, FootprintLayer, FootprintText, FootprintTextKind};

/// The footprint layer, and whether it's the back, for a KiCad layer name.
/// Copper, mask, paste and board-edge drawing has no place here.
pub(crate) fn layer_of(name: &str) -> Option<(FootprintLayer, bool)> {
    Some(match name {
        "F.SilkS" | "F.Silkscreen" => (FootprintLayer::Silk, false),
        "B.SilkS" | "B.Silkscreen" => (FootprintLayer::Silk, true),
        "F.Fab" => (FootprintLayer::Fab, false),
        "B.Fab" => (FootprintLayer::Fab, true),
        "F.CrtYd" | "F.Courtyard" => (FootprintLayer::Courtyard, false),
        "B.CrtYd" | "B.Courtyard" => (FootprintLayer::Courtyard, true),
        "Dwgs.User" | "Cmts.User" | "Eco1.User" | "Eco2.User" => (FootprintLayer::User, false),
        other if other.starts_with("User.") => (FootprintLayer::User, false),
        _ => return None,
    })
}

/// The primitives for a KiCad `fp_line`, `fp_rect`, `fp_circle`, `fp_arc`,
/// `fp_poly` or `fp_curve` on `layer`; nothing for anything else.
pub(crate) fn graphic(
    item: &SExpr,
    (layer, back): (FootprintLayer, bool),
) -> Vec<FootprintGraphic> {
    let width = item
        .child("stroke")
        .and_then(|s| s.child("width"))
        .and_then(|w| w.number(1))
        .or_else(|| item.child("width").and_then(|w| w.number(1)))
        .unwrap_or(0.12)
        .max(0.05);
    let style = stroke_style(item);
    let filled = item
        .child("fill")
        .and_then(|f| f.atom(1))
        .is_some_and(|f| matches!(f, "solid" | "yes"));
    let make = |kind: PrimitiveKind, points: Vec<Pt>| {
        let mut p = Primitive::new(kind, points);
        p.line_width = width;
        if p.can_style() {
            p.line_style = style;
        }
        if p.can_fill() {
            p.filled = filled;
        }
        FootprintGraphic {
            layer,
            back,
            item: p,
        }
    };
    let start = xy(item.child("start"));
    let end = xy(item.child("end"));
    let points = || -> Vec<Pt> {
        item.child("pts")
            .map(|p| {
                p.children("xy")
                    .into_iter()
                    .filter_map(|e| xy(Some(e)))
                    .collect()
            })
            .unwrap_or_default()
    };
    match item.head() {
        Some("fp_line") => match (start, end) {
            (Some(a), Some(b)) => vec![make(PrimitiveKind::Line, vec![a, b])],
            _ => Vec::new(),
        },
        Some("fp_rect") => match (start, end) {
            (Some(a), Some(b)) => vec![make(
                PrimitiveKind::Rectangle,
                vec![a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)],
            )],
            _ => Vec::new(),
        },
        Some("fp_circle") => match (xy(item.child("center")), end) {
            (Some(c), Some(e)) => vec![make(PrimitiveKind::Circle2pt, vec![c, e])],
            _ => Vec::new(),
        },
        Some("fp_arc") => arc_points(item)
            .map(|pts| vec![make(PrimitiveKind::Arc3pt, pts.to_vec())])
            .unwrap_or_default(),
        Some("fp_curve") => {
            let pts = points();
            if pts.len() == 4 {
                vec![make(PrimitiveKind::Bezier, pts)]
            } else {
                Vec::new()
            }
        }
        Some("fp_poly") => {
            let pts = points();
            if pts.len() < 2 {
                return Vec::new();
            }
            let mut closed = pts.clone();
            closed.push(pts[0]);
            vec![make(PrimitiveKind::Line, closed)]
        }
        _ => Vec::new(),
    }
}

/// An arc's start, a point on the way and its end, from KiCad 6+'s
/// `(start) (mid) (end)` or KiCad 5's `(start centre) (end start) (angle
/// degrees)`.
pub(crate) fn arc_points(item: &SExpr) -> Option<[Pt; 3]> {
    if let Some(mid) = xy(item.child("mid")) {
        return Some([xy(item.child("start"))?, mid, xy(item.child("end"))?]);
    }
    // KiCad 5: the start turned about the centre by the angle. KiCad turns
    // on its y-down page, so with y flipped the turn goes the other way.
    let centre = xy(item.child("start"))?;
    let from = xy(item.child("end"))?;
    let sweep = -item.child("angle")?.number(1)?.to_radians();
    if sweep.abs() < 1e-9 {
        return None;
    }
    Some([
        from,
        from.rotated(sweep / 2.0, centre),
        from.rotated(sweep, centre),
    ])
}

/// A footprint's text: KiCad 5/6's `fp_text reference|value|user`, or
/// KiCad 7+'s `property "Reference"|"Value"`. Other properties (the
/// datasheet, the description) aren't drawn, so they're left out.
pub(crate) fn text(item: &SExpr) -> Option<FootprintText> {
    let (kind, words) = match item.head()? {
        "fp_text" => {
            let kind = match item.atom(1)? {
                "reference" => FootprintTextKind::Reference,
                "value" => FootprintTextKind::Value,
                _ => FootprintTextKind::User,
            };
            (kind, item.atom(2)?)
        }
        _ => {
            let kind = match item.atom(1)? {
                "Reference" => FootprintTextKind::Reference,
                "Value" => FootprintTextKind::Value,
                _ => return None,
            };
            (kind, item.atom(2)?)
        }
    };
    let (layer, back) = item
        .child("layer")
        .and_then(|l| l.atom(1))
        .and_then(layer_of)?;
    let at = xy(item.child("at"))?;
    let rotation = item
        .child("at")
        .and_then(|a| a.number(3))
        .unwrap_or(0.0)
        .to_radians();
    let effects = item.child("effects");
    let size = effects
        .and_then(|e| e.child("font"))
        .and_then(|f| f.child("size"))
        .and_then(|s| s.number(1))
        .unwrap_or(1.0);
    let hidden = atoms(item).contains(&"hide")
        || item.child("hide").and_then(|h| h.atom(1)) == Some("yes")
        || effects.is_some_and(|e| e.is_hidden());
    Some(FootprintText {
        kind,
        text: words.to_string(),
        at,
        rotation,
        size,
        layer,
        back,
        hidden,
    })
}
