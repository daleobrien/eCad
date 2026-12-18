use super::footprint_graphics::{graphic, layer_of, text};
use super::*;
use crate::board::FootprintAttributes;

/// Convert a `.kicad_mod` footprint (KiCad 5's `module` or 6+'s `footprint`)
/// to an eCad [`Footprint`]: its pads, the drawing on its silkscreen, fab,
/// courtyard and user layers, its text and its attributes.
pub fn import_footprint(text_in: &str) -> Result<Footprint> {
    let root = parse(text_in)?;
    let head = root.head();
    if head != Some("footprint") && head != Some("module") {
        bail!("this file isn't a KiCad footprint (.kicad_mod)");
    }

    let mut footprint = Footprint {
        name: root
            .atom(1)
            .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
            .unwrap_or_default(),
        description: root
            .child("descr")
            .and_then(|d| d.atom(1))
            .unwrap_or("")
            .to_string(),
        attributes: attributes(&root),
        ..Footprint::default()
    };
    for item in root.items() {
        match item.head() {
            Some("pad") => footprint.pads.extend(pad(item)),
            Some("fp_text") | Some("property") => footprint.texts.extend(text(item)),
            Some(_) => {
                if let Some(layer) = item
                    .child("layer")
                    .and_then(|l| l.atom(1))
                    .and_then(layer_of)
                {
                    footprint.graphics.extend(graphic(item, layer));
                }
            }
            None => {}
        }
    }
    Ok(footprint)
}

/// KiCad y runs down; flip it.
pub(crate) fn xy(e: Option<&SExpr>) -> Option<Pt> {
    let e = e?;
    Some(Pt::new(e.number(1)?, -e.number(2)?))
}

/// The atoms after a list's head, as strings.
pub(crate) fn atoms(e: &SExpr) -> Vec<&str> {
    e.items()
        .iter()
        .skip(1)
        .filter_map(|e| match e {
            SExpr::Atom(a) => Some(a.as_str()),
            _ => None,
        })
        .collect()
}

/// `(attr smd exclude_from_bom …)`, or KiCad 5's `(attr virtual)`.
pub(crate) fn attributes(root: &SExpr) -> FootprintAttributes {
    let words = root.child("attr").map(atoms).unwrap_or_default();
    let has = |w: &str| words.contains(&w);
    FootprintAttributes {
        through_hole: has("through_hole"),
        board_only: has("board_only") || has("virtual"),
        exclude_from_bom: has("exclude_from_bom") || has("virtual"),
        exclude_from_positions: has("exclude_from_pos_files") || has("virtual"),
        not_fitted: has("dnp"),
    }
}

fn pad(item: &SExpr) -> Option<Pad> {
    placed_pad(item, 0.0)
}

/// A pad whose angle in the file includes `frame` (radians): a board file
/// gives pads their angle on the board, the footprint's own included.
/// `None` for a pad with no copper (a paste or mask window), which isn't a
/// pad to eCad.
pub(crate) fn placed_pad(item: &SExpr, frame: f64) -> Option<Pad> {
    let center = xy(item.child("at"))?;
    let size = item.child("size");
    let w = size.and_then(|s| s.number(1))?;
    let h = size.and_then(|s| s.number(2))?;
    let kind = item.atom(2).unwrap_or("smd");
    let rotation = item
        .child("at")
        .and_then(|a| a.number(3))
        .unwrap_or(0.0)
        .to_radians()
        - frame;
    if kind != "np_thru_hole" && !has_copper(item) {
        return None;
    }

    // The hole: `(drill 1)`, `(drill oval 1 2)`, either with `(offset x y)`.
    let drill_expr = item
        .child("drill")
        .filter(|_| !matches!(kind, "smd" | "connect"));
    let sizes: Vec<f64> = drill_expr
        .map(|d| atoms(d).iter().filter_map(|a| a.parse().ok()).collect())
        .unwrap_or_default();
    let drill = sizes.iter().copied().reduce(f64::min).filter(|d| *d > 0.0);
    let oval = drill_expr.is_some_and(|d| d.atom(1) == Some("oval"));
    let slot = match sizes.as_slice() {
        [a, b] if oval && (a - b).abs() > 1e-9 => Some(Size::new(*a, *b)),
        _ => None,
    };
    let drill_offset = drill_expr
        .and_then(|d| xy(d.child("offset")))
        .filter(|p| p.x != 0.0 || p.y != 0.0);

    let layers = item.child("layers").map(atoms).unwrap_or_default();
    let on = |layer: &str| layers.contains(&layer);
    let any = |kind: &str| {
        on(&format!("F.{kind}")) || on(&format!("B.{kind}")) || on(&format!("*.{kind}"))
    };
    let back = drill.is_none() && on("B.Cu") && !on("F.Cu") && !on("*.Cu");

    let shape = match item.atom(3) {
        Some("circle") => PadShape::Circle,
        Some("oval") => PadShape::Oval,
        Some("roundrect") => PadShape::RoundRect,
        _ => PadShape::Rect,
    };
    let mut pad = Pad {
        number: item
            .atom(1)
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0),
        shape,
        center,
        size: Size::new(w, h),
        rotation,
        drill,
        slot,
        drill_offset,
        back,
        unplated: kind == "np_thru_hole" && drill.is_some(),
        roundrect_ratio: item.child("roundrect_rratio").and_then(|r| r.number(1)),
        mask_margin: item.child("solder_mask_margin").and_then(|m| m.number(1)),
        paste_margin: item.child("solder_paste_margin").and_then(|m| m.number(1)),
        paste_ratio: item
            .child("solder_paste_margin_ratio")
            .and_then(|m| m.number(1)),
        no_paste: drill.is_none() && !any("Paste"),
        no_mask: !any("Mask"),
        ..Pad::default()
    };
    if item.atom(3) == Some("custom") {
        widen_to_primitives(&mut pad, item);
    }
    Some(pad)
}

/// Whether a pad is on any copper layer; one with no `layers` at all is
/// taken to be.
pub(crate) fn has_copper(item: &SExpr) -> bool {
    match item.child("layers") {
        Some(layers) => atoms(layers).iter().any(|l| l.ends_with(".Cu")),
        None => true,
    }
}

/// A custom-shaped pad, approximated by a rectangle around its anchor and
/// the shapes it is drawn with (which sit relative to the pad and turn
/// with it).
fn widen_to_primitives(pad: &mut Pad, item: &SExpr) {
    let mut r = Rect::new(-pad.size.0 / 2.0, -pad.size.1 / 2.0, pad.size.0, pad.size.1);
    let Some(primitives) = item.child("primitives") else {
        return;
    };
    for shape in primitives.items().iter().skip(1) {
        let mut points: Vec<Pt> = ["start", "end", "mid", "center"]
            .iter()
            .filter_map(|name| xy(shape.child(name)))
            .collect();
        if let Some(pts) = shape.child("pts") {
            points.extend(pts.children("xy").into_iter().filter_map(|p| xy(Some(p))));
        }
        let reach = match (
            shape.head(),
            xy(shape.child("center")),
            xy(shape.child("end")),
        ) {
            (Some("gr_circle"), Some(c), Some(e)) => c.distance(e),
            _ => 0.0,
        };
        for p in points {
            r = r.union(Rect::new(
                p.x - reach,
                p.y - reach,
                2.0 * reach,
                2.0 * reach,
            ));
        }
    }
    pad.shape = PadShape::Rect;
    pad.center += r.center().rotated(pad.rotation, Pt::ORIGIN);
    pad.size = Size::new(r.w, r.h);
}
