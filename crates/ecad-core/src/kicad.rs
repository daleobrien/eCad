//! KiCad import.
//!
//! A small S-expression reader for KiCad 6+ files, plus a `.kicad_mod`
//! footprint converter (KiCad is y-down millimetres; eCad is y-up). The symbol
//! library and schematic importers build on the same parser.

use anyhow::{bail, Result};

use crate::board::{Footprint, Pad, PadShape};
use crate::geometry::Pt;
use crate::model::{Primitive, PrimitiveKind, Size};

/// A KiCad S-expression: an atom or a list.
#[derive(Clone, Debug, PartialEq)]
pub enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

impl SExpr {
    fn items(&self) -> &[SExpr] {
        match self {
            SExpr::List(items) => items,
            SExpr::Atom(_) => &[],
        }
    }

    pub fn head(&self) -> Option<&str> {
        match self.items().first() {
            Some(SExpr::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn atom(&self, i: usize) -> Option<&str> {
        match self.items().get(i) {
            Some(SExpr::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn number(&self, i: usize) -> Option<f64> {
        self.atom(i).and_then(|s| s.parse().ok())
    }

    pub fn child(&self, name: &str) -> Option<&SExpr> {
        self.items().iter().find(|e| e.head() == Some(name))
    }

    pub fn children(&self, name: &str) -> Vec<&SExpr> {
        self.items()
            .iter()
            .filter(|e| e.head() == Some(name))
            .collect()
    }
}

/// Parse a KiCad file's text into one [`SExpr`] tree.
pub fn parse(text: &str) -> Result<SExpr> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let value = parse_value(bytes, &mut i)?;
    Ok(value)
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn skip_space(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && is_space(bytes[*i]) {
        *i += 1;
    }
}

fn parse_value(bytes: &[u8], i: &mut usize) -> Result<SExpr> {
    skip_space(bytes, i);
    if *i >= bytes.len() {
        bail!("unexpected end of file");
    }
    match bytes[*i] {
        b'(' => {
            *i += 1;
            let mut items = Vec::new();
            loop {
                skip_space(bytes, i);
                if *i >= bytes.len() {
                    bail!("unclosed list");
                }
                if bytes[*i] == b')' {
                    *i += 1;
                    break;
                }
                items.push(parse_value(bytes, i)?);
            }
            Ok(SExpr::List(items))
        }
        b')' => bail!("unexpected ')'"),
        b'"' => {
            *i += 1;
            let mut s = String::new();
            while *i < bytes.len() {
                let c = bytes[*i];
                if c == b'\\' && *i + 1 < bytes.len() {
                    s.push(bytes[*i + 1] as char);
                    *i += 2;
                    continue;
                }
                if c == b'"' {
                    *i += 1;
                    break;
                }
                s.push(c as char);
                *i += 1;
            }
            Ok(SExpr::Atom(s))
        }
        _ => {
            let start = *i;
            while *i < bytes.len() {
                let c = bytes[*i];
                if is_space(c) || c == b'(' || c == b')' || c == b'"' {
                    break;
                }
                *i += 1;
            }
            Ok(SExpr::Atom(
                String::from_utf8_lossy(&bytes[start..*i]).into_owned(),
            ))
        }
    }
}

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
                if matches!(kind, "smd" | "connect" | "np_thru_hole") {
                    drill = None;
                }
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
                let make = |kind: PrimitiveKind, points: Vec<Pt>| {
                    let mut p = Primitive::new(kind, points);
                    p.line_width = width;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lists_and_atoms() {
        let e = parse(r#"(a "hello world" (b 1 2))"#).unwrap();
        assert_eq!(e.head(), Some("a"));
        assert_eq!(e.atom(1), Some("hello world"));
        assert_eq!(e.child("b").and_then(|b| b.number(2)), Some(2.0));
    }

    #[test]
    fn imports_a_footprint() {
        let text = r#"(footprint "Test:0603" (layer "F.Cu") (descr "chip")
            (pad "1" smd rect (at -0.8 0) (size 0.8 0.9) (layers "F.Cu"))
            (pad "2" smd rect (at 0.8 0) (size 0.8 0.9))
            (fp_line (start -1 -0.5) (end 1 -0.5) (layer "F.SilkS") (stroke (width 0.12)))
            (fp_line (start 1 0.5) (end -1 0.5) (layer "F.Fab"))
        )"#;
        let fp = import_footprint(text).unwrap();
        assert_eq!(fp.name, "0603");
        assert_eq!(fp.description, "chip");
        assert_eq!(fp.pads.len(), 2);
        assert_eq!(fp.pads[0].number, 1);
        assert!((fp.pads[0].center.x + 0.8).abs() < 1e-9);
        // y is flipped: KiCad 0 stays 0 here; the size is carried through.
        assert_eq!(fp.pads[0].size, Size::new(0.8, 0.9));
        // Only the F.SilkS line becomes silkscreen.
        assert_eq!(fp.silk.len(), 1);
    }

    #[test]
    fn rejects_a_non_footprint() {
        assert!(import_footprint("(kicad_sch (version 20211123))").is_err());
    }
}
