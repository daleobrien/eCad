//! SVG export: a schematic page as a standalone vector file.
//!
//! The model is millimetres with y increasing up, while SVG's y increases down,
//! so every point is flipped with `sheet_h - y`. Text is emitted as real UTF-8
//! `<text>` so symbols like `Ω` and `µ` render without a font backend. As on
//! screen, a part's reference is bold, its other labels lighter, and pin
//! names and numbers monospaced.

use std::collections::HashSet;

use crate::geometry::Pt;
use crate::model::{LabelField, Page, Primitive, PrimitiveKind, Size, TitleBlock, RGBA};
use crate::primitive::{approx_text_size, Arc, NET_LABEL_FONT_SIZE, PIN_FONT_SIZE, TEXT_FONT_SIZE};
use crate::text_layout::{flag_label, inline_label_piece, Piece};

/// How strongly a part's value, name and footprint are drawn beside its
/// reference.
const QUIET_LABEL: f64 = 0.55;

/// How a run of text is set.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Font {
    size: f64,
    family: &'static str,
    weight: u16,
}

impl Font {
    const SANS: &'static str = "Helvetica, Arial, sans-serif";
    const MONO: &'static str = "Menlo, Monaco, monospace";

    fn sans(size: f64) -> Font {
        Font {
            size,
            family: Font::SANS,
            weight: 400,
        }
    }

    fn bold(size: f64) -> Font {
        Font {
            weight: 600,
            ..Font::sans(size)
        }
    }

    fn mono(size: f64) -> Font {
        Font {
            family: Font::MONO,
            ..Font::sans(size)
        }
    }
}

/// The font and colour of a text primitive: a part's reference bold, its
/// other labels lighter, other text as it is.
fn label_look(field: Option<LabelField>, c: RGBA) -> (Font, RGBA) {
    match field {
        Some(LabelField::Reference) => (Font::bold(TEXT_FONT_SIZE), c),
        Some(_) => (
            Font::sans(TEXT_FONT_SIZE),
            RGBA {
                a: c.a * QUIET_LABEL,
                ..c
            },
        ),
        None => (Font::sans(TEXT_FONT_SIZE), c),
    }
}

/// The title block, mirroring the app's on-screen layout (mm, y up).
const TITLE_W: f64 = 130.0;
const TITLE_H: f64 = 30.0;
const TITLE_MARGIN: f64 = 5.0;

const BLACK: RGBA = RGBA {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const LABEL: RGBA = RGBA {
    r: 0.1,
    g: 0.1,
    b: 0.1,
    a: 1.0,
};

pub struct Svg;

impl Svg {
    /// A whole page (sheet, border, title block, parts) as an SVG document.
    /// Plain net labels whose net is in `off_page` (see
    /// [`Drawing::off_page_nets`](crate::model::Drawing::off_page_nets)) are
    /// drawn as flags.
    pub fn page(
        sheet: Size,
        page: &Page,
        title: Option<&TitleBlock>,
        page_index: usize,
        page_count: usize,
        off_page: &HashSet<String>,
    ) -> String {
        let (w, h) = (sheet.0, sheet.1);
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(&format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" \
             width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n",
            w = num(w),
            h = num(h),
        ));
        out.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"white\"/>\n",
            num(w),
            num(h)
        ));
        out.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"none\" \
             stroke=\"#8c8c8c\" stroke-width=\"0.35\"/>\n",
            num(w),
            num(h)
        ));

        title_block(sheet, page, title, page_index, page_count, &mut out);

        for part in &page.parts {
            for item in part.visible_items() {
                let flagged = item.kind == PrimitiveKind::NetLabel
                    && item.net_symbol().is_none()
                    && off_page.contains(item.text.trim());
                if flagged {
                    flag(
                        &mut out,
                        h,
                        item,
                        visible(item.color),
                        item.line_width.max(0.05),
                    );
                } else {
                    primitive(&mut out, h, item);
                }
            }
        }

        out.push_str("</svg>\n");
        out
    }
}

