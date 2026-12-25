//! SVG export: a schematic page as a standalone vector file, drawn by
//! [`crate::plot`].
//!
//! The model is millimetres with y increasing up, while SVG's y increases down,
//! so every point is flipped with `sheet_h - y`. Text is emitted as real UTF-8
//! `<text>` so symbols like `Ω` and `µ` render without a font backend.

use std::collections::HashSet;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, Page, Size, TitleBlock, RGBA};
use crate::plot::{plot_page, Anchor, Face, Plotter, Text};

pub struct Svg;

impl Svg {
    /// Page `index` of `drawing` as an SVG document, as it's exported: with
    /// hop-overs when the drawing has them on. `None` past the last page.
    pub fn drawing_page(drawing: &Drawing, index: usize) -> Option<String> {
        let page = drawing.pages.get(index)?;
        let hopped = drawing.hop_overs.then(|| crate::hops::with_hops(page));
        Some(Self::page(
            drawing.sheet_size,
            hopped.as_ref().unwrap_or(page),
            drawing.title_block.as_ref(),
            index,
            drawing.pages.len(),
            &drawing.off_page_nets(),
        ))
    }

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
        let mut writer = SvgWriter { out, sheet_h: h };
        plot_page(
            &mut writer,
            sheet,
            page,
            title,
            page_index,
            page_count,
            off_page,
        );
        let mut out = writer.out;
        out.push_str("</svg>\n");
        out
    }
}

/// SVG elements written into `out` for a sheet `sheet_h` high.
struct SvgWriter {
    out: String,
    sheet_h: f64,
}

impl SvgWriter {
    fn fy(&self, y: f64) -> f64 {
        self.sheet_h - y
    }

    fn points_attr(&self, pts: &[Pt]) -> String {
        pts.iter()
            .map(|p| format!("{},{}", num(p.x), num(self.fy(p.y))))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// ` stroke-dasharray="…"` for `dashes`, or nothing for a solid line.
fn dash_attr(dashes: &[f64]) -> String {
    if dashes.is_empty() {
        return String::new();
    }
    let list = dashes
        .iter()
        .map(|v| format!("{}", (v * 1000.0).round() / 1000.0))
        .collect::<Vec<_>>()
        .join(" ");
    format!(" stroke-dasharray=\"{list}\"")
}

impl Plotter for SvgWriter {
    fn line(&mut self, pts: &[Pt], closed: bool, color: RGBA, width: f64, dashes: &[f64]) {
        if pts.len() < 2 {
            return;
        }
        let tag = if closed { "polygon" } else { "polyline" };
        let element = format!(
            "<{tag} points=\"{}\" fill=\"none\"{} stroke=\"{}\" stroke-opacity=\"{}\" \
             stroke-width=\"{}\"/>\n",
            self.points_attr(pts),
            dash_attr(dashes),
            hex(color),
            opacity(color),
            num(width),
        );
        self.out.push_str(&element);
    }

    fn fill(&mut self, pts: &[Pt], color: RGBA) {
        if pts.len() < 3 {
            return;
        }
        let element = format!(
            "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"{}\" stroke=\"none\"/>\n",
            self.points_attr(pts),
            hex(color),
            opacity(color),
        );
        self.out.push_str(&element);
    }

    fn curve(&mut self, p: [Pt; 4], filled: bool, color: RGBA, width: f64, dashes: &[f64]) {
        let [p0, c1, c2, p3] = p;
        let d = format!(
            "M {} {} C {} {} {} {} {} {}",
            num(p0.x),
            num(self.fy(p0.y)),
            num(c1.x),
            num(self.fy(c1.y)),
            num(c2.x),
            num(self.fy(c2.y)),
            num(p3.x),
            num(self.fy(p3.y)),
        );
        if filled {
            self.out.push_str(&format!(
                "<path d=\"{d} Z\" fill=\"{}\" fill-opacity=\"{}\" stroke=\"none\"/>\n",
                hex(color),
                opacity(color),
            ));
        }
        self.out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\"{} stroke=\"{}\" stroke-opacity=\"{}\" \
             stroke-width=\"{}\"/>\n",
            dash_attr(dashes),
            hex(color),
            opacity(color),
            num(width),
        ));
    }

    fn disc(&mut self, center: Pt, radius: f64, color: RGBA) {
        let element = format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>\n",
            num(center.x),
            num(self.fy(center.y)),
            num(radius),
            hex(color),
            opacity(color),
        );
        self.out.push_str(&element);
    }

    fn rect(&mut self, r: Rect, color: RGBA, width: f64) {
        let element = format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" \
             stroke=\"{}\" stroke-width=\"{}\"/>\n",
            num(r.x),
            num(self.fy(r.max_y())),
            num(r.w),
            num(r.h),
            hex(color),
            num(width),
        );
        self.out.push_str(&element);
    }

    fn text(&mut self, text: &Text) {
        if text.content.is_empty() {
            return;
        }
        let (family, weight) = match text.font.face {
            Face::Sans => ("Inter, Helvetica, Arial, sans-serif", 400),
            Face::Bold => ("Inter, Helvetica, Arial, sans-serif", 600),
            Face::Mono => ("'JetBrains Mono', Menlo, Monaco, monospace", 400),
        };
        let anchor = match text.anchor {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
        };
        let (x, y) = (num(text.at.x), num(self.fy(text.at.y)));
        // SVG turns clockwise with y down; the model turns anticlockwise.
        let turn = if text.rotation.abs() > 1e-9 {
            format!(
                " transform=\"rotate({} {x} {y})\"",
                num(-text.rotation.to_degrees())
            )
        } else {
            String::new()
        };
        let element = format!(
            "<text{turn} x=\"{x}\" y=\"{y}\" font-family=\"{family}\" font-weight=\"{weight}\" \
             font-size=\"{}\" text-anchor=\"{anchor}\" dominant-baseline=\"central\" \
             fill=\"{}\" fill-opacity=\"{}\">{}</text>\n",
            num(text.font.size),
            hex(text.color),
            opacity(text.color),
            escape(text.content),
        );
        self.out.push_str(&element);
    }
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
    use crate::model::{Part, Primitive, PrimitiveKind};

    #[test]
    fn plain_labels_are_inline_and_off_page_ones_are_flags() {
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(50.0, 50.0)]);
        label.text = "SDA".to_string();
        let page = Page {
            name: "1".into(),
            parts: vec![Part::new(vec![label], None)],
            board: None,
            ..Page::default()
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
            ..Page::default()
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
            ..Page::default()
        };
        let svg = Svg::page(Size(100.0, 100.0), &page, None, 0, 1, &HashSet::new());
        assert!(svg.contains("<text"));
        assert!(svg.contains("10µF &amp; 5&lt;6 Ω"));
    }

    #[test]
    fn dashed_lines_carry_their_pattern() {
        assert_eq!(dash_attr(&[]), "");
        assert_eq!(dash_attr(&[1.0, 0.5]), " stroke-dasharray=\"1 0.5\"");
    }
}
