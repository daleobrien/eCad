//! Text primitives, pin labels and net labels, turned the way the Swift app
//! turned them (see `text_layout`). Level text is shaped and drawn by GPUI as
//! usual; turned text is drawn as an SVG with a rotation (see `text_svg`), or,
//! if the app has no [`TextAssets`], one upright character at a time along
//! the turned baseline.
//!
//! A part's reference is set bold and its other labels (value, name,
//! footprint) a lighter grey, so the reference reads first; pin names and
//! numbers are monospaced.

use super::text_svg::SvgText;
use super::*;
use ecad_core::text_layout::{
    flag_label, inline_label_piece, is_level, net_label_piece, pin_pieces, screen_rotation,
    text_pieces, upright_centers, Piece, SymbolAxis,
};
use ecad_core::LabelField;
use std::borrow::Cow;

/// The radius of a plain net label's dot, in millimetres.
const NET_DOT: f64 = canvas::NET_DOT;

/// Text is measured at this many pixels per millimetre, so the numbers (and
/// the SVG asset names built from them) do not change with zoom.
const MEASURE_SCALE: f32 = canvas::MEASURE_SCALE;

/// The app's asset source: writes the SVG for each run of turned text from its
/// asset path, and gives the SVG renderer the app's fonts. Install it with `Application::new().with_assets(TextAssets)`.
pub(crate) struct TextAssets;

impl AssetSource for TextAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(font) = fonts::for_svg(path) {
            return Ok(Some(font));
        }
        Ok(SvgText::from_path(path).map(|t| Cow::Owned(t.svg().into_bytes())))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// How strongly a part's value, name and footprint are drawn beside its
/// reference.
const QUIET_LABEL: f32 = canvas::QUIET_LABEL;

/// The face and colour of a text primitive: a part's reference bold, its
/// other labels lighter, other text as it is.
fn label_look(field: Option<LabelField>, color: Rgba) -> (Face, Rgba) {
    match field {
        Some(LabelField::Reference) => (Face::Bold, color),
        Some(_) => (Face::Sans, faded(color, QUIET_LABEL)),
        None => (Face::Sans, color),
    }
}

/// A text primitive: straight, or laid out along its arc.
pub(crate) fn draw_text_label(
    p: &Primitive,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let font = TEXT_FONT_SIZE;
    let (face, color) = label_look(p.field, color);
    // Straight text only needs the total advance; arc text each character's.
    let widths = if p.radius < 0.5 {
        vec![measure(&p.text, font, face, window).width]
    } else {
        char_widths(&p.text, font, face, window)
    };
    let pieces = text_pieces(&p.text, &widths, p.points[0], p.angle, p.radius);
    draw_pieces(&pieces, font, face, color, view, window, cx);
}

/// A pin's number and (unless hidden) name.
pub(crate) fn draw_pin_labels(
    p: &Primitive,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let font = PIN_FONT_SIZE;
    let face = Face::Mono;
    let number = p.number.to_string();
    let number_width = measure(&number, font, face, window).width;
    let name = p
        .shows_pin_name()
        .then(|| (p.text.as_str(), measure(&p.text, font, face, window).width));
    let mut pieces = pin_pieces(
        (&number, number_width),
        name,
        p.points[0],
        p.angle,
        p.radius.max(1.0),
    );
    if !p.shows_pin_number() {
        pieces.remove(0);
    }
    draw_pieces(&pieces, font, face, color, view, window, cx);
}

/// A net label: a power or ground symbol with its name past it; an off-page
/// flag with the name inside; or, for a plain label, a dot where the wire
/// ends and the name inline after it, reading away from the wire.
pub(crate) fn draw_net_label(
    p: &Primitive,
    color: Rgba,
    width: f32,
    off_page: bool,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let font = NET_LABEL_FONT_SIZE;
    let metrics = measure(&p.text, font, Face::Sans, window);
    let o = p.points[0];
    let piece = if let Some(symbol) = p.net_symbol() {
        for (a, b) in &symbol.segments {
            stroke_poly(&[*a, *b], false, width, color, view, window);
        }
        for shape in &symbol.solid {
            fill_poly(shape, color, view, window);
        }
        let axis = SymbolAxis {
            axis: symbol.axis,
            text_distance: symbol.text_distance,
        };
        net_label_piece(
            &p.text,
            metrics.width,
            metrics.height,
            o,
            p.angle,
            Some(axis),
        )
    } else if off_page {
        let (outline, piece) = flag_label(&p.text, metrics.width, metrics.height, o, p.angle);
        stroke_poly(&outline, true, width, color, view, window);
        piece
    } else {
        // Sized on the sheet like a junction, so it shrinks and grows with
        // the zoom; never quite vanishing.
        fill_circle(view.sp(o), view.len(NET_DOT).max(0.75), color, window);
        inline_label_piece(&p.text, metrics.width, o, p.angle)
    };
    let pieces = std::slice::from_ref(&piece);
    draw_pieces(pieces, font, Face::Sans, color, view, window, cx);
}