fn title_block(
    sheet: Size,
    page: &Page,
    title: Option<&TitleBlock>,
    page_index: usize,
    page_count: usize,
    out: &mut String,
) {
    let block = title.cloned().unwrap_or_default();
    let x0 = sheet.0 - TITLE_MARGIN - TITLE_W;
    let y0 = TITLE_MARGIN;
    let sheet_label = format!("{} of {}", page_index + 1, page_count);

    // dx, dy, w, h, text, font size — together these tile the block.
    let cells: [(f64, f64, f64, f64, String, f64); 7] = [
        (0.0, 16.0, TITLE_W, TITLE_H - 16.0, block.title.clone(), 6.0),
        (0.0, 8.0, 60.0, 8.0, page.name.clone(), 3.5),
        (60.0, 8.0, 25.0, 8.0, block.revision.clone(), 3.5),
        (85.0, 8.0, 45.0, 8.0, block.date.clone(), 3.5),
        (0.0, 0.0, 45.0, 8.0, block.author.clone(), 3.5),
        (45.0, 0.0, 45.0, 8.0, block.company.clone(), 3.5),
        (90.0, 0.0, 40.0, 8.0, sheet_label, 3.5),
    ];
    for (dx, dy, dw, dh, content, size) in cells {
        let rx = x0 + dx;
        let ry = y0 + dy;
        out.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" \
             stroke=\"#1a1a1a\" stroke-width=\"0.35\"/>\n",
            num(rx),
            num(fy(sheet.1, ry + dh)),
            num(dw),
            num(dh),
        ));
        if !content.is_empty() {
            let at = Pt::new(rx + 1.5, ry + dh / 2.0);
            text_el(out, sheet.1, at, Font::sans(size), "start", &content, LABEL);
        }
    }
}

fn primitive(out: &mut String, sheet_h: f64, p: &Primitive) {
    let start = out.len();
    primitive_shape(out, sheet_h, p);
    if p.can_style() {
        if let Some(dashes) = p.line_style.dasharray(p.line_width.max(0.05)) {
            dash_outlines(out, start, &dashes);
        }
    }
}

/// Give the outlines written since `start` a `stroke-dasharray`.
fn dash_outlines(out: &mut String, start: usize, dashes: &str) {
    let styled = out[start..].replace(
        "fill=\"none\"",
        &format!("fill=\"none\" stroke-dasharray=\"{dashes}\""),
    );
    out.truncate(start);
    out.push_str(&styled);
}

fn primitive_shape(out: &mut String, sheet_h: f64, p: &Primitive) {
    let c = visible(p.color);
    let w = p.line_width.max(0.05);
    match p.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            if p.points.len() >= 2 {
                polyline(out, sheet_h, &p.points, false, c, w);
            }
        }
        PrimitiveKind::Rectangle => {
            if p.filled && p.can_fill() {
                polygon_fill(out, sheet_h, &p.points, c);
            }
            if p.points.len() >= 2 {
                polyline(out, sheet_h, &p.points, true, c, w);
            }
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => match p.arc() {
            Some(a) => {
                let pts = sample_arc(&a, 96);
                if p.filled && a.is_full_circle() {
                    polygon_fill(out, sheet_h, &pts, c);
                }
                polyline(out, sheet_h, &pts, a.is_full_circle(), c, w);
            }
            None => {
                if p.points.len() >= 2 {
                    polyline(out, sheet_h, &p.points, false, c, w);
                }
            }
        },
        PrimitiveKind::Bezier => {
            if p.points.len() >= 4 {
                bezier(out, sheet_h, &p.points, p.filled, c, w);
            }
        }
        PrimitiveKind::Pin => {
            for (a, b) in p.pin_segments() {
                polyline(out, sheet_h, &[a, b], false, c, w);
            }
            for (a, b) in crate::no_connect::marker(p).into_iter().flatten() {
                polyline(out, sheet_h, &[a, b], false, c, w);
            }
            let dir = Pt::polar(1.0, p.angle);
            let length = p.radius.max(1.0);
            let mid = p.points[0] + dir * (length / 2.0);
            let number = if p.shows_pin_number() {
                p.number.to_string()
            } else {
                String::new()
            };
            text_el(
                out,
                sheet_h,
                mid,
                Font::mono(PIN_FONT_SIZE),
                "middle",
                &number,
                c,
            );
            if !p.text.is_empty() && p.name_hidden != Some(true) {
                let end = p.points[0] + dir * length;
                let name_width = approx_text_size(&p.text, PIN_FONT_SIZE).0;
                let center = end + dir * (1.5 + name_width / 2.0);
                let font = Font::mono(PIN_FONT_SIZE);
                text_el(out, sheet_h, center, font, "middle", &p.text, c);
            }
        }
        PrimitiveKind::Text => {
            let center = if p.radius < 0.5 {
                p.points[0]
            } else {
                p.text_anchor()
            };
            let (font, c) = label_look(p.field, c);
            text_el(out, sheet_h, center, font, "middle", &p.text, c);
        }
        PrimitiveKind::NetLabel => net_label(out, sheet_h, p, c, w),
    }
}

