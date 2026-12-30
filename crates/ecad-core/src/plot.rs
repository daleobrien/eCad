//! Drawing a schematic page for export, the same way for every format: the
//! sheet's border, the title block, then each part's drawing, labels and
//! pins as on screen (a part's reference bold, its other labels lighter, pin
//! names and numbers monospaced; plain net labels whose net is on another
//! page as flags). A format implements [`Plotter`]; SVG ([`crate::svg`]) and
//! PDF ([`crate::pdf`]) do.
//!
//! Everything is in sheet millimetres with y up, as in the model.

use std::collections::HashSet;

use crate::geometry::{Pt, Rect};
use crate::model::{LabelField, Page, Primitive, PrimitiveKind, Size, TitleBlock, RGBA};
use crate::primitive::{approx_text_size, Arc, NET_LABEL_FONT_SIZE, PIN_FONT_SIZE, TEXT_FONT_SIZE};
use crate::text_layout::{flag_label, inline_label_piece, Piece};

/// How strongly a part's value, name and footprint are drawn beside its
/// reference.
pub const QUIET_LABEL: f64 = 0.55;

/// The title block, mirroring the app's on-screen layout.
const TITLE_W: f64 = 130.0;
const TITLE_H: f64 = 30.0;
const TITLE_MARGIN: f64 = 5.0;

const BLACK: RGBA = RGBA {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
/// Title block text, its lines, and the sheet's border.
const LABEL: RGBA = RGBA {
    r: 0.1,
    g: 0.1,
    b: 0.1,
    a: 1.0,
};
const RULE: RGBA = RGBA {
    r: 0.102,
    g: 0.102,
    b: 0.102,
    a: 1.0,
};
const BORDER: RGBA = RGBA {
    r: 0.549,
    g: 0.549,
    b: 0.549,
    a: 1.0,
};

/// A typeface: plain, bold (a part's reference) or monospaced (pins).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Face {
    Sans,
    Bold,
    Mono,
}

/// How a run of text is set: its face and size in millimetres.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Font {
    pub size: f64,
    pub face: Face,
}

impl Font {
    pub fn sans(size: f64) -> Font {
        Font {
            size,
            face: Face::Sans,
        }
    }

    pub fn bold(size: f64) -> Font {
        Font {
            size,
            face: Face::Bold,
        }
    }

    pub fn mono(size: f64) -> Font {
        Font {
            size,
            face: Face::Mono,
        }
    }
}

/// Where a run of text sits horizontally on its point: starting there, or
/// centred on it. It's always centred vertically.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
}

/// One run of text: anchored at `at`, turned `rotation` radians
/// anticlockwise about it.
#[derive(Copy, Clone, Debug)]
pub struct Text<'a> {
    pub at: Pt,
    pub font: Font,
    pub anchor: Anchor,
    pub content: &'a str,
    pub color: RGBA,
    pub rotation: f64,
}

/// What an export format draws with, in sheet millimetres, y up.
pub trait Plotter {
    /// A line through `pts`, back to the start if `closed`, `width` wide;
    /// dashed by `dashes` (lengths on, off, on…), or solid when empty.
    fn line(&mut self, pts: &[Pt], closed: bool, color: RGBA, width: f64, dashes: &[f64]);
    /// The inside of the polygon `pts`.
    fn fill(&mut self, pts: &[Pt], color: RGBA);
    /// A cubic Bézier curve, its inside filled first if `filled`.
    fn curve(&mut self, p: [Pt; 4], filled: bool, color: RGBA, width: f64, dashes: &[f64]);
    /// A solid round dot.
    fn disc(&mut self, center: Pt, radius: f64, color: RGBA);
    /// A rectangle's outline.
    fn rect(&mut self, r: Rect, color: RGBA, width: f64);
    /// A run of text.
    fn text(&mut self, text: &Text);
}

