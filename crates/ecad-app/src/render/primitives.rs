use super::*;

pub(crate) fn gray(v: f32) -> Rgba {
    Rgba {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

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
    page: &Page,
    overlay: &Overlay,
    window: &mut Window,
    cx: &mut App,
) {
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

pub(crate) fn draw_grid(view: &View, sheet: Size, window: &mut Window) {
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

pub(crate) fn draw_border(view: &View, sheet: Size, window: &mut Window) {
    let corners = [
        Pt::new(0.0, 0.0),
        Pt::new(sheet.0, 0.0),
        Pt::new(sheet.0, sheet.1),
        Pt::new(0.0, sheet.1),
    ];
    stroke_poly(&corners, true, 1.0, gray(0.55), view, window);
}

pub(crate) fn draw_primitive(
    p: &Primitive,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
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

pub(crate) fn draw_net_label(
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

pub(crate) fn fill_circle(center: Point<Pixels>, radius: f32, color: Rgba, window: &mut Window) {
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
    TextRun {
        len: text.len(),
        font: gpui::font(".SystemUIFont"),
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
    let _ = shaped.paint(origin, px(size_px), window, cx);
}

// MARK: - Board
