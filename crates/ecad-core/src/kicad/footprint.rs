use super::*;

/// Convert a `.kicad_mod` footprint to an eCad [`Footprint`].
pub fn import_footprint(text: &str) -> Result<Footprint> {
    let root = parse(text)?;
    let head = root.head();
    if head != Some("footprint") && head != Some("module") {
        bail!("this file isn't a KiCad footprint (.kicad_mod)");
    }

    // KiCad y runs down; flip it.
    let xy = |e: Option<&SExpr>| -> Option<Pt> {
        let e = e?;
        Some(Pt::new(e.number(1)?, -e.number(2)?))
    };

    let mut pads: Vec<Pad> = Vec::new();
    let mut silk: Vec<Primitive> = Vec::new();

    for item in root.items() {
        match item.head() {
            Some("pad") => {
                let Some(center) = xy(item.child("at")) else {
                    continue;
                };
                let size = item.child("size");
                let (Some(w), Some(h)) = (
                    size.and_then(|s| s.number(1)),
                    size.and_then(|s| s.number(2)),
                ) else {
                    continue;
                };
                let shape = match item.atom(3) {
                    Some("circle") => PadShape::Circle,
                    Some("oval") => PadShape::Oval,
                    Some("roundrect") => PadShape::RoundRect,
                    _ => PadShape::Rect,
                };
                let kind = item.atom(2).unwrap_or("smd");
                let mut drill = item.child("drill").map(|d| {
                    d.items()
                        .iter()
                        .skip(1)
                        .filter_map(|e| match e {
                            SExpr::Atom(a) => a.parse::<f64>().ok(),
                            _ => None,
                        })
                        .fold(f64::INFINITY, f64::min)
                });
                if drill.map(|v| !v.is_finite()).unwrap_or(false) {
                    drill = None;
                }
                if matches!(kind, "smd" | "connect") {
                    drill = None;
                }
                let unplated = kind == "np_thru_hole" && drill.is_some();
                let layers: Vec<&str> = item
                    .child("layers")
                    .map(|l| {
                        l.items()
                            .iter()
                            .skip(1)
                            .filter_map(|e| match e {
                                SExpr::Atom(a) => Some(a.as_str()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let on = |layer: &str| layers.contains(&layer);
                let back = drill.is_none() && on("B.Cu") && !on("F.Cu") && !on("*.Cu");
                let rotation = item
                    .child("at")
                    .and_then(|a| a.number(3))
                    .unwrap_or(0.0)
                    .to_radians();
                pads.push(Pad {
                    number: item
                        .atom(1)
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(0),
                    shape,
                    center,
                    size: Size::new(w, h),
                    rotation,
                    drill,
                    back,
                    unplated,
                });
            }
            Some("fp_line") | Some("fp_circle") | Some("fp_arc") | Some("fp_rect")
            | Some("fp_poly") => {
                if item.child("layer").and_then(|l| l.atom(1)) != Some("F.SilkS") {
                    continue;
                }
                let width = item
                    .child("stroke")
                    .and_then(|s| s.child("width"))
                    .and_then(|w| w.number(1))
                    .or_else(|| item.child("width").and_then(|w| w.number(1)))
                    .unwrap_or(0.12)
                    .max(0.05);
                let style = stroke_style(item);
                let make = |kind: PrimitiveKind, points: Vec<Pt>| {
                    let mut p = Primitive::new(kind, points);
                    p.line_width = width;
                    if p.can_style() {
                        p.line_style = style;
                    }
                    p
                };
                match item.head() {
                    Some("fp_line") => {
                        if let (Some(a), Some(b)) = (xy(item.child("start")), xy(item.child("end")))
                        {
                            silk.push(make(PrimitiveKind::Line, vec![a, b]));
                        }
                    }
                    Some("fp_circle") => {
                        if let (Some(c), Some(e)) =
                            (xy(item.child("center")), xy(item.child("end")))
                        {
                            silk.push(make(PrimitiveKind::Circle2pt, vec![c, e]));
                        }
                    }
                    Some("fp_arc") => {
                        if let (Some(a), Some(m), Some(b)) = (
                            xy(item.child("start")),
                            xy(item.child("mid")),
                            xy(item.child("end")),
                        ) {
                            silk.push(make(PrimitiveKind::Arc3pt, vec![a, m, b]));
                        }
                    }
                    Some("fp_rect") => {
                        if let (Some(a), Some(b)) = (xy(item.child("start")), xy(item.child("end")))
                        {
                            let corners = [a, Pt::new(b.x, a.y), b, Pt::new(a.x, b.y)];
                            for k in 0..4 {
                                silk.push(make(
                                    PrimitiveKind::Line,
                                    vec![corners[k], corners[(k + 1) % 4]],
                                ));
                            }
                        }
                    }
                    _ => {
                        let pts: Vec<Pt> = item
                            .child("pts")
                            .map(|p| {
                                p.children("xy")
                                    .iter()
                                    .filter_map(|e| xy(Some(e)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        if pts.len() > 1 {
                            for k in 0..pts.len() {
                                silk.push(make(
                                    PrimitiveKind::Line,
                                    vec![pts[k], pts[(k + 1) % pts.len()]],
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let name = root
        .atom(1)
        .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
        .unwrap_or_default();
    let description = root
        .child("descr")
        .and_then(|d| d.atom(1))
        .unwrap_or("")
        .to_string();
    Ok(Footprint {
        name,
        pads,
        silk,
        description,
    })
}
