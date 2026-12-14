//! The new router's ghosts. While routing (the P4 spike): the free space
//! it searched on the route's layer as faint triangles, its any-angle path
//! as a thin line, its 45° path as a faint track, its vias as rings, and a
//! note by the pad it's heading for. While dragging footprints: the routes
//! they carry, laid again.

use super::*;
use ecad_core::band::Banded;

/// The new router's ghost, in board millimetres.
pub struct TopoPreview<'a> {
    /// The route's layer's triangles, and whether each is free.
    pub triangles: &'a [([Pt; 3], bool)],
    /// Its any-angle and 45° copper, if it found a way.
    pub found: Option<(&'a Banded, &'a Banded)>,
    /// The width of the track.
    pub width: f64,
    /// The pad it's heading for, and what to say there.
    pub to: Pt,
    pub note: String,
}

pub(crate) fn paint_topo(
    view: &View,
    bs: BoardToSheet<'_>,
    topo: &TopoPreview,
    window: &mut Window,
    cx: &mut App,
) {
    let screen = |p: Pt| {
        let s = view.sp(bs.pt(p));
        let (x, y): (f32, f32) = (s.x.into(), s.y.into());
        (x, y)
    };
    let mut mesh = board_colors::RATSNEST;
    mesh.a = 0.18;
    for (corners, free) in topo.triangles {
        if !free {
            continue;
        }
        for (i, corner) in corners.iter().enumerate() {
            let (a, b) = (screen(*corner), screen(corners[(i + 1) % 3]));
            stroke_screen_line(a.0, a.1, b.0, b.1, 0.5, mesh, window);
        }
    }
    if let Some((any, diagonal)) = topo.found {
        let width = view.len(topo.width * bs.scale()).max(1.0);
        for piece in &diagonal.pieces {
            let pts: Vec<Pt> = piece.points.iter().map(|p| bs.pt(*p)).collect();
            let mut ink = bs.copper(piece.layer);
            ink.a = 0.3;
            stroke_track(&pts, width, ink, view, window);
        }
        for piece in &any.pieces {
            let mut ink = bs.copper(piece.layer);
            ink.a = 0.9;
            for w in piece.points.windows(2) {
                let (a, b) = (screen(w[0]), screen(w[1]));
                stroke_screen_line(a.0, a.1, b.0, b.1, 1.0, ink, window);
            }
        }
        let ring = view.len(0.3 * bs.scale()).max(3.0);
        for via in &diagonal.vias {
            stroke_circle(view.sp(bs.pt(*via)), ring, 1.5, board_colors::VIA, window);
        }
    }
    let (x, y) = screen(topo.to);
    let width = topo.note.chars().count() as f32 * 6.2 + 12.0;
    let back = Bounds::new(point(px(x + 14.0), px(y - 27.0)), size(px(width), px(18.0)));
    window.paint_quad(fill(back, board_colors::RATSNEST_BADGE).corner_radii(Corners::all(px(4.0))));
    let label = point(px(x + 14.0 + width / 2.0), px(y - 18.0));
    draw_text_centered(&topo.note, label, 11.0, board_colors::RATSNEST, window, cx);
}

/// Routes laid again as a footprint is dragged: each new track as a faint
/// ghost on its layer, and its vias as rings.
pub(crate) fn paint_reflow(
    view: &View,
    bs: BoardToSheet<'_>,
    reflowing: &[ecad_core::laid::Reflowed],
    window: &mut Window,
) {
    for r in reflowing {
        paint_laying(view, bs, &r.laying, window);
    }
}

/// Suggested routes: ghosts for those found; for one stuck, a red ring
/// where, and the reason beside it.
pub(crate) fn paint_suggestions(
    view: &View,
    bs: BoardToSheet<'_>,
    suggested: &[ecad_core::suggest::Suggestion],
    window: &mut Window,
    cx: &mut App,
) {
    for suggestion in suggested {
        match &suggestion.result {
            Ok(laying) => paint_laying(view, bs, laying, window),
            Err(why) => {
                let Some(at) = why.at else {
                    continue;
                };
                let centre = view.sp(bs.pt(at));
                stroke_circle(centre, 10.0, 2.0, board_colors::CROSSING, window);
                let text: String = why.reason.chars().take(MAX_NOTE).collect();
                let (x, y): (f32, f32) = (centre.x.into(), centre.y.into());
                let width = text.chars().count() as f32 * 6.2 + 12.0;
                let back = Bounds::new(point(px(x + 14.0), px(y + 9.0)), size(px(width), px(18.0)));
                window.paint_quad(
                    fill(back, board_colors::RATSNEST_BADGE).corner_radii(Corners::all(px(4.0))),
                );
                let label = point(px(x + 14.0 + width / 2.0), px(y + 18.0));
                draw_text_centered(&text, label, 11.0, board_colors::CROSSING, window, cx);
            }
        }
    }
}

/// A stroke being sketched, as a soft line to route along; or a paint
/// brush's path, as wide as it reaches, in its layer's colour.
pub(crate) fn paint_sketch(
    view: &View,
    bs: BoardToSheet<'_>,
    stroke: &[Pt],
    brush: Option<(ecad_core::CopperLayer, f64)>,
    window: &mut Window,
) {
    let mut pts: Vec<Pt> = stroke.iter().map(|p| bs.pt(*p)).collect();
    match brush {
        Some((layer, reach)) => {
            if pts.len() == 1 {
                pts.push(pts[0]);
            }
            if pts.len() < 2 {
                return;
            }
            let width = view.len(2.0 * reach * bs.scale()).max(2.0);
            stroke_track(&pts, width, faded(bs.copper(layer), 0.3), view, window);
        }
        None if pts.len() >= 2 => {
            stroke_track(&pts, 6.0, faded(rgb(palette::ACCENT), 0.45), view, window);
        }
        None => {}
    }
}

/// The most of a reason shown on the board; the Connections card has it
/// all.
const MAX_NOTE: usize = 90;

/// A route's tracks as faint ghosts on their layers, and its vias as rings;
/// with the copper it pushes aside where it would go.
fn paint_laying(
    view: &View,
    bs: BoardToSheet<'_>,
    laying: &ecad_core::laid::Laying,
    window: &mut Window,
) {
    for track in laying.tracks.iter().chain(&laying.shoved.tracks) {
        let pts: Vec<Pt> = track.points.iter().map(|p| bs.pt(*p)).collect();
        let width = view.len(track.width * bs.scale()).max(1.0);
        stroke_track(
            &pts,
            width,
            faded(bs.copper(track.layer), 0.6),
            view,
            window,
        );
    }
    let ring = view.len(0.3 * bs.scale()).max(3.0);
    for via in laying.vias.iter().chain(&laying.shoved.vias) {
        stroke_circle(view.sp(bs.pt(via.at)), ring, 1.5, board_colors::VIA, window);
    }
}