fn net_label(out: &mut String, sheet_h: f64, p: &Primitive, c: RGBA, w: f64) {
    if let Some(sym) = p.net_symbol() {
        for (a, b) in &sym.segments {
            polyline(out, sheet_h, &[*a, *b], false, c, w);
        }
        for shape in &sym.solid {
            polygon_fill(out, sheet_h, shape, c);
        }
        let height = approx_text_size(&p.text, NET_LABEL_FONT_SIZE).1;
        let center = p.points[0] + sym.axis * (sym.text_distance + 1.0 + height / 2.0);
        text_el(
            out,
            sheet_h,
            center,
            Font::sans(NET_LABEL_FONT_SIZE),
            "middle",
            &p.text,
            c,
        );
        return;
    }
    // Plain label: a dot where the wire ends, and the name inline after it.
    let a = p.points[0];
    out.push_str(&format!(
        "<circle cx=\"{}\" cy=\"{}\" r=\"0.75\" fill=\"{}\" fill-opacity=\"{}\"/>\n",
        num(a.x),
        num(fy(sheet_h, a.y)),
        hex(c),
        opacity(c),
    ));
    let width = approx_text_size(&p.text, NET_LABEL_FONT_SIZE).0;
    let piece = inline_label_piece(&p.text, width, a, p.angle);
    turned_text(out, sheet_h, &piece, c);
}

/// An off-page net label: a flag pointing at the wire, the name inside.
fn flag(out: &mut String, sheet_h: f64, p: &Primitive, c: RGBA, w: f64) {
    let size = approx_text_size(&p.text, NET_LABEL_FONT_SIZE);
    let (outline, piece) = flag_label(&p.text, size.0, size.1, p.points[0], p.angle);
    polyline(out, sheet_h, &outline, true, c, w);
    turned_text(out, sheet_h, &piece, c);
}

/// A piece of label text, centred and turned as it is on screen.
fn turned_text(out: &mut String, sheet_h: f64, piece: &Piece, c: RGBA) {
    let start = out.len();
    text_el(
        out,
        sheet_h,
        piece.center,
        Font::sans(NET_LABEL_FONT_SIZE),
        "middle",
        &piece.text,
        c,
    );
    if piece.rotation.abs() > 1e-9 && out.len() > start {
        // SVG turns clockwise with y down; the model turns anticlockwise.
        let turn = format!(
            "<text transform=\"rotate({} {} {})\" ",
            num(-piece.rotation.to_degrees()),
            num(piece.center.x),
            num(fy(sheet_h, piece.center.y)),
        );
        let element = out[start..].replacen("<text ", &turn, 1);
        out.truncate(start);
        out.push_str(&element);
    }
}

// MARK: - Elements

fn polyline(out: &mut String, sheet_h: f64, pts: &[Pt], closed: bool, c: RGBA, w: f64) {
    if pts.len() < 2 {
        return;
    }
    let tag = if closed { "polygon" } else { "polyline" };
    out.push_str(&format!(
        "<{tag} points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{}\" \
         stroke-width=\"{}\"/>\n",
        points_attr(sheet_h, pts),
        hex(c),
        opacity(c),
        num(w),
    ));
}

fn polygon_fill(out: &mut String, sheet_h: f64, pts: &[Pt], c: RGBA) {
    if pts.len() < 3 {
        return;
    }
    out.push_str(&format!(
        "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"{}\" stroke=\"none\"/>\n",
        points_attr(sheet_h, pts),
        hex(c),
        opacity(c),
    ));
}

fn bezier(out: &mut String, sheet_h: f64, pts: &[Pt], filled: bool, c: RGBA, w: f64) {
    let (p0, c1, c2, p3) = (pts[0], pts[1], pts[2], pts[3]);
    let d = format!(
        "M {} {} C {} {} {} {} {} {}",
        num(p0.x),
        num(fy(sheet_h, p0.y)),
        num(c1.x),
        num(fy(sheet_h, c1.y)),
        num(c2.x),
        num(fy(sheet_h, c2.y)),
        num(p3.x),
        num(fy(sheet_h, p3.y)),
    );
    if filled {
        out.push_str(&format!(
            "<path d=\"{d} Z\" fill=\"{}\" fill-opacity=\"{}\" stroke=\"none\"/>\n",
            hex(c),
            opacity(c),
        ));
    }
    out.push_str(&format!(
        "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{}\" \
         stroke-width=\"{}\"/>\n",
        hex(c),
        opacity(c),
        num(w),
    ));
}

