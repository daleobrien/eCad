use super::*;

/// A toolbar icon, drawn in code on a 24×24 grid (y up, like the Swift icons).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Icon {
    Select,
    Wire,
    ZoomIn,
    ZoomOut,
    Fit,
    Pan,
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
    Sidebar,
    Inspector,
    Rotate,
    Flip,
    Fill,
    Group,
    Explode,
    Route,
    Via,
    OtherSide,
    Trash,
    Settings,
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
            Icon::Fit => "Zoom to Fit (selection, or the whole sheet)",
            Icon::Pan => "Pan (drag the sheet)",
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
            Icon::Sidebar => "Library",
            Icon::Inspector => "Inspector",
            Icon::Rotate => "Rotate",
            Icon::Flip => "Flip",
            Icon::Fill => "Outline / Solid",
            Icon::Group => "Group",
            Icon::Explode => "Explode",
            Icon::Route => "Route Tracks",
            Icon::Via => "Via",
            Icon::OtherSide => "Other Side",
            Icon::Trash => "Delete",
            Icon::Settings => "Settings",
        }
    }
}

/// Maps 24×24 icon coordinates (y up) onto the screen.
#[derive(Copy, Clone)]
pub(crate) struct IconSpace {
    left: f32,
    top: f32,
    s: f32,
}

impl IconSpace {
    pub(crate) fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            px(self.left + x * self.s),
            px(self.top + (24.0 - y) * self.s),
        )
    }
}

pub(crate) fn icon_line(pb: &mut PathBuilder, sp: &IconSpace, a: (f32, f32), b: (f32, f32)) {
    pb.move_to(sp.pt(a.0, a.1));
    pb.line_to(sp.pt(b.0, b.1));
}

pub(crate) fn icon_poly(pb: &mut PathBuilder, sp: &IconSpace, pts: &[(f32, f32)], close: bool) {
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

pub(crate) fn icon_arc(
    pb: &mut PathBuilder,
    sp: &IconSpace,
    cx: f32,
    cy: f32,
    r: f32,
    a0: f32,
    a1: f32,
) {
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

pub(crate) fn icon_dot(fill: &mut PathBuilder, center: Point<Pixels>, r: f32) {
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
        Icon::Sidebar
        | Icon::Inspector
        | Icon::Rotate
        | Icon::Flip
        | Icon::Fill
        | Icon::Group
        | Icon::Explode
        | Icon::Route
        | Icon::Via
        | Icon::OtherSide
        | Icon::Trash
        | Icon::Settings => {
            super::icons_actions::action_shape(icon, &mut stroke_pb, &mut fill_pb, &sp);
        }
    }

    if let Ok(path) = stroke_pb.build() {
        window.paint_path(path, color);
    }
    if let Ok(path) = fill_pb.build() {
        window.paint_path(path, color);
    }
}