/// A run of text measured in millimetres.
#[derive(Copy, Clone, Debug, Default)]
struct Metrics {
    width: f64,
    /// Line height and baseline (from the top) of the font.
    height: f64,
    ascent: f64,
}

/// `text` measured at `font` millimetres, set in `face`.
fn measure(text: &str, font: f64, face: Face, window: &mut Window) -> Metrics {
    if text.is_empty() {
        return Metrics::default();
    }
    let run = face_run(text, INK.into(), face);
    let layout = window.text_system().layout_line(
        text,
        px(font as f32 * MEASURE_SCALE),
        std::slice::from_ref(&run),
        None,
    );
    let width: f32 = layout.width.into();
    let ascent: f32 = layout.ascent.into();
    let descent: f32 = layout.descent.into();
    let scale = MEASURE_SCALE as f64;
    Metrics {
        width: width as f64 / scale,
        height: (ascent + descent) as f64 / scale,
        ascent: ascent as f64 / scale,
    }
}

/// Each character's advance, in millimetres.
fn char_widths(text: &str, font: f64, face: Face, window: &mut Window) -> Vec<f64> {
    let mut buf = [0u8; 4];
    text.chars()
        .map(|ch| measure(ch.encode_utf8(&mut buf), font, face, window).width)
        .collect()
}

/// How turned text is drawn on this frame.
#[derive(Copy, Clone)]
struct Turn {
    /// The app's asset source writes text SVGs ([`TextAssets`]).
    svg: bool,
    font: Metrics,
    face: Face,
}

impl Turn {
    fn new(font: f64, face: Face, window: &mut Window, cx: &App) -> Turn {
        let probe = SvgText {
            text: "0".into(),
            face,
            font: 1.0,
            width: 1.0,
            height: 1.0,
            ascent: 1.0,
        };
        Turn {
            svg: matches!(cx.asset_source().load(&probe.path()), Ok(Some(_))),
            font: measure("0", font, face, window),
            face,
        }
    }
}

fn draw_pieces(
    pieces: &[Piece],
    font: f64,
    face: Face,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let size_px = font as f32 * view.zoom;
    if size_px < 2.0 {
        return;
    }
    let mut turned = None;
    for piece in pieces.iter().filter(|p| !p.text.is_empty()) {
        if is_level(piece.rotation) {
            draw_face_centered(
                &piece.text,
                face,
                view.sp(piece.center),
                size_px,
                color,
                window,
                cx,
            );
            continue;
        }
        let turn = *turned.get_or_insert_with(|| Turn::new(font, face, window, cx));
        if turn.svg {
            draw_turned(piece, font, turn, color, view, window, cx);
        } else {
            draw_upright(piece, font, face, color, view, window, cx);
        }
    }
}

/// A run of text turned about its centre, drawn as an SVG.
fn draw_turned(
    piece: &Piece,
    font: f64,
    turn: Turn,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let text = SvgText {
        text: piece.text.clone(),
        face: turn.face,
        font,
        width: piece.width,
        height: turn.font.height,
        ascent: turn.font.ascent,
    };
    let (w, h) = text.box_size();
    let (w, h) = (view.len(w), view.len(h));
    let center = view.sp(piece.center);
    let x: f32 = center.x.into();
    let y: f32 = center.y.into();
    let bounds = Bounds::new(point(px(x - w / 2.0), px(y - h / 2.0)), size(px(w), px(h)));
    // Applied last to first: move the centre to the origin, turn, move back.
    let scale = window.scale_factor();
    let matrix = TransformationMatrix::unit()
        .translate(center.scale(scale))
        .rotate(radians(screen_rotation(piece.rotation)))
        .translate(point(px(-x), px(-y)).scale(scale));
    let _ = window.paint_svg(bounds, text.path().into(), None, matrix, color.into(), cx);
}

/// A run of text without an SVG renderer: each character upright, in its place
/// along the turned baseline.
fn draw_upright(
    piece: &Piece,
    font: f64,
    face: Face,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let size_px = font as f32 * view.zoom;
    let widths = char_widths(&piece.text, font, face, window);
    let mut buf = [0u8; 4];
    for (ch, c) in piece.text.chars().zip(upright_centers(piece, &widths)) {
        draw_face_centered(
            ch.encode_utf8(&mut buf),
            face,
            view.sp(c),
            size_px,
            color,
            window,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{label_look, Face, QUIET_LABEL};
    use ecad_core::LabelField;
    use gpui::Rgba;

    #[test]
    fn references_read_first() {
        let ink = Rgba {
            r: 0.1,
            g: 0.1,
            b: 0.1,
            a: 1.0,
        };
        assert_eq!(
            label_look(Some(LabelField::Reference), ink),
            (Face::Bold, ink)
        );
        for field in [LabelField::Value, LabelField::Name, LabelField::Footprint] {
            let (face, color) = label_look(Some(field), ink);
            assert_eq!(face, Face::Sans);
            assert_eq!(color.a, QUIET_LABEL);
        }
        assert_eq!(label_look(None, ink), (Face::Sans, ink));
    }
}
