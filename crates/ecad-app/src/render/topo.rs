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
            let mut ink = layer_color(piece.layer);
            ink.a = 0.3;
            stroke_track(&pts, width, ink, view, window);
        }
        for piece in &any.pieces {
            let mut ink = layer_color(piece.layer);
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
        for track in &r.laying.tracks {
            let pts: Vec<Pt> = track.points.iter().map(|p| bs.pt(*p)).collect();
            let width = view.len(track.width * bs.scale()).max(1.0);
            stroke_track(
                &pts,
                width,
                faded(layer_color(track.layer), 0.6),
                view,
                window,
            );
        }
        let ring = view.len(0.3 * bs.scale()).max(3.0);
        for via in &r.laying.vias {
            stroke_circle(view.sp(bs.pt(via.at)), ring, 1.5, board_colors::VIA, window);
        }
    }
}
