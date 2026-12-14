//! The track being routed: faint on its layer (red when the next step is
//! refused), a cross at the cursor, a dashed guide to the nearest pad of
//! the net not yet joined, and, when refused, a ring round the copper in
//! the way with the reason beside the cursor. A step that pushes copper
//! aside says so beside the cursor.

use super::*;

/// The guide's dashes and the gaps between them, pixels.
const DASH: f32 = 6.0;
const GAP: f32 = 4.0;

/// A route in progress, in board millimetres.
pub struct RoutePreview<'a> {
    /// The track so far, already including the step to the cursor.
    pub points: &'a [Pt],
    pub layer: CopperLayer,
    /// Its width.
    pub width: f64,
    /// The snapped cursor.
    pub cursor: Option<Pt>,
    /// Where the copper in the way is, and why, when the step is refused.
    pub blocked: Option<(Pt, &'a str)>,
    /// From the cursor to the nearest pad of the net not yet joined.
    pub guide: Option<(Pt, Pt)>,
    /// What the step to the cursor pushes aside, when it does: "Pushes a
    /// track aside".
    pub pushes: Option<&'a str>,
}

pub(crate) fn paint_route(
    view: &View,
    bs: BoardToSheet<'_>,
    route: &RoutePreview,
    window: &mut Window,
    cx: &mut App,
) {
    let refused = route.blocked.is_some();
    let ink = if refused {
        board_colors::CROSSING
    } else {
        bs.copper(route.layer)
    };
    if route.points.len() >= 2 {
        let pts: Vec<Pt> = route.points.iter().map(|p| bs.pt(*p)).collect();
        let width = view.len(route.width * bs.scale()).max(1.0);
        let mut faint = ink;
        faint.a = 0.5;
        stroke_track(&pts, width, faint, view, window);
    }
    if let Some((from, to)) = route.guide {
        dashed(view.sp(bs.pt(from)), view.sp(bs.pt(to)), window);
    }
    if let Some(cursor) = route.cursor {
        let centre = view.sp(bs.pt(cursor));
        let x: f32 = centre.x.into();
        let y: f32 = centre.y.into();
        let r = 8.0;
        stroke_screen_line(x - r, y, x + r, y, 1.0, ink, window);
        stroke_screen_line(x, y - r, x, y + r, 1.0, ink, window);
        if let Some((at, reason)) = route.blocked {
            stroke_circle(view.sp(bs.pt(at)), 10.0, 2.0, ink, window);
            let width = reason.chars().count() as f32 * 6.2 + 12.0;
            let label = point(px(x + 14.0 + width / 2.0), px(y + 18.0));
            let back = Bounds::new(point(px(x + 14.0), px(y + 9.0)), size(px(width), px(18.0)));
            window.paint_quad(
                fill(back, board_colors::RATSNEST_BADGE).corner_radii(Corners::all(px(4.0))),
            );
            draw_text_centered(reason, label, 11.0, board_colors::RATSNEST, window, cx);
        } else if let Some(note) = route.pushes {
            let width = note.chars().count() as f32 * 6.2 + 12.0;
            let label = point(px(x + 14.0 + width / 2.0), px(y + 18.0));
            let back = Bounds::new(point(px(x + 14.0), px(y + 9.0)), size(px(width), px(18.0)));
            window.paint_quad(
                fill(back, board_colors::RATSNEST_BADGE).corner_radii(Corners::all(px(4.0))),
            );
            draw_text_centered(note, label, 11.0, board_colors::RATSNEST, window, cx);
        }
    }
}

/// A dashed line between two screen points.
fn dashed(a: Point<Pixels>, b: Point<Pixels>, window: &mut Window) {
    let (ax, ay): (f32, f32) = (a.x.into(), a.y.into());
    let (bx, by): (f32, f32) = (b.x.into(), b.y.into());
    let length = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
    if length < 1.0 {
        return;
    }
    let (ux, uy) = ((bx - ax) / length, (by - ay) / length);
    let mut s = 0.0;
    while s < length {
        let e = (s + DASH).min(length);
        stroke_screen_line(
            ax + ux * s,
            ay + uy * s,
            ax + ux * e,
            ay + uy * e,
            1.0,
            board_colors::RATSNEST,
            window,
        );
        s = e + GAP;
    }
}
