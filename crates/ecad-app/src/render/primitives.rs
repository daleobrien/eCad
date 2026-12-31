use super::*;

pub(crate) fn to_gpui(c: RGBA) -> Rgba {
    Rgba {
        r: c.r as f32,
        g: c.g as f32,
        b: c.b as f32,
        a: c.a as f32,
    }
}

pub(crate) fn draw_overlay(
    view: &View,
    overlay: &Overlay,
    colours: &SheetColours,
    window: &mut Window,
    cx: &mut App,
) {
    let wire_preview = Rgba {
        a: canvas::WIRE_PREVIEW,
        ..colours.wire
    };
    // Selected and hovered parts are drawn bolder and blue by `paint_page`,
    // rather than boxed. Control points of selected primitives.
    for handle in &overlay.handles {
        let center = view.sp(*handle);
        fill_circle(center, 3.0, canvas::WHITE, window);
        stroke_circle(center, 3.0, 1.0, Rgba { a: 0.9, ..SELECT }, window);
    }

    if let Some((a, b)) = overlay.band {
        let r = Rect::from_corners(a, b);
        fill_rect_model(view, r, Rgba { a: 0.08, ..SELECT }, window);
        stroke_rect_model(view, r, 1.0, Rgba { a: 0.7, ..SELECT }, window);
    }

    // The wire being drawn.
    if let Some(points) = &overlay.wire {
        let width = if overlay.wire_bus {
            view.len(ecad_core::bus::WIDTH).max(3.0)
        } else {
            1.5
        };
        stroke_track(points, width, wire_preview, view, window);
    }
    if let Some(cursor) = overlay.wire_cursor {
        fill_circle(view.sp(cursor), 2.0, wire_preview, window);
    }

    if let Some(tip) = &overlay.bus_tip {
        draw_bus_tip(view, tip, window, cx);
    }

    // The in-place text editor.
    if let Some(edit) = &overlay.edit {
        // On the sheet, as the sheet is; a box like the panels', as they are.
        let (ink, picked) = if edit.boxed || !colours.is_dark() {
            (INK, canvas::EDIT_SELECTION)
        } else {
            (colours.reference, Rgba { a: 0.45, ..SELECT })
        };
        let bounds = Bounds::new(point(px(edit.x), px(edit.y)), size(px(edit.w), px(edit.h)));
        let left = edit.text_left();
        if edit.boxed {
            window.paint_quad(
                fill(bounds, rgb(palette::EDITING_BG))
                    .corner_radii(px(ui::FIELD_RADIUS))
                    .border_widths(px(1.0))
                    .border_color(rgb(palette::BORDER_LIGHT)),
            );
        } else {
            window.paint_quad(fill(bounds, colours.paper));
            stroke_screen_rect(
                edit.x,
                edit.y,
                edit.w,
                edit.h,
                1.0,
                Rgba { a: 0.9, ..SELECT },
                window,
            );
        }
        // The text is laid out once; the caret and selection go at the
        // letters' real positions in that layout.
        let run = text_run(&edit.text, ink.into());
        let line = window.text_system().shape_line(
            SharedString::from(edit.text.clone()),
            px(edit.size_px),
            std::slice::from_ref(&run),
            None,
        );
        let at = |index: usize| -> f32 { line.x_for_index(index).into() };
        if let Some((start, end)) = edit.selection {
            let from = left + at(start);
            let to = left + at(end);
            window.paint_quad(fill(
                Bounds::new(
                    point(px(from), px(edit.y + 3.0)),
                    size(px(to - from), px(edit.h - 6.0)),
                ),
                picked,
            ));
        }
        let top = edit.y + edit.h / 2.0 - edit.size_px / 2.0;
        let _ = line.paint(
            point(px(left), px(top)),
            px(edit.size_px),
            gpui::TextAlign::Left,
            None,
            window,
            cx,
        );
        if edit.caret_on {
            let caret = left + at(edit.caret);
            stroke_screen_line(
                caret,
                edit.y + 3.0,
                caret,
                edit.y + edit.h - 3.0,
                1.0,
                ink,
                window,
            );
        }
    }

    // Design-check rings: red for errors, orange for warnings.
    for (point, error) in &overlay.issues {
        let center = view.sp(*point);
        let color = if *error {
            canvas::ISSUE_ERROR
        } else {
            canvas::ISSUE_WARNING
        };
        fill_circle(center, 7.0, Rgba { a: 0.18, ..color }, window);
        stroke_circle(center, 7.0, 2.0, color, window);
    }
}

