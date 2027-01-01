//! PDF export: every page of a drawing, one sheet to a PDF page at its real
//! size, drawn by [`crate::plot`] as vectors.
//!
//! The PDF is written by hand (it needs little): one content stream per
//! page, compressed, and the three standard fonts every PDF reader has
//! (Helvetica, Helvetica-Bold and Courier), so nothing is embedded. Text is
//! encoded as WinAnsi, which covers Latin text and µ, °, ± and the like; Ω,
//! which it lacks, is written "Ohm", and other characters it lacks as "?".
//! See-through colours are mixed with white, as on paper.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write as _;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, Page, Size, TitleBlock, RGBA};
use crate::plot::{plot_page, Anchor, Face, Plotter, Text};

/// Points per millimetre.
const PT_PER_MM: f64 = 72.0 / 25.4;
/// How far below a run of text's middle its baseline is, in ems.
const BASELINE_DROP: f64 = 0.35;
/// The width of Helvetica's printable ASCII characters (space to ~), in
/// thousandths of an em.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

pub struct Pdf;

impl Pdf {
    /// Every page of `drawing`, in order, as one PDF document.
    pub fn drawing(drawing: &Drawing) -> Vec<u8> {
        let off_page = drawing.off_page_nets();
        let count = drawing.pages.len();
        let contents: Vec<String> = drawing
            .pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                let hopped = drawing.hop_overs.then(|| crate::hops::with_hops(page));
                page_content(
                    drawing.sheet_size,
                    hopped.as_ref().unwrap_or(page),
                    drawing.title_block.as_ref(),
                    (index, count),
                    &off_page,
                )
            })
            .collect();
        document(drawing.sheet_size, &contents)
    }
}

/// The drawing operators for one page. `place` is the page's index and the
/// page count.
fn page_content(
    sheet: Size,
    page: &Page,
    title: Option<&TitleBlock>,
    place: (usize, usize),
    off_page: &HashSet<String>,
) -> String {
    let mut writer = PdfWriter::default();
    // Millimetres, y up from the bottom-left, as in the model; round ends
    // and joins.
    let _ = writeln!(
        writer.ops,
        "q {k} 0 0 {k} 0 0 cm 1 J 1 j",
        k = num(PT_PER_MM)
    );
    plot_page(&mut writer, sheet, page, title, place.0, place.1, off_page);
    writer.ops.push_str("Q\n");
    writer.ops
}

/// A PDF of `contents`, one page each, every page `sheet` in size.
fn document(sheet: Size, contents: &[String]) -> Vec<u8> {
    let (w, h) = (num(sheet.0 * PT_PER_MM), num(sheet.1 * PT_PER_MM));
    // Objects 1 to 5 are the catalog, the page tree and the fonts; then a
    // page and its content stream for each page.
    let pages: Vec<usize> = (0..contents.len()).map(|i| 6 + 2 * i).collect();
    let kids = pages
        .iter()
        .map(|n| format!("{n} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes(),
        font("Helvetica"),
        font("Helvetica-Bold"),
        font("Courier"),
    ];
    for (i, content) in contents.iter().enumerate() {
        let stream = compress(content.as_bytes());
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources \
                 << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {} 0 R >>",
                7 + 2 * i
            )
            .into_bytes(),
        );
        let mut object = format!(
            "<< /Length {} /Filter /FlateDecode >>\nstream\n",
            stream.len()
        )
        .into_bytes();
        object.extend_from_slice(&stream);
        object.extend_from_slice(b"\nendstream");
        objects.push(object);
    }

    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(table, "{offset:010} 00000 n ");
    }
    let _ = writeln!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
        objects.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

/// A standard font, which every PDF reader has.
fn font(name: &str) -> Vec<u8> {
    format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")
        .into_bytes()
}

fn compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    // Writing to a Vec can't fail.
    let _ = encoder.write_all(data);
    encoder.finish().unwrap_or_default()
}

/// `text` in WinAnsi bytes: Latin-1 as it is, a few typographic marks, Ω as
/// "Ohm", and "?" for anything else.
fn win_ansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let code = ch as u32;
        match ch {
            ' '..='~' => out.push(code as u8),
            '\u{a0}'..='\u{ff}' => out.push(code as u8),
            '€' => out.push(0x80),
            '…' => out.push(0x85),
            '•' => out.push(0x95),
            '–' => out.push(0x96),
            '—' => out.push(0x97),
            '‘' => out.push(0x91),
            '’' => out.push(0x92),
            '“' => out.push(0x93),
            '”' => out.push(0x94),
            'Ω' => out.extend_from_slice(b"Ohm"),
            _ => out.push(b'?'),
        }
    }
    out
}

