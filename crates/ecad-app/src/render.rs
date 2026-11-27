//! Drawing a page of a schematic with GPUI.
//!
//! The model is in millimetres with y increasing *up* (the Swift view was not
//! flipped), so [`View`] flips y when it maps to the screen. Primitives are
//! stroked/filled with `PathBuilder`; text is shaped with the GPUI text system
//! and drawn as whole strings at their anchor (per-character arc layout and
//! rotation are not reproduced yet).

use ecad_core::primitive::{
    approx_text_size, Arc, NET_LABEL_FONT_SIZE, PIN_FONT_SIZE, TEXT_FONT_SIZE,
};
use ecad_core::{
    Board, BoardPlacement, CopperLayer, Footprint, Page, Primitive, PrimitiveKind, Pt,
    RatsnestLine, Rect, Size, TitleBlock, RGBA,
};
use gpui::*;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Sheet millimetres <-> screen pixels.
#[derive(Copy, Clone, Debug)]
pub struct View {
    /// Pixels per millimetre.
    pub zoom: f32,
    /// Screen position of the sheet's (0, 0) corner.
    pub ox: f32,
    pub oy: f32,
    /// Sheet height in millimetres (for the y flip).
    pub sheet_h: f32,
}

impl View {
    /// A model point in screen pixels (y flipped).
    pub fn sp(&self, p: Pt) -> Point<Pixels> {
        point(
            px(self.ox + p.x as f32 * self.zoom),
            px(self.oy + (self.sheet_h - p.y as f32) * self.zoom),
        )
    }

    pub fn len(&self, mm: f64) -> f32 {
        mm as f32 * self.zoom
    }
}

/// What the canvas highlights on top of the drawing.
#[derive(Default)]
/// The in-place text editor overlaid on a label.
pub struct EditOverlay {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub size_px: f32,
}

pub struct Overlay {
    pub selection: HashSet<Uuid>,
    pub hover: Option<Uuid>,
    pub band: Option<(Pt, Pt)>,
    pub handles: Vec<Pt>,
    pub wire: Option<Vec<Pt>>,
    pub wire_cursor: Option<Pt>,
    pub edit: Option<EditOverlay>,
    pub issues: Vec<(Pt, bool)>,
}

const SELECT: Rgba = Rgba {
    r: 0.0,
    g: 0.45,
    b: 1.0,
    a: 1.0,
};

const HOVER: Rgba = Rgba {
    r: 0.35,
    g: 0.65,
    b: 1.0,
    a: 1.0,
};

const INK: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

fn gray(v: f32) -> Rgba {
    Rgba {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

fn to_gpui(c: RGBA) -> Rgba {
    Rgba {
        r: c.r as f32,
        g: c.g as f32,
        b: c.b as f32,
        a: c.a as f32,
    }
}

/// Draw a whole page: paper, grid, border, title block, parts, junctions.
#[allow(clippy::too_many_arguments)]
pub fn paint_page(
    view: &View,
    sheet: Size,
    page: &Page,
    page_index: usize,
    page_count: usize,
    title: Option<&TitleBlock>,
    display_name: &str,
    junctions: &[Pt],
    overlay: &Overlay,
    window: &mut Window,
    cx: &mut App,
) {
    draw_grid(view, sheet, window);
    draw_border(view, sheet, window);
    draw_title_block(
        view,
        sheet,
        page,
        page_index,
        page_count,
        title,
        display_name,
        window,
        cx,
    );

    for part in &page.parts {
        for item in &part.items {
            // Light ink from the old navy sheet would vanish on white.
            let color = if item.color.luminance() > 0.7 {
                INK
            } else {
                to_gpui(item.color)
            };
            draw_primitive(item, color, view, window, cx);
        }
    }

    for p in junctions {
        fill_circle(view.sp(*p), view.len(1.0), INK, window);
    }

    draw_overlay(view, page, overlay, window, cx);
}

fn draw_overlay(view: &View, page: &Page, overlay: &Overlay, window: &mut Window, cx: &mut App) {
    for part in &page.parts {
        if overlay.selection.contains(&part.id) {
            let b = part.bounds().inset(1.0);
            fill_rect_model(view, b, Rgba { a: 0.06, ..SELECT }, window);
            stroke_rect_model(view, b, 1.5, Rgba { a: 0.9, ..SELECT }, window);
        } else if overlay.hover == Some(part.id) {
            let b = part.bounds().inset(1.0);
            stroke_rect_model(view, b, 1.0, Rgba { a: 0.8, ..HOVER }, window);
        }
    }
    // Control points of selected primitives.
    for handle in &overlay.handles {
        let center = view.sp(*handle);
        fill_circle(
            center,
            3.0,
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            window,
        );
        stroke_circle(center, 3.0, 1.0, Rgba { a: 0.9, ..SELECT }, window);
    }

    if let Some((a, b)) = overlay.band {
        let r = Rect::from_corners(a, b);
        fill_rect_model(view, r, Rgba { a: 0.08, ..SELECT }, window);
        stroke_rect_model(view, r, 1.0, Rgba { a: 0.7, ..SELECT }, window);
    }

    // The wire being drawn.
    if let Some(points) = &overlay.wire {
        stroke_poly(
            points,
            false,
            1.5,
            Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.6,
            },
            view,
            window,
        );
    }
    if let Some(cursor) = overlay.wire_cursor {
        fill_circle(
            view.sp(cursor),
            2.0,
            Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.6,
            },
            window,
        );
    }

    // The in-place text editor.
    if let Some(edit) = &overlay.edit {
        let bounds = Bounds::new(point(px(edit.x), px(edit.y)), size(px(edit.w), px(edit.h)));
        window.paint_quad(fill(
            bounds,
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        ));
        stroke_screen_rect(
            edit.x,
            edit.y,
            edit.w,
            edit.h,
            1.0,
            Rgba { a: 0.9, ..SELECT },
            window,
        );
        draw_text_left(
            &edit.text,
            point(px(edit.x + 3.0), px(edit.y + edit.h / 2.0)),
            edit.size_px,
            INK,
            window,
            cx,
        );
        let width = approx_text_size(&edit.text, edit.size_px as f64).0 as f32;
        let caret = edit.x + 3.0 + width + 1.0;
        stroke_screen_line(
            caret,
            edit.y + 3.0,
            caret,
            edit.y + edit.h - 3.0,
            1.0,
            INK,
            window,
        );
    }

    // Design-check rings: red for errors, orange for warnings.
    for (point, error) in &overlay.issues {
        let center = view.sp(*point);
        let color = if *error {
            Rgba {
                r: 0.85,
                g: 0.20,
                b: 0.20,
                a: 1.0,
            }
        } else {
            Rgba {
                r: 0.95,
                g: 0.55,
                b: 0.10,
                a: 1.0,
            }
        };
        fill_circle(center, 7.0, Rgba { a: 0.18, ..color }, window);
        stroke_circle(center, 7.0, 2.0, color, window);
    }
}

