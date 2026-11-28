//! Text primitives, pin labels and net labels, turned the way the Swift app
//! turned them (see `text_layout`). Level text is shaped and drawn by GPUI as
//! usual; turned text is drawn as an SVG with a rotation (see `text_svg`), or,
//! if the app has no [`TextAssets`], one upright character at a time along
//! the turned baseline.

use super::text_svg::SvgText;
use super::*;
use ecad_core::text_layout::{
    flag_label, inline_label_piece, is_level, net_label_piece, pin_pieces, screen_rotation,
    text_pieces, upright_centers, Piece, SymbolAxis,
};
use std::borrow::Cow;

/// Text is measured at this many pixels per millimetre, so the numbers (and
/// the SVG asset names built from them) do not change with zoom.
const MEASURE_SCALE: f32 = 10.0;

/// The app's asset source: writes the SVG for each run of turned text from its
/// asset path. Install it with `Application::new().with_assets(TextAssets)`.
pub(crate) struct TextAssets;

impl AssetSource for TextAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(SvgText::from_path(path).map(|t| Cow::Owned(t.svg().into_bytes())))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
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
    // Straight text only needs the total advance; arc text each character's.
    let widths = if p.radius < 0.5 {
        vec![measure(&p.text, font, window).width]
    } else {
        char_widths(&p.text, font, window)
    };
    let pieces = text_pieces(&p.text, &widths, p.points[0], p.angle, p.radius);
    draw_pieces(&pieces, font, color, view, window, cx);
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
    let number = p.number.to_string();
    let number_width = measure(&number, font, window).width;
    let name = (!p.text.is_empty() && p.name_hidden != Some(true))
        .then(|| (p.text.as_str(), measure(&p.text, font, window).width));
    let pieces = pin_pieces(
        (&number, number_width),
        name,
        p.points[0],
        p.angle,
        p.radius.max(1.0),
    );
    draw_pieces(&pieces, font, color, view, window, cx);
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
    let metrics = measure(&p.text, font, window);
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
        fill_circle(view.sp(o), view.len(0.75).max(2.0), color, window);
        inline_label_piece(&p.text, metrics.width, o, p.angle)
    };
    draw_pieces(std::slice::from_ref(&piece), font, color, view, window, cx);
}

/// A run of text measured in millimetres.
#[derive(Copy, Clone, Debug, Default)]
struct Metrics {
    width: f64,
    /// Line height and baseline (from the top) of the font.
    height: f64,
    ascent: f64,
}

/// `text` measured at `font` millimetres.
fn measure(text: &str, font: f64, window: &mut Window) -> Metrics {
    if text.is_empty() {
        return Metrics::default();
    }
    let run = text_run(text, INK.into());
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
fn char_widths(text: &str, font: f64, window: &mut Window) -> Vec<f64> {
    let mut buf = [0u8; 4];
    text.chars()
        .map(|ch| measure(ch.encode_utf8(&mut buf), font, window).width)
        .collect()
}

/// How turned text is drawn on this frame.
#[derive(Copy, Clone)]
struct Turn {
    /// The app's asset source writes text SVGs ([`TextAssets`]).
    svg: bool,
    font: Metrics,
}

impl Turn {
    fn new(font: f64, window: &mut Window, cx: &App) -> Turn {
        let probe = SvgText {
            text: "0".into(),
            font: 1.0,
            width: 1.0,
            height: 1.0,
            ascent: 1.0,
        };
        Turn {
            svg: matches!(cx.asset_source().load(&probe.path()), Ok(Some(_))),
            font: measure("0", font, window),
        }
    }
}

fn draw_pieces(
    pieces: &[Piece],
    font: f64,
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
            draw_text_centered(
                &piece.text,
                view.sp(piece.center),
                size_px,
                color,
                window,
                cx,
            );
            continue;
        }
        let turn = *turned.get_or_insert_with(|| Turn::new(font, window, cx));
        if turn.svg {
            draw_turned(piece, font, turn.font, color, view, window, cx);
        } else {
            draw_upright(piece, font, size_px, color, view, window, cx);
        }
    }
}

/// A run of text turned about its centre, drawn as an SVG.
fn draw_turned(
    piece: &Piece,
    font: f64,
    metrics: Metrics,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let text = SvgText {
        text: piece.text.clone(),
        font,
        width: piece.width,
        height: metrics.height,
        ascent: metrics.ascent,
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
    let _ = window.paint_svg(bounds, text.path().into(), matrix, color.into(), cx);
}

/// A run of text without an SVG renderer: each character upright, in its place
/// along the turned baseline.
fn draw_upright(
    piece: &Piece,
    font: f64,
    size_px: f32,
    color: Rgba,
    view: &View,
    window: &mut Window,
    cx: &mut App,
) {
    let widths = char_widths(&piece.text, font, window);
    let mut buf = [0u8; 4];
    for (ch, c) in piece.text.chars().zip(upright_centers(piece, &widths)) {
        draw_text_centered(
            ch.encode_utf8(&mut buf),
            view.sp(c),
            size_px,
            color,
            window,
            cx,
        );
    }
}
