//! Copper pours as filled: each piece an outline with its holes. Solid, a
//! pour is painted just as its layer's tracks are. Otherwise it's in its
//! layer's colour, darkened, at the strength the Pours activity's Show gives,
//! with a thin edge so a faint pour still reads; hatched, it's barely filled
//! and lined across instead, so what's beneath it shows. All are fainter
//! while a refill is under way.

use super::*;
use ecad_core::pour::Fill;

/// How strong a pour's edge is, against its layer's colour.
const EDGE: f32 = 0.7;

/// Board millimetres between a hatched pour's lines.
const HATCH: f64 = 0.8;

/// How strong a hatched pour's lines are, against its layer's colour.
const HATCH_LINE: f32 = 0.6;

/// How far a grey layer's pour is from the board's colour to its grey.
const GREY_SHADE: f32 = 0.5;

/// How pours are painted, each at a strength of 0 to 1.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum PourLook {
    /// As their layer's tracks are, see-through or opaque as those.
    Copper(f32),
    /// Darkened, with an edge.
    Tinted(f32),
    /// [`Self::Tinted`], and lined across.
    Hatched(f32),
}

/// What pours on `layer` are filled with and edged with, at layer strength
/// `alpha`: a [`PourLook::Copper`] one has no edge, as a track hasn't.
fn inks(
    bs: BoardToSheet<'_>,
    (layer, alpha, shown): (CopperLayer, f32, &LayerView),
    look: PourLook,
) -> (Rgba, Option<Rgba>) {
    let copper = bs.layer_copper(layer, shown);
    let strength = match look {
        PourLook::Copper(strength) => return (faded(copper, alpha * strength), None),
        PourLook::Tinted(strength) | PourLook::Hatched(strength) => strength,
    };
    // Gone towards the board's colour, so tracks and pads on and under a big
    // pour stand out.
    let shade = if shown.greys(BoardLayer::Copper(layer)) {
        GREY_SHADE
    } else {
        bs.colours().pour_shade
    };
    let with = |color: Rgba, a: f32| Rgba { a, ..color };
    let fill = with(bs.colours().off_board(copper, shade), alpha * strength);
    (fill, Some(with(copper, alpha * EDGE)))
}

/// The fills on `layer`, at layer strength `alpha` and in grey if `shown`
/// has it so, painted as `look` says.
pub(crate) fn paint_fills(
    view: &View,
    bs: BoardToSheet<'_>,
    fills: &[Fill],
    (layer, alpha, shown): (CopperLayer, f32, &LayerView),
    look: PourLook,
    window: &mut Window,
) {
    let (fill_colour, edge_colour) = inks(bs, (layer, alpha, shown), look);
    let hatched = matches!(look, PourLook::Hatched(_));
    let mut line_colour = bs.layer_copper(layer, shown);
    line_colour.a = alpha * HATCH_LINE;
    for fill in fills.iter().filter(|fill| fill.layer == layer) {
        for shape in &fill.shapes {
            if hatched {
                let rings: Vec<&[Pt]> = shape
                    .iter()
                    .filter(|c| c.len() >= 3)
                    .map(|c| c.as_slice())
                    .collect();
                // Falling, so a pour doesn't look like a keep-out.
                for (a, b) in super::keepout::hatch_across(&rings, HATCH, -1.0) {
                    stroke_poly(&[bs.pt(a), bs.pt(b)], false, 0.8, line_colour, view, window);
                }
            }
            let contours: Vec<Vec<Pt>> = shape
                .iter()
                .filter(|c| c.len() >= 3)
                .map(|c| c.iter().map(|p| bs.pt(*p)).collect())
                .collect();
            let mut path = PathBuilder::fill();
            for contour in &contours {
                path.move_to(view.sp(contour[0]));
                for p in &contour[1..] {
                    path.line_to(view.sp(*p));
                }
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, fill_colour);
            }
            if let Some(edge) = edge_colour {
                for contour in &contours {
                    stroke_poly(contour, true, 1.0, edge, view, window);
                }
            }
        }
    }
}

/// A pour's outline drawn over the board: one being drawn with the Pour
/// tool (open, to the cursor), or the picked pour's (closed, with handles
/// on its corners when they can be dragged).
pub struct PourOutline<'a> {
    /// Its corners, board millimetres.
    pub points: &'a [Pt],
    /// Whether it's a finished outline (else the cursor ends it).
    pub closed: bool,
    pub handles: bool,
    pub cursor: Option<Pt>,
}

pub(crate) fn paint_pour_outline(
    view: &View,
    bs: BoardToSheet<'_>,
    outline: &PourOutline,
    window: &mut Window,
) {
    let ink = pick_color(1.0);
    let mut points: Vec<Pt> = outline.points.iter().map(|p| bs.pt(*p)).collect();
    if let Some(cursor) = outline.cursor {
        points.push(bs.pt(cursor));
    }
    if points.len() >= 2 {
        stroke_poly(&points, outline.closed, 1.5, ink, view, window);
    }
    if outline.handles {
        for corner in &points {
            let c = view.sp(*corner);
            fill_circle(c, 3.0, canvas::WHITE, window);
            stroke_circle(c, 3.0, 1.0, ink, window);
        }
    }
}

/// Suggested vias: rings where they'd go, `diameter` across.
pub(crate) fn paint_suggested_vias(
    view: &View,
    bs: BoardToSheet<'_>,
    (points, diameter): (&[Pt], f64),
    window: &mut Window,
) {
    let ink = pick_color(1.0);
    let radius = view.len(diameter / 2.0 * bs.scale()).max(2.0);
    for p in points {
        stroke_circle(view.sp(bs.pt(*p)), radius, 1.5, ink, window);
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{faded, inks, BoardToSheet, CopperLook, PourLook};
    use crate::board_theme::BoardTheme;
    use ecad_core::{Board, BoardLayer, CopperLayer, LayerMode, LayerView};

    #[test]
    fn a_solid_pour_is_painted_as_its_layers_tracks_are() {
        let board = Board::default();
        let grey = LayerView {
            active: BoardLayer::Copper(CopperLayer::Bottom),
            mode: LayerMode::Grey,
            ..LayerView::default()
        };
        for theme in BoardTheme::ALL {
            for (opaque, shown) in [(true, LayerView::default()), (false, grey.clone())] {
                let look = CopperLook {
                    flipped: false,
                    opaque,
                    theme,
                };
                let bs = BoardToSheet::new(&board, false, look);
                let on = (CopperLayer::Top, 0.5, &shown);
                let track = faded(bs.layer_copper(CopperLayer::Top, &shown), 0.5);
                assert_eq!(inks(bs, on, PourLook::Copper(1.0)), (track, None));
                assert!(inks(bs, on, PourLook::Tinted(0.3)).1.is_some());
            }
        }
    }
}
