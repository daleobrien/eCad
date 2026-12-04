//! The ratsnest: connections still to route. Plain, one thin line each; or
//! bundled, connections between the same two footprints drawn as one thick
//! line with a count, fanning out to their pads. Rings mark where
//! connections on different nets cross, and crowded squares can be shaded
//! (see [`ecad_core::connections`]).

use super::*;
use ecad_core::connections::{Congestion, Connections};

/// The thickest a bundle's trunk is drawn, pixels.
const THICKEST: f32 = 8.0;
/// A crossing ring's radius, pixels.
const RING: f32 = 4.0;
/// How dark the most crowded square is shaded.
const DARKEST: f32 = 0.35;

/// How the ratsnest is drawn.
pub struct Ratsnest<'a> {
    pub connections: &'a Connections,
    /// Draw connections between two footprints as one line.
    pub bundled: bool,
    /// Shade crowded squares.
    pub congestion: Option<&'a Congestion>,
}

pub(crate) fn paint_ratsnest(
    view: &View,
    bs: BoardToSheet<'_>,
    ratsnest: &Ratsnest,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(grid) = ratsnest.congestion {
        paint_congestion(view, bs, grid, window);
    }
    let connections = ratsnest.connections;
    let bundle_of = if ratsnest.bundled {
        connections.bundle_of()
    } else {
        vec![None; connections.list.len()]
    };
    let colour = board_colors::RATSNEST;
    let line = |a: Pt, b: Pt, window: &mut Window| {
        stroke_poly(&[bs.pt(a), bs.pt(b)], false, 1.0, colour, view, window);
    };
    for (c, bundle) in connections.list.iter().zip(&bundle_of) {
        match bundle {
            Some(b) => {
                // Fanning in to the trunk at each end.
                let path = connections.bundles[*b].path(c);
                line(path[0], path[1], window);
                line(path[2], path[3], window);
            }
            None => line(c.from.at, c.to.at, window),
        }
    }
    if ratsnest.bundled {
        for bundle in &connections.bundles {
            let width = (1.5 + bundle.count() as f32).min(THICKEST);
            let trunk = [bs.pt(bundle.trunk.0), bs.pt(bundle.trunk.1)];
            stroke_poly(&trunk, false, width, colour, view, window);
            let at = view.sp(bs.pt(bundle.middle()));
            fill_circle(at, 8.0, board_colors::RATSNEST_BADGE, window);
            let count = bundle.count().to_string();
            draw_text_centered(&count, at, 10.0, colour, window, cx);
        }
    }
    for p in &connections.crossings {
        stroke_circle(
            view.sp(bs.pt(*p)),
            RING,
            1.5,
            board_colors::CROSSING,
            window,
        );
    }
}

fn paint_congestion(view: &View, bs: BoardToSheet<'_>, grid: &Congestion, window: &mut Window) {
    let most = grid.most();
    if most < 2 {
        return;
    }
    for (square, count) in grid.squares().filter(|(_, n)| *n >= 2) {
        let corners = [
            Pt::new(square.x, square.y),
            Pt::new(square.max_x(), square.y),
            Pt::new(square.max_x(), square.max_y()),
            Pt::new(square.x, square.max_y()),
        ]
        .map(|p| bs.pt(p));
        let a = DARKEST * (count - 1) as f32 / (most - 1) as f32;
        let colour = Rgba {
            a,
            ..board_colors::CONGESTION
        };
        fill_poly(&corners, colour, view, window);
    }
}