fn stroke_rect_model(view: &View, r: Rect, width: f32, color: Rgba, window: &mut Window) {
    let corners = [
        Pt::new(r.x, r.y),
        Pt::new(r.max_x(), r.y),
        Pt::new(r.max_x(), r.max_y()),
        Pt::new(r.x, r.max_y()),
    ];
    stroke_poly(&corners, true, width, color, view, window);
}

fn fill_rect_model(view: &View, r: Rect, color: Rgba, window: &mut Window) {
    let corners = [
        Pt::new(r.x, r.y),
        Pt::new(r.max_x(), r.y),
        Pt::new(r.max_x(), r.max_y()),
        Pt::new(r.x, r.max_y()),
    ];
    fill_poly(&corners, color, view, window);
}

fn stroke_screen_rect(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    width: f32,
    color: Rgba,
    window: &mut Window,
) {
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(point(px(x), px(y)));
    pb.line_to(point(px(x + w), px(y)));
    pb.line_to(point(px(x + w), px(y + h)));
    pb.line_to(point(px(x), px(y + h)));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn stroke_screen_line(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    color: Rgba,
    window: &mut Window,
) {
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(point(px(x0), px(y0)));
    pb.line_to(point(px(x1), px(y1)));
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn stroke_circle(center: Point<Pixels>, radius: f32, width: f32, color: Rgba, window: &mut Window) {
    let cx: f32 = center.x.into();
    let cy: f32 = center.y.into();
    let steps = 16;
    let mut pb = PathBuilder::stroke(px(width));
    for k in 0..=steps {
        let a = k as f32 / steps as f32 * std::f32::consts::TAU;
        let p = point(px(cx + radius * a.cos()), px(cy + radius * a.sin()));
        if k == 0 {
            pb.move_to(p);
        } else {
            pb.line_to(p);
        }
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

// MARK: - Sheet furniture

fn draw_grid(view: &View, sheet: Size, window: &mut Window) {
    let dot = 1.5f32;
    let columns = (sheet.0 / 10.0).floor() as i32;
    let rows = (sheet.1 / 10.0).floor() as i32;
    let mut path = PathBuilder::fill();
    for i in 0..=columns {
        for j in 0..=rows {
            let center = view.sp(Pt::new(i as f64 * 10.0, j as f64 * 10.0));
            let cx: f32 = center.x.into();
            let cy: f32 = center.y.into();
            let r = dot / 2.0;
            path.move_to(point(px(cx - r), px(cy - r)));
            path.line_to(point(px(cx + r), px(cy - r)));
            path.line_to(point(px(cx + r), px(cy + r)));
            path.line_to(point(px(cx - r), px(cy + r)));
            path.close();
        }
    }
    if let Ok(p) = path.build() {
        window.paint_path(p, gray(0.6));
    }
}

fn draw_border(view: &View, sheet: Size, window: &mut Window) {
    let corners = [
        Pt::new(0.0, 0.0),
        Pt::new(sheet.0, 0.0),
        Pt::new(sheet.0, sheet.1),
        Pt::new(0.0, sheet.1),
    ];
    stroke_poly(&corners, true, 1.0, gray(0.55), view, window);
}

#[allow(clippy::too_many_arguments)]
/// A cell of the drawing's title block.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TitleCell {
    Title,
    Page,
    Revision,
    Date,
    Author,
    Company,
    SheetNumber,
}

const TITLE_BLOCK_W: f64 = 130.0;
const TITLE_BLOCK_H: f64 = 30.0;

fn title_origin(sheet: Size) -> Pt {
    Pt::new(sheet.0 - 5.0 - TITLE_BLOCK_W, 5.0)
}

/// The rectangle (sheet millimetres, y up) of one title-block cell.
pub fn title_cell(sheet: Size, cell: TitleCell) -> Rect {
    let o = title_origin(sheet);
    let (x, y, w, h) = match cell {
        TitleCell::Title => (0.0, 16.0, TITLE_BLOCK_W, TITLE_BLOCK_H - 16.0),
        TitleCell::Page => (0.0, 8.0, 60.0, 8.0),
        TitleCell::Revision => (60.0, 8.0, 25.0, 8.0),
        TitleCell::Date => (85.0, 8.0, 45.0, 8.0),
        TitleCell::Author => (0.0, 0.0, 45.0, 8.0),
        TitleCell::Company => (45.0, 0.0, 45.0, 8.0),
        TitleCell::SheetNumber => (90.0, 0.0, 40.0, 8.0),
    };
    Rect::new(o.x + x, o.y + y, w, h)
}

/// Which title-block cell a sheet point falls in, if any.
pub fn title_cell_at(sheet: Size, p: Pt) -> Option<TitleCell> {
    const CELLS: [TitleCell; 7] = [
        TitleCell::Title,
        TitleCell::Page,
        TitleCell::Revision,
        TitleCell::Date,
        TitleCell::Author,
        TitleCell::Company,
        TitleCell::SheetNumber,
    ];
    CELLS.into_iter().find(|&cell| {
        let r = title_cell(sheet, cell);
        p.x >= r.x && p.x <= r.max_x() && p.y >= r.y && p.y <= r.max_y()
    })
}

fn draw_title_block(
    view: &View,
    sheet: Size,
    page: &Page,
    page_index: usize,
    page_count: usize,
    title: Option<&TitleBlock>,
    display_name: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let block = title.cloned().unwrap_or_default();
    let o = title_origin(sheet);
    let ink = gray(0.1);
    let line = 0.35f32;

    let outline = [
        Pt::new(o.x, o.y),
        Pt::new(o.x + TITLE_BLOCK_W, o.y),
        Pt::new(o.x + TITLE_BLOCK_W, o.y + TITLE_BLOCK_H),
        Pt::new(o.x, o.y + TITLE_BLOCK_H),
    ];
    stroke_poly(&outline, true, line, ink, view, window);
    for y in [o.y + 8.0, o.y + 16.0] {
        stroke_poly(
            &[Pt::new(o.x, y), Pt::new(o.x + TITLE_BLOCK_W, y)],
            false,
            line,
            ink,
            view,
            window,
        );
    }
    // Middle row: page | revision | date.
    for dx in [60.0, 85.0] {
        stroke_poly(
            &[Pt::new(o.x + dx, o.y + 8.0), Pt::new(o.x + dx, o.y + 16.0)],
            false,
            line,
            ink,
            view,
            window,
        );
    }
    // Bottom row: author | company | sheet number.
    for dx in [45.0, 90.0] {
        stroke_poly(
            &[Pt::new(o.x + dx, o.y), Pt::new(o.x + dx, o.y + 8.0)],
            false,
            line,
            ink,
            view,
            window,
        );
    }

    let title_value = if block.title.is_empty() {
        display_name.to_string()
    } else {
        block.title.clone()
    };
    let sheet_label = format!("{} of {}", page_index + 1, page_count);

    let cells: [(TitleCell, &str, f64); 7] = [
        (TitleCell::Title, title_value.as_str(), 6.0),
        (TitleCell::Page, page.name.as_str(), 3.5),
        (TitleCell::Revision, block.revision.as_str(), 3.5),
        (TitleCell::Date, block.date.as_str(), 3.5),
        (TitleCell::Author, block.author.as_str(), 3.5),
        (TitleCell::Company, block.company.as_str(), 3.5),
        (TitleCell::SheetNumber, sheet_label.as_str(), 3.5),
    ];
    for (cell, text, size) in cells {
        if text.is_empty() {
            continue;
        }
        let r = title_cell(sheet, cell);
        draw_text_left(
            text,
            view.sp(Pt::new(r.x + 1.5, r.y + size / 2.0)),
            (size as f32) * view.zoom,
            ink,
            window,
            cx,
        );
    }
}

// MARK: - Primitives

fn draw_primitive(p: &Primitive, color: Rgba, view: &View, window: &mut Window, cx: &mut App) {
    let width = view.len(p.line_width).max(1.0);
    match p.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            stroke_poly(&p.points, false, width, color, view, window);
        }
        PrimitiveKind::Rectangle => {
            if p.filled && p.can_fill() {
                fill_poly(&p.points, color, view, window);
            }
            stroke_poly(&p.points, true, width, color, view, window);
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => match p.arc() {
            Some(a) => {
                let pts = sample_arc(&a, 96);
                if p.filled && a.is_full_circle() {
                    fill_poly(&pts, color, view, window);
                }
                stroke_poly(&pts, a.is_full_circle(), width, color, view, window);
            }
            None => stroke_poly(&p.points, false, width, color, view, window),
        },
        PrimitiveKind::Bezier => {
            if p.points.len() >= 4 {
                if p.filled {
                    fill_bezier(&p.points, color, view, window);
                }
                stroke_bezier(&p.points, width, color, view, window);
            }
        }
        PrimitiveKind::Pin => {
            for (a, b) in p.pin_segments() {
                stroke_poly(&[a, b], false, width, color, view, window);
            }
            let dir = Pt::polar(1.0, p.angle);
            let length = p.radius.max(1.0);
            let mid = p.points[0] + dir * (length / 2.0);
            draw_text_centered(
                &p.number.to_string(),
                view.sp(mid),
                (PIN_FONT_SIZE as f32) * view.zoom,
                color,
                window,
                cx,
            );
            if !p.text.is_empty() && p.name_hidden != Some(true) {
                let end = p.points[0] + dir * length;
                let name_width = approx_text_size(&p.text, PIN_FONT_SIZE).0;
                let center = end + dir * (1.5 + name_width / 2.0);
                draw_text_centered(
                    &p.text,
                    view.sp(center),
                    (PIN_FONT_SIZE as f32) * view.zoom,
                    color,
                    window,
                    cx,
                );
            }
        }
        PrimitiveKind::Text => {
            let center = if p.radius < 0.5 {
                p.points[0]
            } else {
                p.text_anchor()
            };
            draw_text_centered(
                &p.text,
                view.sp(center),
                (TEXT_FONT_SIZE as f32) * view.zoom,
                color,
                window,
                cx,
            );
        }
        PrimitiveKind::NetLabel => draw_net_label(p, color, width, view, window, cx),
    }
}

fn draw_net_label(
    p: &Primitive,
    color: Rgba,
    width: f32,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let size_px = (NET_LABEL_FONT_SIZE as f32) * view.zoom;
    if let Some(symbol) = p.net_symbol() {
        for (a, b) in &symbol.segments {
            stroke_poly(&[*a, *b], false, width, color, view, window);
        }
        for shape in &symbol.solid {
            fill_poly(shape, color, view, window);
        }
        let height = approx_text_size(&p.text, NET_LABEL_FONT_SIZE).1;
        let center = p.points[0] + symbol.axis * (symbol.text_distance + 1.0 + height / 2.0);
        draw_text_centered(&p.text, view.sp(center), size_px, color, window, cx);
        return;
    }
    // Plain label: an underline running away from the attachment point.
    let dir = Pt::new((-p.angle).cos(), (-p.angle).sin());
    let length = p.net_label_length();
    let a = p.points[0];
    let b = a + dir * length;
    stroke_poly(&[a, b], false, width, color, view, window);
    let up = Pt::new(-dir.y, dir.x);
    let center = a + dir * (length / 2.0) + up * 3.0;
    draw_text_centered(&p.text, view.sp(center), size_px, color, window, cx);
}

// MARK: - Path helpers

fn stroke_poly(pts: &[Pt], close: bool, width: f32, color: Rgba, view: &View, window: &mut Window) {
    if pts.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(view.sp(pts[0]));
    for p in &pts[1..] {
        pb.line_to(view.sp(*p));
    }
    if close {
        pb.close();
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn fill_poly(pts: &[Pt], color: Rgba, view: &View, window: &mut Window) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::fill();
    pb.move_to(view.sp(pts[0]));
    for p in &pts[1..] {
        pb.line_to(view.sp(*p));
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn stroke_bezier(pts: &[Pt], width: f32, color: Rgba, view: &View, window: &mut Window) {
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(view.sp(pts[0]));
    pb.cubic_bezier_to(view.sp(pts[3]), view.sp(pts[1]), view.sp(pts[2]));
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn fill_bezier(pts: &[Pt], color: Rgba, view: &View, window: &mut Window) {
    let mut pb = PathBuilder::fill();
    pb.move_to(view.sp(pts[0]));
    pb.cubic_bezier_to(view.sp(pts[3]), view.sp(pts[1]), view.sp(pts[2]));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn fill_circle(center: Point<Pixels>, radius: f32, color: Rgba, window: &mut Window) {
    let cx: f32 = center.x.into();
    let cy: f32 = center.y.into();
    let steps = 16;
    let mut pb = PathBuilder::fill();
    for k in 0..steps {
        let a = k as f32 / steps as f32 * std::f32::consts::TAU;
        let p = point(px(cx + radius * a.cos()), px(cy + radius * a.sin()));
        if k == 0 {
            pb.move_to(p);
        } else {
            pb.line_to(p);
        }
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn sample_arc(a: &Arc, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let ang = a.start + a.sweep * (k as f64 / steps as f64);
            a.center + Pt::polar(a.radius, ang)
        })
        .collect()
}

// MARK: - Text

fn text_run(text: &str, color: Hsla) -> TextRun {
    TextRun {
        len: text.len(),
        font: gpui::font(".SystemUIFont"),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn draw_text_centered(
    text: &str,
    center: Point<Pixels>,
    size_px: f32,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() || size_px < 2.0 {
        return;
    }
    let run = text_run(text, color.into());
    let layout =
        window
            .text_system()
            .layout_line(text, px(size_px), std::slice::from_ref(&run), None);
    let width: f32 = layout.width.into();
    let ascent: f32 = layout.ascent.into();
    let descent: f32 = layout.descent.into();
    let line_height = (ascent + descent).max(size_px);
    let cx_f: f32 = center.x.into();
    let cy_f: f32 = center.y.into();
    let origin = point(px(cx_f - width / 2.0), px(cy_f - line_height / 2.0));
    let shared: SharedString = text.to_string().into();
    let shaped =
        window
            .text_system()
            .shape_line(shared, px(size_px), std::slice::from_ref(&run), None);
    let _ = shaped.paint(origin, px(line_height), window, cx);
}

fn draw_text_left(
    text: &str,
    left: Point<Pixels>,
    size_px: f32,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() || size_px < 2.0 {
        return;
    }
    let run = text_run(text, color.into());
    let lx: f32 = left.x.into();
    let ly: f32 = left.y.into();
    let origin = point(px(lx), px(ly - size_px / 2.0));
    let shared: SharedString = text.to_string().into();
    let shaped =
        window
            .text_system()
            .shape_line(shared, px(size_px), std::slice::from_ref(&run), None);
    let _ = shaped.paint(origin, px(size_px), window, cx);
}

// MARK: - Board

/// Board millimetres <-> sheet millimetres (a uniform scale about `origin`).
#[derive(Copy, Clone)]
struct BoardToSheet {
    origin: Pt,
    scale: f64,
}

impl BoardToSheet {
    fn pt(&self, p: Pt) -> Pt {
        Pt::new(
            self.origin.x + p.x * self.scale,
            self.origin.y + p.y * self.scale,
        )
    }
}

fn layer_color(layer: CopperLayer) -> Rgba {
    match layer {
        CopperLayer::Top => Rgba {
            r: 0.85,
            g: 0.20,
            b: 0.20,
            a: 0.85,
        },
        CopperLayer::Inner1 => Rgba {
            r: 0.20,
            g: 0.60,
            b: 0.30,
            a: 0.75,
        },
        CopperLayer::Inner2 => Rgba {
            r: 0.65,
            g: 0.35,
            b: 0.75,
            a: 0.75,
        },
        CopperLayer::Bottom => Rgba {
            r: 0.20,
            g: 0.40,
            b: 0.85,
            a: 0.75,
        },
    }
}

// MARK: - Icons

/// A toolbar icon, drawn in code on a 24×24 grid (y up, like the Swift icons).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Icon {
    Select,
    Wire,
    ZoomIn,
    ZoomOut,
    Fit,
    Pan,
    Library,
    Details,
    Check,
    Title,
    Board,
    Text,
    Line,
    Rectangle,
    Circle2,
    Circle3,
    Arc2,
    Arc3,
    Bezier,
    Pin,
    NetLabel,
}

impl Icon {
    pub fn for_kind(kind: PrimitiveKind) -> Icon {
        match kind {
            PrimitiveKind::Text => Icon::Text,
            PrimitiveKind::Line => Icon::Line,
            PrimitiveKind::Rectangle => Icon::Rectangle,
            PrimitiveKind::Circle2pt => Icon::Circle2,
            PrimitiveKind::Circle3pt => Icon::Circle3,
            PrimitiveKind::Arc2pt => Icon::Arc2,
            PrimitiveKind::Arc3pt => Icon::Arc3,
            PrimitiveKind::Bezier => Icon::Bezier,
            PrimitiveKind::Pin => Icon::Pin,
            PrimitiveKind::Wire => Icon::Wire,
            PrimitiveKind::NetLabel => Icon::NetLabel,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Icon::Select => "Select",
            Icon::Wire => "Wire",
            Icon::ZoomIn => "Zoom In",
            Icon::ZoomOut => "Zoom Out",
            Icon::Fit => "Zoom to Fit",
            Icon::Pan => "Pan (drag the sheet)",
            Icon::Library => "Library",
            Icon::Details => "Part Details",
            Icon::Check => "Check Design",
            Icon::Title => "Title Block",
            Icon::Board => "Board",
            Icon::Text => "Text",
            Icon::Line => "Line",
            Icon::Rectangle => "Rectangle",
            Icon::Circle2 => "Circle (2 points)",
            Icon::Circle3 => "Circle (3 points)",
            Icon::Arc2 => "Arc (2 points)",
            Icon::Arc3 => "Arc (3 points)",
            Icon::Bezier => "Curve",
            Icon::Pin => "Pin",
            Icon::NetLabel => "Net Label",
        }
    }
}

/// Maps 24×24 icon coordinates (y up) onto the screen.
#[derive(Copy, Clone)]
struct IconSpace {
    left: f32,
    top: f32,
    s: f32,
}

impl IconSpace {
    fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            px(self.left + x * self.s),
            px(self.top + (24.0 - y) * self.s),
        )
    }
}

fn icon_line(pb: &mut PathBuilder, sp: &IconSpace, a: (f32, f32), b: (f32, f32)) {
    pb.move_to(sp.pt(a.0, a.1));
    pb.line_to(sp.pt(b.0, b.1));
}

fn icon_poly(pb: &mut PathBuilder, sp: &IconSpace, pts: &[(f32, f32)], close: bool) {
    for (i, p) in pts.iter().enumerate() {
        let q = sp.pt(p.0, p.1);
        if i == 0 {
            pb.move_to(q);
        } else {
            pb.line_to(q);
        }
    }
    if close {
        pb.close();
    }
}

fn icon_arc(pb: &mut PathBuilder, sp: &IconSpace, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
    let steps = 30;
    for k in 0..=steps {
        let a = a0 + (a1 - a0) * k as f32 / steps as f32;
        let q = sp.pt(cx + r * a.cos(), cy + r * a.sin());
        if k == 0 {
            pb.move_to(q);
        } else {
            pb.line_to(q);
        }
    }
}

fn icon_dot(fill: &mut PathBuilder, center: Point<Pixels>, r: f32) {
    let cx: f32 = center.x.into();
    let cy: f32 = center.y.into();
    let steps = 12;
    for k in 0..steps {
        let a = k as f32 / steps as f32 * std::f32::consts::TAU;
        let p = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
        if k == 0 {
            fill.move_to(p);
        } else {
            fill.line_to(p);
        }
    }
    fill.close();
}

/// Draw `icon` centred in `bounds`.
pub fn paint_icon(
    icon: Icon,
    bounds: Bounds<Pixels>,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    let s = w.min(h) / 24.0;
    let sp = IconSpace {
        left: ox + (w - 24.0 * s) / 2.0,
        top: oy + (h - 24.0 * s) / 2.0,
        s,
    };
    let stroke = (1.6 * s).max(1.0);
    let dot_r = 1.9 * s;
    let pi = std::f32::consts::PI;

    let mut stroke_pb = PathBuilder::stroke(px(stroke));
    let mut fill_pb = PathBuilder::fill();

    match icon {
        Icon::Select => {
            icon_poly(
                &mut fill_pb,
                &sp,
                &[
                    (7.0, 21.0),
                    (7.0, 5.0),
                    (11.0, 9.0),
                    (14.0, 3.5),
                    (17.0, 5.0),
                    (14.0, 10.5),
                    (19.0, 10.5),
                ],
                true,
            );
        }
        Icon::Wire => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(3.0, 6.0), (13.0, 6.0), (13.0, 18.0), (21.0, 18.0)],
                false,
            );
            icon_dot(&mut fill_pb, sp.pt(3.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(13.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(21.0, 18.0), dot_r);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            icon_arc(
                &mut stroke_pb,
                &sp,
                10.0,
                14.0,
                6.0,
                0.0,
                std::f32::consts::TAU,
            );
            icon_line(&mut stroke_pb, &sp, (14.2, 9.8), (20.0, 4.0));
            icon_line(&mut stroke_pb, &sp, (7.0, 14.0), (13.0, 14.0));
            if icon == Icon::ZoomIn {
                icon_line(&mut stroke_pb, &sp, (10.0, 11.0), (10.0, 17.0));
            }
        }
        Icon::Fit => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(4.0, 9.0), (4.0, 5.0), (8.0, 5.0)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(16.0, 5.0), (20.0, 5.0), (20.0, 9.0)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(20.0, 15.0), (20.0, 19.0), (16.0, 19.0)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(8.0, 19.0), (4.0, 19.0), (4.0, 15.0)],
                false,
            );
        }
        Icon::Pan => {
            icon_line(&mut stroke_pb, &sp, (12.0, 5.0), (12.0, 19.0));
            icon_line(&mut stroke_pb, &sp, (5.0, 12.0), (19.0, 12.0));
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(9.5, 16.5), (12.0, 19.0), (14.5, 16.5)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(9.5, 7.5), (12.0, 5.0), (14.5, 7.5)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(16.5, 9.5), (19.0, 12.0), (16.5, 14.5)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(7.5, 9.5), (5.0, 12.0), (7.5, 14.5)],
                false,
            );
        }
        Icon::Library => {
            icon_poly(&mut stroke_pb, &sp, &[(4.5, 6.0), (4.5, 19.0)], false);
            icon_poly(&mut stroke_pb, &sp, &[(9.5, 4.0), (9.5, 20.0)], false);
            icon_poly(&mut stroke_pb, &sp, &[(14.5, 6.0), (14.5, 19.0)], false);
            icon_poly(&mut stroke_pb, &sp, &[(19.0, 7.0), (17.5, 20.5)], false);
        }
        Icon::Details => {
            icon_line(&mut stroke_pb, &sp, (5.0, 17.0), (19.0, 17.0));
            icon_line(&mut stroke_pb, &sp, (5.0, 12.0), (19.0, 12.0));
            icon_line(&mut stroke_pb, &sp, (5.0, 7.0), (19.0, 7.0));
        }
        Icon::Check => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(5.0, 12.5), (10.0, 7.0), (19.0, 18.0)],
                false,
            );
        }
        Icon::Title => {
            icon_line(&mut stroke_pb, &sp, (5.0, 18.0), (19.0, 18.0));
            icon_line(&mut stroke_pb, &sp, (12.0, 18.0), (12.0, 6.0));
        }
        Icon::Board => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(5.0, 6.0), (19.0, 6.0), (19.0, 18.0), (5.0, 18.0)],
                true,
            );
            for y in [9.5f32, 14.5] {
                icon_line(&mut stroke_pb, &sp, (3.0, y), (5.0, y));
                icon_line(&mut stroke_pb, &sp, (19.0, y), (21.0, y));
            }
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(9.0, 10.5), (15.0, 10.5), (15.0, 13.5), (9.0, 13.5)],
                true,
            );
        }
        Icon::Text => {
            draw_text_centered("Aa", sp.pt(12.0, 12.0), 14.0 * s, color, window, cx);
        }
        Icon::Line => {
            icon_line(&mut stroke_pb, &sp, (4.0, 5.0), (20.0, 19.0));
            icon_dot(&mut fill_pb, sp.pt(4.0, 5.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(20.0, 19.0), dot_r);
        }
        Icon::Rectangle => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(4.5, 6.5), (19.5, 6.5), (19.5, 17.5), (4.5, 17.5)],
                true,
            );
        }
        Icon::Circle2 => {
            icon_arc(
                &mut stroke_pb,
                &sp,
                12.0,
                12.0,
                8.0,
                0.0,
                std::f32::consts::TAU,
            );
            icon_dot(&mut fill_pb, sp.pt(12.0, 12.0), dot_r);
            let a = std::f32::consts::FRAC_PI_4;
            icon_dot(
                &mut fill_pb,
                sp.pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin()),
                dot_r,
            );
        }
        Icon::Circle3 => {
            icon_arc(
                &mut stroke_pb,
                &sp,
                12.0,
                12.0,
                8.0,
                0.0,
                std::f32::consts::TAU,
            );
            for a in [pi * 5.0 / 6.0, pi / 6.0, pi * 3.0 / 2.0] {
                icon_dot(
                    &mut fill_pb,
                    sp.pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin()),
                    dot_r,
                );
            }
        }
        Icon::Arc2 => {
            icon_arc(&mut stroke_pb, &sp, 6.0, 6.0, 13.0, 0.0, pi / 2.0);
            icon_dot(&mut fill_pb, sp.pt(6.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(19.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(6.0, 19.0), dot_r);
        }
        Icon::Arc3 => {
            icon_arc(&mut stroke_pb, &sp, 12.0, 7.0, 9.0, 0.0, pi);
            icon_dot(&mut fill_pb, sp.pt(3.0, 7.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(12.0, 16.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(21.0, 7.0), dot_r);
        }
        Icon::Bezier => {
            stroke_pb.move_to(sp.pt(3.0, 8.0));
            stroke_pb.cubic_bezier_to(sp.pt(21.0, 16.0), sp.pt(9.0, 23.0), sp.pt(15.0, 1.0));
            icon_dot(&mut fill_pb, sp.pt(3.0, 8.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(21.0, 16.0), dot_r);
        }
        Icon::Pin => {
            icon_line(&mut stroke_pb, &sp, (4.0, 12.0), (9.0, 12.0));
            icon_line(&mut stroke_pb, &sp, (15.0, 12.0), (21.0, 12.0));
            icon_dot(&mut fill_pb, sp.pt(4.0, 12.0), dot_r);
            draw_text_centered("1", sp.pt(12.0, 12.0), 9.0 * s, color, window, cx);
        }
        Icon::NetLabel => {
            icon_line(&mut stroke_pb, &sp, (3.0, 7.0), (21.0, 7.0));
            icon_dot(&mut fill_pb, sp.pt(3.0, 7.0), dot_r);
            draw_text_centered("NET", sp.pt(13.0, 12.0), 7.5 * s, color, window, cx);
        }
    }

    if let Ok(path) = stroke_pb.build() {
        window.paint_path(path, color);
    }
    if let Ok(path) = fill_pb.build() {
        window.paint_path(path, color);
    }
}

/// The PCB box on the sheet: area panel, board shape, footprints, tracks, vias.
/// Extra board state drawn on top: selection, hover and the routing preview.
pub struct BoardOverlay<'a> {
    pub selection: &'a HashSet<Uuid>,
    pub hover: Option<Uuid>,
    /// The track being routed, in board millimetres (already including the
    /// cursor), drawn faintly on `route_layer`.
    pub route: Option<&'a [Pt]>,
    pub route_layer: CopperLayer,
    /// The snapped cursor, drawn as a cross while routing.
    pub route_cursor: Option<Pt>,
    /// Connections still to route, drawn as the ratsnest.
    pub ratsnest: &'a [RatsnestLine],
}

pub fn paint_board(
    view: &View,
    board: &Board,
    footprints: &HashMap<String, Footprint>,
    references: &HashMap<Uuid, String>,
    overlay: &BoardOverlay,
    window: &mut Window,
    cx: &mut App,
) {
    let bs = BoardToSheet {
        origin: board.origin,
        scale: board.scale,
    };

    // The area panel the board sits in.
    let frame = board.frame();
    fill_rect_model(
        view,
        frame,
        Rgba {
            r: 0.94,
            g: 0.955,
            b: 0.98,
            a: 1.0,
        },
        window,
    );
    stroke_rect_model(
        view,
        frame,
        1.0,
        Rgba {
            r: 0.55,
            g: 0.65,
            b: 0.78,
            a: 1.0,
        },
        window,
    );

    // The board shape: a pale solder-mask green.
    let outline: Vec<Pt> = board.outline.iter().map(|p| bs.pt(*p)).collect();
    if outline.len() >= 3 {
        fill_poly(
            &outline,
            Rgba {
                r: 0.90,
                g: 0.95,
                b: 0.86,
                a: 1.0,
            },
            view,
            window,
        );
        stroke_poly(
            &outline,
            true,
            1.0,
            Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            view,
            window,
        );
    }

    // Corner handles for reshaping the outline.
    for corner in &board.outline {
        let c = view.sp(bs.pt(*corner));
        fill_circle(
            c,
            3.0,
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            window,
        );
        stroke_circle(
            c,
            3.0,
            1.0,
            Rgba {
                r: 0.0,
                g: 0.48,
                b: 1.0,
                a: 0.9,
            },
            window,
        );
    }

    // Copper zones (fills), faint on their layer.
    for layer in board.layers() {
        for zone in &board.zones {
            if zone.layer != layer {
                continue;
            }
            let mut color = layer_color(layer);
            color.a = 0.22;
            fill_poly(&outline, color, view, window);
        }
    }

    // Lower copper layers first, the top layer last.
    for layer in board.layers().into_iter().rev() {
        if layer == CopperLayer::Top {
            continue;
        }
        draw_board_tracks(view, board, layer, bs, overlay.selection, window);
    }

    // Footprints: silkscreen, pads, and a reference label in the middle.
    for placement in &board.placements {
        let Some(footprint) = footprints.get(&placement.footprint) else {
            continue;
        };
        let world = footprint.placed_bounds(placement);
        let corner_a = bs.pt(Pt::new(world.x, world.y));
        let corner_b = bs.pt(Pt::new(world.max_x(), world.max_y()));
        let halo = Rect::from_corners(corner_a, corner_b).inset(0.5);
        if overlay.selection.contains(&placement.id) {
            fill_rect_model(
                view,
                halo,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.22,
                },
                window,
            );
        } else if overlay.hover == Some(placement.id) {
            stroke_rect_model(
                view,
                halo,
                1.0,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.5,
                },
                window,
            );
        }
        for item in &footprint.silk {
            draw_silk(item, placement, bs, board.scale, view, window);
        }
        for pad in &footprint.pads {
            let pts: Vec<Pt> = pad
                .outline(32)
                .into_iter()
                .map(|p| bs.pt(placement.world(p)))
                .collect();
            let color = if placement.is_bottom() && pad.drill.is_none() {
                Rgba {
                    r: 0.20,
                    g: 0.40,
                    b: 0.85,
                    a: 0.75,
                }
            } else {
                Rgba {
                    r: 0.80,
                    g: 0.45,
                    b: 0.20,
                    a: 1.0,
                }
            };
            fill_poly(&pts, color, view, window);
            if let Some(drill) = pad.drill {
                let center = bs.pt(placement.world(pad.center));
                let r = view.len(drill * board.scale / 2.0).max(0.5);
                fill_circle(
                    view.sp(center),
                    r,
                    Rgba {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                    window,
                );
            }
        }

        if let Some(reference) = references.get(&placement.part) {
            let center = world.center();
            let size_mm = (world.w.min(world.h) * 0.45).clamp(0.8, 1.5);
            let size_px = view.len(size_mm * board.scale).max(6.0);
            draw_text_centered(
                reference,
                view.sp(bs.pt(center)),
                size_px,
                Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                window,
                cx,
            );
        }
    }

    // Top copper, then vias on top of everything.
    draw_board_tracks(view, board, CopperLayer::Top, bs, overlay.selection, window);
    for via in &board.vias {
        let center = bs.pt(via.at);
        let r = view.len(via.diameter * board.scale / 2.0).max(1.0);
        if overlay.selection.contains(&via.id) {
            fill_circle(
                view.sp(center),
                r + 4.0,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.4,
                },
                window,
            );
        }
        fill_circle(
            view.sp(center),
            r,
            Rgba {
                r: 0.55,
                g: 0.55,
                b: 0.55,
                a: 1.0,
            },
            window,
        );
        let d = view.len(via.drill * board.scale / 2.0).max(0.5);
        fill_circle(
            view.sp(center),
            d,
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            window,
        );
    }

    // The ratsnest: connections still to route.
    for line in overlay.ratsnest {
        let a = bs.pt(line.from);
        let b = bs.pt(line.to);
        stroke_poly(
            &[a, b],
            false,
            1.0,
            Rgba {
                r: 0.0,
                g: 0.45,
                b: 1.0,
                a: 0.8,
            },
            view,
            window,
        );
    }

    // The track being routed, faint on its layer, with a cross at the cursor.
    if let Some(route) = overlay.route {
        if route.len() >= 2 {
            let pts: Vec<Pt> = route.iter().map(|p| bs.pt(*p)).collect();
            let width = view.len(board.track_width * board.scale).max(1.0);
            let mut color = layer_color(overlay.route_layer);
            color.a = 0.5;
            stroke_poly(&pts, false, width, color, view, window);
        }
    }
    if let Some(cursor) = overlay.route_cursor {
        let center = view.sp(bs.pt(cursor));
        let x: f32 = center.x.into();
        let y: f32 = center.y.into();
        let r = 8.0;
        let color = layer_color(overlay.route_layer);
        stroke_screen_line(x - r, y, x + r, y, 1.0, color, window);
        stroke_screen_line(x, y - r, x, y + r, 1.0, color, window);
    }
}