pub(crate) fn stroke_rect_model(
    view: &View,
    r: Rect,
    width: f32,
    color: Rgba,
    window: &mut Window,
) {
    let corners = [
        Pt::new(r.x, r.y),
        Pt::new(r.max_x(), r.y),
        Pt::new(r.max_x(), r.max_y()),
        Pt::new(r.x, r.max_y()),
    ];
    stroke_poly(&corners, true, width, color, view, window);
}

pub(crate) fn fill_rect_model(view: &View, r: Rect, color: Rgba, window: &mut Window) {
    let corners = [
        Pt::new(r.x, r.y),
        Pt::new(r.max_x(), r.y),
        Pt::new(r.max_x(), r.max_y()),
        Pt::new(r.x, r.max_y()),
    ];
    fill_poly(&corners, color, view, window);
}

pub(crate) fn stroke_screen_rect(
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

pub(crate) fn stroke_screen_line(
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

pub(crate) fn stroke_circle(
    center: Point<Pixels>,
    radius: f32,
    width: f32,
    color: Rgba,
    window: &mut Window,
) {
    let cx: f32 = center.x.into();
    let cy: f32 = center.y.into();
    let steps = circle_steps(radius);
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

/// The grid's spacing, in millimetres.
const GRID_STEP: f64 = canvas::GRID_STEP;
/// Below this many pixels apart the dots aren't drawn; from it they fade in,
/// full strength by `GRID_CLEAR`.
const GRID_HIDDEN: f32 = canvas::GRID_HIDDEN;
const GRID_CLEAR: f32 = canvas::GRID_CLEAR;

/// How the grid's dots are drawn when they're `spacing` pixels apart: their
/// size and how strongly, fainter and smaller the closer they crowd, and not
/// at all when they would only be a haze.
fn grid_dot_look(spacing: f32) -> Option<(f32, f32)> {
    if spacing < GRID_HIDDEN {
        return None;
    }
    let t = ((spacing - GRID_HIDDEN) / (GRID_CLEAR - GRID_HIDDEN)).min(1.0);
    Some((1.0 + 0.5 * t, 0.25 + 0.45 * t))
}

pub(crate) fn draw_grid(view: &View, sheet: Size, colours: &SheetColours, window: &mut Window) {
    let Some((dot, alpha)) = grid_dot_look(view.len(GRID_STEP)) else {
        return;
    };
    let columns = (sheet.0 / GRID_STEP).floor() as i32;
    let rows = (sheet.1 / GRID_STEP).floor() as i32;
    let mut path = PathBuilder::fill();
    for i in 0..=columns {
        for j in 0..=rows {
            let center = view.sp(Pt::new(i as f64 * GRID_STEP, j as f64 * GRID_STEP));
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
        window.paint_path(
            p,
            Rgba {
                a: alpha,
                ..colours.dot
            },
        );
    }
}

pub(crate) fn draw_border(view: &View, sheet: Size, colours: &SheetColours, window: &mut Window) {
    let corners = [
        Pt::new(0.0, 0.0),
        Pt::new(sheet.0, 0.0),
        Pt::new(sheet.0, sheet.1),
        Pt::new(0.0, sheet.1),
    ];
    stroke_poly(&corners, true, 1.0, colours.border, view, window);
}

pub(crate) fn draw_primitive(
    p: &Primitive,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    draw_primitive_bolder(p, color, 0.0, false, view, window, cx);
}

/// Draw `p` with its lines `extra` pixels thicker, as selected and hovered
/// parts are. A net label that is `off_page` is drawn as a flag.
pub(crate) fn draw_primitive_bolder(
    p: &Primitive,
    color: Rgba,
    extra: f32,
    off_page: bool,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let width = view.len(p.line_width).max(1.0) + extra;
    let style = if p.can_style() {
        p.line_style
    } else {
        LineStyle::Solid
    };
    if !style.is_solid() {
        draw_styled(p, style, color, width, view, window);
        return;
    }
    match p.kind {
        PrimitiveKind::Line => {
            stroke_poly(&p.points, false, width, color, view, window);
        }
        // Drawn piece by piece like a track, so a wire that doubles back or
        // crosses itself draws cleanly.
        PrimitiveKind::Wire => stroke_track(&p.points, width, color, view, window),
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
                let pts = sample_arc(&a, circle_steps(view.len(a.radius)).max(96));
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
            for (a, b) in ecad_core::no_connect::marker(p).into_iter().flatten() {
                stroke_poly(&[a, b], false, width, color, view, window);
            }
            draw_pin_labels(p, color, view, window, cx);
        }
        PrimitiveKind::Text => draw_text_label(p, color, view, window, cx),
        PrimitiveKind::NetLabel => draw_net_label(p, color, width, off_page, view, window, cx),
        PrimitiveKind::Bus => {
            stroke_track(&p.points, width, color, view, window);
            let name = p.text.trim();
            if p.points.len() >= 2 && !name.is_empty() {
                let at = ecad_core::bus::name_centre(&p.points, name);
                let size = view.len(ecad_core::primitive::NET_LABEL_FONT_SIZE);
                draw_text_centered(name, view.sp(at), size, color, window, cx);
            }
        }
    }
}

/// A dashed, dotted or dash-dotted line or shape: any fill as usual, then the
/// outline split into the style's runs.
fn draw_styled(
    p: &Primitive,
    style: LineStyle,
    color: Rgba,
    width: f32,
    view: &View,
    window: &mut Window,
) {
    let (outline, closed) = match p.kind {
        PrimitiveKind::Rectangle => {
            if p.filled {
                fill_poly(&p.points, color, view, window);
            }
            (p.points.clone(), true)
        }
        PrimitiveKind::Bezier => {
            if p.filled && p.points.len() >= 4 {
                fill_bezier(&p.points, color, view, window);
            }
            (bezier_points(&p.points, 64), false)
        }
        PrimitiveKind::Circle2pt
        | PrimitiveKind::Circle3pt
        | PrimitiveKind::Arc2pt
        | PrimitiveKind::Arc3pt => match p.arc() {
            Some(a) => {
                let pts = sample_arc(&a, circle_steps(view.len(a.radius)).max(96));
                if p.filled && a.is_full_circle() {
                    fill_poly(&pts, color, view, window);
                }
                (pts, a.is_full_circle())
            }
            None => (p.points.clone(), false),
        },
        _ => (p.points.clone(), false),
    };
    for run in dash(&outline, closed, &style.pattern(p.line_width)) {
        stroke_poly(&run, false, width, color, view, window);
    }
}

// MARK: - Path helpers

pub(crate) fn stroke_poly(
    pts: &[Pt],
    close: bool,
    width: f32,
    color: Rgba,
    view: &View,
    window: &mut Window,
) {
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

/// Lines drawn with a round pen, as a board's drawing is made: their ends and
/// corners are round, so lines that meet end to end leave no notch. Those of
/// one width and colour are painted together, so faint ones are no darker
/// where they meet.
#[derive(Default)]
pub(crate) struct RoundStrokes {
    strokes: Vec<(f32, Rgba, PathBuilder)>,
}

impl RoundStrokes {
    /// Adds the line through `pts`, back to its start if it's to `close`.
    pub(crate) fn add(&mut self, pts: &[Pt], close: bool, width: f32, color: Rgba, view: &View) {
        if pts.len() < 2 {
            return;
        }
        let same = |(w, c, _): &(f32, Rgba, PathBuilder)| *w == width && *c == color;
        let at = self.strokes.iter().position(same).unwrap_or_else(|| {
            let pen = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..StrokeOptions::default()
            }));
            self.strokes.push((width, color, pen));
            self.strokes.len() - 1
        });
        let path = &mut self.strokes[at].2;
        path.move_to(view.sp(pts[0]));
        for p in &pts[1..] {
            path.line_to(view.sp(*p));
        }
        if close {
            path.close();
        }
    }

    pub(crate) fn paint(self, window: &mut Window) {
        for (_, color, path) in self.strokes {
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }
}

pub(crate) fn fill_poly(pts: &[Pt], color: Rgba, view: &View, window: &mut Window) {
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

/// A shape filled: its outline, less any holes in it (each a contour).
pub(crate) fn fill_shape(contours: &[Vec<Pt>], color: Rgba, view: &View, window: &mut Window) {
    let mut pb = PathBuilder::fill();
    for contour in contours.iter().filter(|c| c.len() >= 3) {
        pb.move_to(view.sp(contour[0]));
        for p in &contour[1..] {
            pb.line_to(view.sp(*p));
        }
        pb.close();
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

pub(crate) fn stroke_bezier(pts: &[Pt], width: f32, color: Rgba, view: &View, window: &mut Window) {
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(view.sp(pts[0]));
    pb.cubic_bezier_to(view.sp(pts[3]), view.sp(pts[1]), view.sp(pts[2]));
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

pub(crate) fn fill_bezier(pts: &[Pt], color: Rgba, view: &View, window: &mut Window) {
    let mut pb = PathBuilder::fill();
    pb.move_to(view.sp(pts[0]));
    pb.cubic_bezier_to(view.sp(pts[3]), view.sp(pts[1]), view.sp(pts[2]));
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

/// How many straight pieces make a circle `radius` pixels across look round:
/// one every couple of pixels, from 16 for small circles up to 720.
pub(crate) fn circle_steps(radius: f32) -> usize {
    ((std::f32::consts::TAU * radius.max(0.0) / 2.0).ceil() as usize).clamp(16, 720)
}

/// A filled circle: a square with its corners rounded all the way, which
/// GPUI draws as a true, smooth circle at any size.
pub(crate) fn fill_circle(center: Point<Pixels>, radius: f32, color: Rgba, window: &mut Window) {
    let radius = radius.max(0.0);
    let bounds = Bounds::new(
        point(center.x - px(radius), center.y - px(radius)),
        size(px(2.0 * radius), px(2.0 * radius)),
    );
    window.paint_quad(fill(bounds, color).corner_radii(Corners::all(px(radius))));
}

pub(crate) fn sample_arc(a: &Arc, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|k| {
            let ang = a.start + a.sweep * (k as f64 / steps as f64);
            a.center + Pt::polar(a.radius, ang)
        })
        .collect()
}

// MARK: - Text

pub(crate) fn text_run(text: &str, color: Hsla) -> TextRun {
    face_run(text, color, Face::Sans)
}

/// The font GPUI sets `face` in ([`crate::fonts`]): semibold for `Bold`.
fn face_font(face: Face) -> Font {
    match face {
        Face::Sans => gpui::font(fonts::SANS),
        Face::Bold => Font {
            weight: FontWeight::SEMIBOLD,
            ..gpui::font(fonts::SANS)
        },
        Face::Mono => gpui::font(fonts::MONO),
    }
}

/// A run of `text` set in `face`.
pub(crate) fn face_run(text: &str, color: Hsla, face: Face) -> TextRun {
    TextRun {
        len: text.len(),
        font: face_font(face),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

pub(crate) fn draw_text_centered(
    text: &str,
    center: Point<Pixels>,
    size_px: f32,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    draw_face_centered(text, Face::Sans, center, size_px, color, window, cx);
}

/// `text` set in `face`, centred on `center`.
pub(crate) fn draw_face_centered(
    text: &str,
    face: Face,
    center: Point<Pixels>,
    size_px: f32,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() || size_px < 2.0 {
        return;
    }
    let run = face_run(text, color.into(), face);
    let layout =
        window
            .text_system()
            .layout_line(text, px(size_px), std::slice::from_ref(&run), None);
    let ascent: f32 = layout.ascent.into();
    let descent: f32 = layout.descent.into();
    let line_height = (ascent + descent).max(size_px);
    let cy_f: f32 = center.y.into();
    // GPUI centres the line on `center.x` (aligned in a zero-wide box).
    let origin = point(center.x, px(cy_f - line_height / 2.0));
    let shared: SharedString = text.to_string().into();
    let shaped =
        window
            .text_system()
            .shape_line(shared, px(size_px), std::slice::from_ref(&run), None);
    let _ = shaped.paint(
        origin,
        px(line_height),
        gpui::TextAlign::Center,
        Some(px(0.0)),
        window,
        cx,
    );
}

/// A short note in a rounded badge sized to its text: the badge's left
/// edge at `left`, its middle at `mid_y` (screen pixels).
pub(crate) fn draw_badge(
    text: &str,
    left: f32,
    mid_y: f32,
    ink: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    const SIZE: f32 = 11.0;
    const HEIGHT: f32 = 18.0;
    let width = text_width(text, SIZE, window) + 12.0;
    let back = Bounds::new(
        point(px(left), px(mid_y - HEIGHT / 2.0)),
        size(px(width), px(HEIGHT)),
    );
    window.paint_quad(fill(back, board_colors::RATSNEST_BADGE).corner_radii(Corners::all(px(4.0))));
    let centre = point(px(left + width / 2.0), px(mid_y));
    draw_text_centered(text, centre, SIZE, ink, window, cx);
}

/// How wide `text` is drawn at `size_px`, in pixels.
pub(crate) fn text_width(text: &str, size_px: f32, window: &mut Window) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let run = text_run(text, INK.into());
    let layout =
        window
            .text_system()
            .layout_line(text, px(size_px), std::slice::from_ref(&run), None);
    layout.width.into()
}

/// The caret position (a byte offset on a character boundary) in `text`,
/// drawn at `size_px`, nearest to `x` pixels from where the text starts.
pub(crate) fn caret_index_at(text: &str, size_px: f32, x: f32, window: &mut Window) -> usize {
    nearest_caret(text, x, |before| text_width(before, size_px, window))
}

/// The character boundary in `text` whose `width` (of the text before it)
/// is nearest `x`.
fn nearest_caret(text: &str, x: f32, mut width: impl FnMut(&str) -> f32) -> usize {
    let mut best = (0, x.abs());
    for (at, _) in text.char_indices().skip(1).chain([(text.len(), ' ')]) {
        let d = (width(&text[..at]) - x).abs();
        if d < best.1 {
            best = (at, d);
        }
    }
    best.0
}

pub(crate) fn draw_text_left(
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
    let _ = shaped.paint(origin, px(size_px), gpui::TextAlign::Left, None, window, cx);
}

/// A hovered bus's members, in a dark box under its name.
fn draw_bus_tip(view: &View, tip: &super::BusTip, window: &mut Window, cx: &mut App) {
    const SIZE: f32 = 12.0;
    const LINE: f32 = 16.0;
    const PAD: f32 = 6.0;
    let anchor = view.sp(tip.at);
    let (x, y): (f32, f32) = (anchor.x.into(), anchor.y.into());
    let y = y + 6.0;
    let widest = tip
        .lines
        .iter()
        .map(|l| text_width(l, SIZE, window))
        .fold(0.0, f32::max);
    let w = widest + 2.0 * PAD;
    let h = tip.lines.len() as f32 * LINE + 2.0 * PAD;
    window.paint_quad(
        fill(
            Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
            rgb(palette::TOOLTIP_BG),
        )
        .corner_radii(px(4.0)),
    );
    for (i, line) in tip.lines.iter().enumerate() {
        let top = y + PAD + i as f32 * LINE + LINE / 2.0;
        draw_text_left(
            line,
            point(px(x + PAD), px(top)),
            SIZE,
            canvas::WHITE,
            window,
            cx,
        );
    }
}

// MARK: - Board

#[cfg(test)]
mod tests {
    use super::{circle_steps, grid_dot_look, nearest_caret, GRID_CLEAR, GRID_HIDDEN};

    #[test]
    fn grid_dots_fade_as_they_crowd() {
        assert_eq!(grid_dot_look(GRID_HIDDEN - 1.0), None);
        let (small, faint) = grid_dot_look(GRID_HIDDEN).unwrap();
        let (big, strong) = grid_dot_look(GRID_CLEAR).unwrap();
        assert!(small < big && faint < strong);
        assert_eq!(grid_dot_look(GRID_CLEAR * 3.0), Some((big, strong)));
    }

    #[test]
    fn bigger_circles_get_more_pieces() {
        assert_eq!(circle_steps(1.0), 16);
        assert_eq!(circle_steps(100.0), 315);
        assert_eq!(circle_steps(1e6), 720);
    }

    /// Every character 10 px wide.
    fn mono(before: &str) -> f32 {
        before.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_click_puts_the_caret_at_the_nearest_gap_between_characters() {
        assert_eq!(nearest_caret("abc", -5.0, mono), 0);
        assert_eq!(nearest_caret("abc", 4.0, mono), 0);
        assert_eq!(nearest_caret("abc", 6.0, mono), 1);
        assert_eq!(nearest_caret("abc", 24.0, mono), 2);
        assert_eq!(nearest_caret("abc", 99.0, mono), 3);
        // Byte offsets stay on character boundaries.
        assert_eq!(nearest_caret("µµ", 11.0, mono), 2);
        assert_eq!(nearest_caret("", 50.0, mono), 0);
    }
}