/// The face and colour of a text primitive: a part's reference bold, its
/// other labels lighter, other text as it is.
pub fn label_look(field: Option<LabelField>, c: RGBA) -> (Font, RGBA) {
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

/// Draw a whole page (border, title block, parts) of a drawing whose sheets
/// are `sheet` in size. Plain net labels whose net is in `off_page` (see
/// [`Drawing::off_page_nets`](crate::model::Drawing::off_page_nets)) are
/// drawn as flags.
pub fn plot_page(
    plotter: &mut dyn Plotter,
    sheet: Size,
    page: &Page,
    title: Option<&TitleBlock>,
    page_index: usize,
    page_count: usize,
    off_page: &HashSet<String>,
) {
    plotter.rect(Rect::new(0.0, 0.0, sheet.0, sheet.1), BORDER, 0.35);
    title_block(plotter, sheet, page, title, (page_index, page_count));
    for part in &page.parts {
        for item in part.visible_items() {
            let flagged = item.kind == PrimitiveKind::NetLabel
                && item.net_symbol().is_none()
                && off_page.contains(item.text.trim());
            if flagged {
                let width = item.line_width.max(0.05);
                flag(plotter, item, visible(item.color), width);
            } else {
                primitive(plotter, item);
            }
        }
    }
}

/// The title block in the sheet's bottom-right corner. `place` is the page's
/// index and the page count.
fn title_block(
    plotter: &mut dyn Plotter,
    sheet: Size,
    page: &Page,
    title: Option<&TitleBlock>,
    place: (usize, usize),
) {
    let block = title.cloned().unwrap_or_default();
    let x0 = sheet.0 - TITLE_MARGIN - TITLE_W;
    let y0 = TITLE_MARGIN;
    let sheet_label = format!("{} of {}", place.0 + 1, place.1);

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
        let (rx, ry) = (x0 + dx, y0 + dy);
        plotter.rect(Rect::new(rx, ry, dw, dh), RULE, 0.35);
        if !content.is_empty() {
            plotter.text(&Text {
                at: Pt::new(rx + 1.5, ry + dh / 2.0),
                font: Font::sans(size),
                anchor: Anchor::Start,
                content: &content,
                color: LABEL,
                rotation: 0.0,
            });
        }
    }
}

/// Text centred on `at`, level.
fn centred(at: Pt, font: Font, content: &str, color: RGBA) -> Text<'_> {
    Text {
        at,
        font,
        anchor: Anchor::Middle,
        content,
        color,
        rotation: 0.0,
    }
}

fn primitive(plotter: &mut dyn Plotter, p: &Primitive) {
    let c = visible(p.color);
    let w = p.line_width.max(0.05);
    let dashes = if p.can_style() {
        p.line_style.pattern(w)
    } else {
        Vec::new()
    };
    match p.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            plotter.line(&p.points, false, c, w, &dashes);
        }
        PrimitiveKind::Rectangle => {
            if p.filled && p.can_fill() {
                plotter.fill(&p.points, c);
            }
            plotter.line(&p.points, true, c, w, &dashes);
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => match p.arc() {
            Some(a) => {
                let pts = sample_arc(&a, 96);
                if p.filled && a.is_full_circle() {
                    plotter.fill(&pts, c);
                }
                plotter.line(&pts, a.is_full_circle(), c, w, &dashes);
            }
            None => plotter.line(&p.points, false, c, w, &dashes),
        },
        PrimitiveKind::Bezier => {
            if let [p0, c1, c2, p3, ..] = p.points[..] {
                plotter.curve([p0, c1, c2, p3], p.filled, c, w, &dashes);
            }
        }
        PrimitiveKind::Pin => pin(plotter, p, c, w),
        PrimitiveKind::Text => {
            let center = if p.radius < 0.5 {
                p.points[0]
            } else {
                p.text_anchor()
            };
            let (font, c) = label_look(p.field, c);
            // Straight text turns with its angle, as on screen.
            let rotation = if p.is_straight_text() {
                crate::geometry::Geometry::readable(-p.angle)
            } else {
                0.0
            };
            plotter.text(&Text {
                rotation,
                ..centred(center, font, &p.text, c)
            });
        }
        PrimitiveKind::NetLabel => net_label(plotter, p, c, w),
        PrimitiveKind::Bus => {
            plotter.line(&p.points, false, c, w, &[]);
            let name = p.text.trim();
            if p.points.len() >= 2 && !name.is_empty() {
                let at = crate::bus::name_centre(&p.points, name);
                plotter.text(&centred(at, Font::sans(NET_LABEL_FONT_SIZE), name, c));
            }
        }
    }
}