fn draw_board_tracks(
    view: &View,
    board: &Board,
    layer: CopperLayer,
    bs: BoardToSheet,
    selection: &HashSet<Uuid>,
    window: &mut Window,
) {
    for track in &board.tracks {
        if track.layer != layer || track.points.len() < 2 {
            continue;
        }
        let pts: Vec<Pt> = track.points.iter().map(|p| bs.pt(*p)).collect();
        let width = view.len(track.width * board.scale).max(1.0);
        if selection.contains(&track.id) {
            stroke_poly(
                &pts,
                false,
                width + 6.0,
                Rgba {
                    r: 0.0,
                    g: 0.48,
                    b: 1.0,
                    a: 0.4,
                },
                view,
                window,
            );
        }
        stroke_poly(&pts, false, width, layer_color(layer), view, window);
    }
}

fn draw_silk(
    item: &Primitive,
    placement: &BoardPlacement,
    bs: BoardToSheet,
    scale: f64,
    view: &View,
    window: &mut Window,
) {
    let width = view.len(item.line_width * scale).max(0.6);
    let color = Rgba {
        r: 0.30,
        g: 0.30,
        b: 0.30,
        a: 1.0,
    };
    let tf = |p: Pt| bs.pt(placement.world(p));
    match item.kind {
        PrimitiveKind::Line | PrimitiveKind::Wire => {
            if item.points.len() >= 2 {
                let pts: Vec<Pt> = item.points.iter().map(|p| tf(*p)).collect();
                stroke_poly(&pts, false, width, color, view, window);
            }
        }
        PrimitiveKind::Rectangle => {
            if item.points.len() >= 2 {
                let pts: Vec<Pt> = item.points.iter().map(|p| tf(*p)).collect();
                stroke_poly(&pts, true, width, color, view, window);
            }
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => {
            if let Some(arc) = item.arc() {
                let pts: Vec<Pt> = sample_arc(&arc, 64).into_iter().map(tf).collect();
                stroke_poly(&pts, arc.is_full_circle(), width, color, view, window);
            }
        }
        PrimitiveKind::Bezier => {
            if item.points.len() >= 4 {
                let pts: Vec<Pt> = item.points.iter().take(4).map(|p| tf(*p)).collect();
                stroke_bezier(&pts, width, color, view, window);
            }
        }
        _ => {}
    }
}