fn text_el(
    out: &mut String,
    sheet_h: f64,
    at: Pt,
    font: Font,
    anchor: &str,
    content: &str,
    c: RGBA,
) {
    if content.is_empty() {
        return;
    }
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-weight=\"{}\" \
         font-size=\"{}\" text-anchor=\"{anchor}\" dominant-baseline=\"central\" \
         fill=\"{}\" fill-opacity=\"{}\">{}</text>\n",
        num(at.x),
        num(fy(sheet_h, at.y)),
        font.family,
        font.weight,
        num(font.size),
        hex(c),
        opacity(c),
        escape(content),
    ));
}

// MARK: - Helpers

fn sample_arc(a: &Arc, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let ang = a.start + a.sweep * (k as f64 / steps as f64);
            a.center + Pt::polar(a.radius, ang)
        })
        .collect()
}

/// Light ink (from the old navy sheet) would vanish on white, so darken it.
fn visible(c: RGBA) -> RGBA {
    if c.luminance() > 0.7 {
        BLACK
    } else {
        c
    }
}

fn fy(sheet_h: f64, y: f64) -> f64 {
    sheet_h - y
}

fn num(n: f64) -> String {
    format!("{n:.3}")
}

fn hex(c: RGBA) -> String {
    let ch = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", ch(c.r), ch(c.g), ch(c.b))
}

fn opacity(c: RGBA) -> String {
    num(c.a.clamp(0.0, 1.0))
}

fn points_attr(sheet_h: f64, pts: &[Pt]) -> String {
    pts.iter()
        .map(|p| format!("{},{}", num(p.x), num(fy(sheet_h, p.y))))
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Part;

    #[test]
    fn plain_labels_are_inline_and_off_page_ones_are_flags() {
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(50.0, 50.0)]);
        label.text = "SDA".to_string();
        let page = Page {
            name: "1".into(),
            parts: vec![Part::new(vec![label], None)],
            board: None,
        };
        let size = Size(100.0, 100.0);
        let inline = Svg::page(size, &page, None, 0, 2, &HashSet::new());
        assert!(inline.contains("<circle") && !inline.contains("<polygon"));
        let off_page = HashSet::from(["SDA".to_string()]);
        let flagged = Svg::page(size, &page, None, 0, 2, &off_page);
        assert!(flagged.contains("<polygon") && flagged.contains(">SDA<"));
    }

    #[test]
    fn page_has_structure_and_shapes() {
        let mut line = Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(10.0, 10.0), Pt::new(20.0, 10.0)],
        );
        line.line_width = 0.5;
        let page = Page {
            name: "1".into(),
            parts: vec![Part::new(vec![line], None)],
            board: None,
        };
        let svg = Svg::page(Size(420.0, 297.0), &page, None, 0, 1, &HashSet::new());
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("<svg"));
        assert!(svg.contains("viewBox=\"0 0 420.000 297.000\""));
        assert!(svg.contains("<polyline"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn text_symbols_are_utf8_and_escaped() {
        let mut label = Primitive::new(PrimitiveKind::Text, vec![Pt::new(50.0, 50.0)]);
        label.text = "10µF & 5<6 Ω".into();
        let page = Page {
            name: "1".into(),
            parts: vec![Part::new(vec![label], None)],
            board: None,
        };
        let svg = Svg::page(Size(100.0, 100.0), &page, None, 0, 1, &HashSet::new());
        assert!(svg.contains("<text"));
        assert!(svg.contains("10µF &amp; 5&lt;6 Ω"));
    }

    #[test]
    fn references_are_bold_and_values_lighter() {
        let ink = RGBA {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let (font, c) = label_look(Some(LabelField::Reference), ink);
        assert_eq!((font.weight, c.a), (600, 1.0));
        let (font, c) = label_look(Some(LabelField::Value), ink);
        assert_eq!((font.weight, c.a), (400, QUIET_LABEL));
        assert_eq!(label_look(None, ink).1.a, 1.0);
        assert_eq!(Font::mono(1.0).family, Font::MONO);
    }
}