/// How wide WinAnsi `bytes` are set in `face`, in ems.
fn text_width(bytes: &[u8], face: Face) -> f64 {
    let thousandths: u32 = bytes
        .iter()
        .map(|&b| match face {
            Face::Mono => 600,
            _ => match b {
                32..=126 => u32::from(HELVETICA[usize::from(b - 32)]),
                _ => 556,
            },
        })
        .sum();
    // Bold is a little wider than plain Helvetica.
    let widen = if face == Face::Bold { 1.05 } else { 1.0 };
    f64::from(thousandths) / 1000.0 * widen
}

/// `bytes` as a PDF string literal.
fn literal(bytes: &[u8]) -> String {
    let mut out = String::from("(");
    for &b in bytes {
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            32..=126 => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push(')');
    out
}

/// `c` as it prints on white paper: see-through colours mixed with white.
fn on_paper(c: RGBA) -> (f64, f64, f64) {
    let a = c.a.clamp(0.0, 1.0);
    let mix = |v: f64| v.clamp(0.0, 1.0) * a + (1.0 - a);
    (mix(c.r), mix(c.g), mix(c.b))
}

fn num(n: f64) -> String {
    let text = format!("{n:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// PDF drawing operators, collected into `ops`.
#[derive(Default)]
struct PdfWriter {
    ops: String,
}

impl PdfWriter {
    fn stroke_style(&mut self, color: RGBA, width: f64, dashes: &[f64]) {
        let (r, g, b) = on_paper(color);
        let pattern = dashes.iter().map(|d| num(*d)).collect::<Vec<_>>().join(" ");
        let _ = writeln!(
            self.ops,
            "{} {} {} RG {} w [{pattern}] 0 d",
            num(r),
            num(g),
            num(b),
            num(width)
        );
    }

    fn fill_style(&mut self, color: RGBA) {
        let (r, g, b) = on_paper(color);
        let _ = writeln!(self.ops, "{} {} {} rg", num(r), num(g), num(b));
    }

    fn path(&mut self, pts: &[Pt], closed: bool) {
        for (i, p) in pts.iter().enumerate() {
            let op = if i == 0 { "m" } else { "l" };
            let _ = writeln!(self.ops, "{} {} {op}", num(p.x), num(p.y));
        }
        if closed {
            self.ops.push_str("h\n");
        }
    }

    fn bezier(&mut self, p: [Pt; 4]) {
        let [p0, c1, c2, p3] = p;
        let _ = writeln!(
            self.ops,
            "{} {} m {} {} {} {} {} {} c",
            num(p0.x),
            num(p0.y),
            num(c1.x),
            num(c1.y),
            num(c2.x),
            num(c2.y),
            num(p3.x),
            num(p3.y)
        );
    }
}

impl Plotter for PdfWriter {
    fn line(&mut self, pts: &[Pt], closed: bool, color: RGBA, width: f64, dashes: &[f64]) {
        if pts.len() < 2 {
            return;
        }
        self.stroke_style(color, width, dashes);
        self.path(pts, closed);
        self.ops.push_str("S\n");
    }

    fn fill(&mut self, pts: &[Pt], color: RGBA) {
        if pts.len() < 3 {
            return;
        }
        self.fill_style(color);
        self.path(pts, true);
        self.ops.push_str("f\n");
    }

    fn curve(&mut self, p: [Pt; 4], filled: bool, color: RGBA, width: f64, dashes: &[f64]) {
        if filled {
            self.fill_style(color);
            self.bezier(p);
            self.ops.push_str("h f\n");
        }
        self.stroke_style(color, width, dashes);
        self.bezier(p);
        self.ops.push_str("S\n");
    }

    fn disc(&mut self, center: Pt, radius: f64, color: RGBA) {
        // Four quarter-circle curves.
        const K: f64 = 0.552_284_75;
        let (x, y, r) = (center.x, center.y, radius);
        let at = |dx: f64, dy: f64| Pt::new(x + dx * r, y + dy * r);
        self.fill_style(color);
        let quarters = [
            [at(1.0, 0.0), at(1.0, K), at(K, 1.0), at(0.0, 1.0)],
            [at(0.0, 1.0), at(-K, 1.0), at(-1.0, K), at(-1.0, 0.0)],
            [at(-1.0, 0.0), at(-1.0, -K), at(-K, -1.0), at(0.0, -1.0)],
            [at(0.0, -1.0), at(K, -1.0), at(1.0, -K), at(1.0, 0.0)],
        ];
        let start = quarters[0][0];
        let _ = writeln!(self.ops, "{} {} m", num(start.x), num(start.y));
        for [_, c1, c2, end] in quarters {
            let _ = writeln!(
                self.ops,
                "{} {} {} {} {} {} c",
                num(c1.x),
                num(c1.y),
                num(c2.x),
                num(c2.y),
                num(end.x),
                num(end.y)
            );
        }
        self.ops.push_str("h f\n");
    }

    fn rect(&mut self, r: Rect, color: RGBA, width: f64) {
        self.stroke_style(color, width, &[]);
        let _ = writeln!(
            self.ops,
            "{} {} {} {} re S",
            num(r.x),
            num(r.y),
            num(r.w),
            num(r.h)
        );
    }

    fn text(&mut self, text: &Text) {
        if text.content.is_empty() {
            return;
        }
        let bytes = win_ansi(text.content);
        let size = text.font.size;
        let width = text_width(&bytes, text.font.face) * size;
        // From the anchor to where the baseline starts, then turned.
        let dx = match text.anchor {
            Anchor::Start => 0.0,
            Anchor::Middle => -width / 2.0,
        };
        let dy = -BASELINE_DROP * size;
        let (sin, cos) = text.rotation.sin_cos();
        let origin = Pt::new(
            text.at.x + dx * cos - dy * sin,
            text.at.y + dx * sin + dy * cos,
        );
        let font = match text.font.face {
            Face::Sans => "F1",
            Face::Bold => "F2",
            Face::Mono => "F3",
        };
        self.fill_style(text.color);
        let _ = writeln!(
            self.ops,
            "BT /{font} {} Tf {} {} {} {} {} {} Tm {} Tj ET",
            num(size),
            num(cos),
            num(sin),
            num(-sin),
            num(cos),
            num(origin.x),
            num(origin.y),
            literal(&bytes)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Part, Primitive, PrimitiveKind};

    fn drawing(pages: usize) -> Drawing {
        let mut label = Primitive::new(PrimitiveKind::Text, vec![Pt::new(50.0, 50.0)]);
        label.text = "10µF (C1)".into();
        let page = |n: usize| Page {
            name: n.to_string(),
            parts: vec![Part::new(vec![label.clone()], None)],
            board: None,
            ..Page::default()
        };
        Drawing {
            pages: (1..=pages).map(page).collect(),
            ..Drawing::default()
        }
    }

    #[test]
    fn every_page_is_a_pdf_page_and_the_table_points_at_each_object() {
        let pdf = Pdf::drawing(&drawing(2));
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 2"));
        // Each cross-reference entry points at its object.
        let start = text.find("xref\n").unwrap();
        let entries: Vec<usize> = text[start..]
            .lines()
            .skip(3)
            .take_while(|line| line.ends_with(" n "))
            .map(|line| line[..10].parse().unwrap())
            .collect();
        assert_eq!(entries.len(), 5 + 2 * 2);
        for (i, offset) in entries.iter().enumerate() {
            let header = format!("{} 0 obj", i + 1);
            assert!(pdf[*offset..].starts_with(header.as_bytes()));
        }
    }

    #[test]
    fn text_is_win_ansi_and_escaped() {
        assert_eq!(win_ansi("10µF"), b"10\xb5F");
        assert_eq!(win_ansi("4k7 Ω"), b"4k7 Ohm");
        assert_eq!(literal(b"(a)\\\xb5"), "(\\(a\\)\\\\\\265)");
    }

    #[test]
    fn widths_follow_the_font() {
        let plain = text_width(b"Wi", Face::Sans);
        assert!((plain - 1.166).abs() < 1e-9);
        assert!(text_width(b"Wi", Face::Bold) > plain);
        assert!((text_width(b"Wi", Face::Mono) - 1.2).abs() < 1e-9);
    }

    #[test]
    fn see_through_colours_print_lighter() {
        let grey = RGBA {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        assert_eq!(on_paper(grey), (0.5, 0.5, 0.5));
        assert_eq!(num(1.5), "1.5");
        assert_eq!(num(2.0), "2");
        assert_eq!(num(-0.0001), "0");
    }
}
