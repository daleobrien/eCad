//! Arrange's previews: each part or footprint drawn where Arrange would put
//! it, small in the panel's sketch, or as a ghost on the sheet or board with
//! a dashed line from where it stands now.

use super::*;
use ecad_core::Part;

/// What an arranged item looks like.
#[derive(Clone)]
pub(crate) enum Drawn {
    /// A schematic part's symbol.
    Part(Box<Part>),
    /// A footprint as placed (`None` when it isn't in the library).
    Footprint(Option<Box<Footprint>>, Box<BoardPlacement>),
}

/// How a [`Drawn`] is shown.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// Solid and small in the panel's sketch, text left out.
    Sketch,
    /// Faint, full size on the sheet or board.
    Ghost,
}

impl Look {
    fn alpha(self) -> f32 {
        match self {
            Look::Sketch => 1.0,
            Look::Ghost => 0.45,
        }
    }
}

/// Ink for shapes too pale to see on white (white fills, say).
const INK: Rgba = Rgba {
    r: 0.13,
    g: 0.13,
    b: 0.15,
    a: 1.0,
};

/// The ghost lines' colour: Arrange's blue.
const GHOST_LINE: Rgba = Rgba {
    r: 0.04,
    g: 0.39,
    b: 0.90,
    a: 0.75,
};

/// A footprint missing from the library: amber.
const MISSING: Rgba = Rgba {
    r: 0.95,
    g: 0.62,
    b: 0.10,
    a: 1.0,
};

/// `view` with everything moved by `d` (sheet millimetres).
fn shifted(view: &View, d: Pt) -> View {
    View {
        ox: view.ox + d.x as f32 * view.zoom,
        oy: view.oy - d.y as f32 * view.zoom,
        ..*view
    }
}

/// Draw `drawn` moved by `to`: a part on the sheet seen through `view`, or a
/// footprint on the board mapped by `bs` (needed for footprints).
pub(crate) fn paint_drawn(
    drawn: &Drawn,
    to: Pt,
    bs: Option<BoardToSheet<'_>>,
    view: &View,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) {
    let alpha = look.alpha();
    match drawn {
        Drawn::Part(part) => {
            let view = shifted(view, to);
            for item in part.visible_items() {
                if look == Look::Sketch && item.kind == PrimitiveKind::Text {
                    continue;
                }
                let color = if look == Look::Sketch && item.color.luminance() > 0.7 {
                    INK
                } else {
                    to_gpui(item.color)
                };
                draw_primitive(item, faded(color, alpha), &view, window, cx);
            }
        }
        Drawn::Footprint(footprint, placement) => {
            let Some(bs) = bs else {
                return;
            };
            let mut moved = BoardPlacement::clone(placement);
            moved.offset = Pt::new(placement.offset.x + to.x, placement.offset.y + to.y);
            match footprint {
                Some(footprint) => draw_footprint_alone(footprint, &moved, bs, view, alpha, window),
                None => {
                    let r = moved.world_rect(Footprint::MISSING);
                    let a = bs.pt(Pt::new(r.x, r.y));
                    let b = bs.pt(Pt::new(r.max_x(), r.max_y()));
                    let color = faded(MISSING, alpha);
                    stroke_rect_model(view, Rect::from_corners(a, b), 1.0, color, window);
                }
            }
        }
    }
}

/// A dashed line from `a` to `b` (sheet millimetres).
fn dashed_line(a: Pt, b: Pt, view: &View, window: &mut Window) {
    const DASH: f32 = 5.0;
    let length = view.len(((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt());
    if length <= 0.5 {
        return;
    }
    let steps = (length / DASH).ceil() as usize;
    let at = |t: f32| {
        let t = f64::from(t.min(1.0));
        Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    };
    for k in (0..steps).step_by(2) {
        let t0 = k as f32 * DASH / length;
        let t1 = (k + 1) as f32 * DASH / length;
        stroke_poly(&[at(t0), at(t1)], false, 1.0, GHOST_LINE, view, window);
    }
}

/// One item of an arrangement shown on the canvas: how it looks, its bounds
/// now, and how far it moves.
pub(crate) struct Ghost {
    pub drawn: Drawn,
    pub bounds: Rect,
    pub to: Pt,
}

/// Each of `ghosts` drawn faintly where Arrange puts it, with a dashed line
/// from its middle now to its middle then. Footprints' bounds are board
/// millimetres, mapped by `bs`.
pub(crate) fn paint_ghosts(
    ghosts: &[Ghost],
    bs: Option<BoardToSheet<'_>>,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    for ghost in ghosts {
        if ghost.to.x.abs() < 1e-9 && ghost.to.y.abs() < 1e-9 {
            continue;
        }
        let from = ghost.bounds.center();
        let till = Pt::new(from.x + ghost.to.x, from.y + ghost.to.y);
        let (from, till) = match (&ghost.drawn, bs) {
            (Drawn::Footprint(..), Some(bs)) => (bs.pt(from), bs.pt(till)),
            _ => (from, till),
        };
        dashed_line(from, till, view, window);
        paint_drawn(&ghost.drawn, ghost.to, bs, view, Look::Ghost, window, cx);
    }
}