/// A pin: its line (broken for its number), a ✕ if left open, its number
/// and its name.
fn pin(plotter: &mut dyn Plotter, p: &Primitive, c: RGBA, w: f64) {
    for (a, b) in p.pin_segments() {
        plotter.line(&[a, b], false, c, w, &[]);
    }
    for (a, b) in crate::no_connect::marker(p).into_iter().flatten() {
        plotter.line(&[a, b], false, c, w, &[]);
    }
    let dir = Pt::polar(1.0, p.angle);
    let length = p.radius.max(1.0);
    let font = Font::mono(PIN_FONT_SIZE);
    if p.shows_pin_number() {
        let number = p.number.to_string();
        let mid = p.points[0] + dir * (length / 2.0);
        plotter.text(&centred(mid, font, &number, c));
    }
    if p.shows_pin_name() {
        let end = p.points[0] + dir * length;
        let name_width = approx_text_size(&p.text, PIN_FONT_SIZE).0;
        let center = end + dir * (1.5 + name_width / 2.0);
        plotter.text(&centred(center, font, &p.text, c));
    }
}

fn net_label(plotter: &mut dyn Plotter, p: &Primitive, c: RGBA, w: f64) {
    if let Some(sym) = p.net_symbol() {
        for (a, b) in &sym.segments {
            plotter.line(&[*a, *b], false, c, w, &[]);
        }
        for shape in &sym.solid {
            plotter.fill(shape, c);
        }
        let height = approx_text_size(&p.text, NET_LABEL_FONT_SIZE).1;
        let center = p.points[0] + sym.axis * (sym.text_distance + 1.0 + height / 2.0);
        let font = Font::sans(NET_LABEL_FONT_SIZE);
        plotter.text(&centred(center, font, &p.text, c));
        return;
    }
    // Plain label: a dot where the wire ends, and the name inline after it.
    let a = p.points[0];
    plotter.disc(a, 0.75, c);
    let width = approx_text_size(&p.text, NET_LABEL_FONT_SIZE).0;
    let piece = inline_label_piece(&p.text, width, a, p.angle);
    turned_text(plotter, &piece, c);
}

/// An off-page net label: a flag pointing at the wire, the name inside.
fn flag(plotter: &mut dyn Plotter, p: &Primitive, c: RGBA, w: f64) {
    let size = approx_text_size(&p.text, NET_LABEL_FONT_SIZE);
    let (outline, piece) = flag_label(&p.text, size.0, size.1, p.points[0], p.angle);
    plotter.line(&outline, true, c, w, &[]);
    turned_text(plotter, &piece, c);
}

/// A piece of label text, centred and turned as it is on screen.
fn turned_text(plotter: &mut dyn Plotter, piece: &Piece, c: RGBA) {
    plotter.text(&Text {
        rotation: piece.rotation,
        ..centred(
            piece.center,
            Font::sans(NET_LABEL_FONT_SIZE),
            &piece.text,
            c,
        )
    });
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_bold_and_values_lighter() {
        let ink = BLACK;
        let (font, c) = label_look(Some(LabelField::Reference), ink);
        assert_eq!((font.face, c.a), (Face::Bold, 1.0));
        let (font, c) = label_look(Some(LabelField::Value), ink);
        assert_eq!((font.face, c.a), (Face::Sans, QUIET_LABEL));
        assert_eq!(label_look(None, ink).1.a, 1.0);
    }
}
