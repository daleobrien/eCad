//! Where each run of schematic text goes and which way it is turned: a port of
//! `textGlyphs`, `netLabelGlyphs` and `pinLayout` in `Primitive+Geometry.swift`.
//! Pure maths in model millimetres (y up, angles anticlockwise), so it can be
//! tested without a window. The core also uses it so that a label's hit area
//! matches where it is drawn.

use crate::geometry::{Geometry, Pt, Rect};
use std::f64::consts::{PI, TAU};

/// A run of text drawn as one block, like Swift's `Glyph`: centred on `center`
/// and turned anticlockwise by `rotation` radians.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    pub center: Pt,
    pub rotation: f64,
    /// Advance width of the run, in millimetres.
    pub width: f64,
}

/// The upright rectangle around `piece` drawn `height` tall.
pub fn piece_bounds(piece: &Piece, height: f64) -> Rect {
    let dir = Pt::polar(1.0, piece.rotation);
    let up = Pt::new(-dir.y, dir.x);
    let (hw, hh) = (piece.width / 2.0, height / 2.0);
    let corners = [
        piece.center + dir * hw + up * hh,
        piece.center + dir * hw - up * hh,
        piece.center - dir * hw + up * hh,
        piece.center - dir * hw - up * hh,
    ];
    let mut r = Rect::from_corners(corners[0], corners[1]);
    for &c in &corners[2..] {
        r = r.union(Rect::from_corners(c, c));
    }
    r
}

/// A text primitive. Radius 0 (below 0.5): straight text centred on `origin`,
/// turned clockwise by `angle` but never upside down. Otherwise each character
/// sits on the circle of `radius` round `origin`, with the middle of the text at
/// `angle` (clockwise from straight up); text in the lower half is turned over
/// so it still reads left to right. `widths` are the characters' advances.
pub fn text_pieces(text: &str, widths: &[f64], origin: Pt, angle: f64, radius: f64) -> Vec<Piece> {
    let total: f64 = widths.iter().sum();
    if radius < 0.5 {
        return vec![Piece {
            text: text.to_string(),
            center: origin,
            rotation: Geometry::readable(-angle),
            width: total,
        }];
    }
    let r = radius.max(1.0);
    let theta = Geometry::normalize(angle);
    let lower = theta > PI / 2.0 && theta < 3.0 * PI / 2.0;
    let mut s = -total / 2.0;
    text.chars()
        .zip(widths)
        .map(|(ch, &w)| {
            let mid = s + w / 2.0;
            s += w;
            let phi = if lower {
                angle - mid / r
            } else {
                angle + mid / r
            };
            Piece {
                text: ch.to_string(),
                center: origin + Pt::new(r * phi.sin(), r * phi.cos()),
                rotation: if lower { PI - phi } else { -phi },
                width: w,
            }
        })
        .collect()
}

/// Where a power or ground symbol puts its name: the unit vector along the
/// symbol and how far from the wire the name starts.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SymbolAxis {
    pub axis: Pt,
    pub text_distance: f64,
}

/// A net label's name, `width` by `height`. A plain label's name sits just
/// above the wire, running away from the attachment point along `angle`
/// (clockwise); when that would read upside down it is turned over and read
/// from the far end back. A symbol's name is centred just past the symbol.
pub fn net_label_piece(
    text: &str,
    width: f64,
    height: f64,
    origin: Pt,
    angle: f64,
    symbol: Option<SymbolAxis>,
) -> Piece {
    let rotation = Geometry::readable(-angle);
    let dir = Pt::polar(1.0, rotation);
    let center = match symbol {
        Some(s) => origin + s.axis * (s.text_distance + 1.0 + height / 2.0),
        None => {
            let out = Pt::new((-angle).cos(), (-angle).sin());
            let up = Pt::new(-dir.y, dir.x);
            let turned = dir.dot(out) < 0.0;
            let start = origin + out * if turned { 1.0 + width } else { 1.0 };
            start + dir * (width / 2.0) + up * (height / 2.0 + 0.3)
        }
    };
    Piece {
        text: text.to_string(),
        center,
        rotation,
        width,
    }
}

/// Gap between a plain net label's attach point and its name, in millimetres.
pub const LABEL_GAP: f64 = 1.5;

/// Off-page flags are a whole number of these long, so a column lines up.
pub const FLAG_STEP: f64 = 5.0;

/// The direction a net label runs away from its wire. `angle` is the label's
/// turn, clockwise, as the model stores it.
fn label_out(angle: f64) -> Pt {
    Pt::new((-angle).cos(), (-angle).sin())
}

/// A plain net label's name, inline: on the wire's line, starting just past
/// the attach point and running away from the wire. Pointing left or down,
/// it still reads left to right or bottom to top, ending near the wire.
pub fn inline_label_piece(text: &str, width: f64, origin: Pt, angle: f64) -> Piece {
    Piece {
        text: text.to_string(),
        center: origin + label_out(angle) * (LABEL_GAP + width / 2.0),
        rotation: Geometry::readable(-angle),
        width,
    }
}

/// An off-page net label: a flag outline with its point at the attach point
/// and a box running away from the wire, and the name centred in the box.
/// The flag's length rounds up to [`FLAG_STEP`] so neighbouring flags with
/// similar names come out the same size.
pub fn flag_label(text: &str, width: f64, height: f64, origin: Pt, angle: f64) -> (Vec<Pt>, Piece) {
    let out = label_out(angle);
    let up = Pt::new(-out.y, out.x);
    let h = height + 2.0;
    let point = h / 2.0;
    let length = ((point + width + 2.0) / FLAG_STEP).ceil() * FLAG_STEP;
    let outline = vec![
        origin,
        origin + out * point + up * (h / 2.0),
        origin + out * length + up * (h / 2.0),
        origin + out * length - up * (h / 2.0),
        origin + out * point - up * (h / 2.0),
    ];
    let piece = Piece {
        text: text.to_string(),
        center: origin + out * ((point + length) / 2.0),
        rotation: Geometry::readable(-angle),
        width,
    };
    (outline, piece)
}

/// A pin's labels: its number half way along the line and its name (if shown)
/// just past the inner end, both along the pin but never upside down. `angle`
/// is the pin's direction (anticlockwise); `length` its drawn length.
pub fn pin_pieces(
    number: (&str, f64),
    name: Option<(&str, f64)>,
    origin: Pt,
    angle: f64,
    length: f64,
) -> Vec<Piece> {
    let dir = Pt::polar(1.0, angle);
    let rotation = Geometry::readable(angle);
    let mut pieces = vec![Piece {
        text: number.0.to_string(),
        center: origin + dir * (length / 2.0),
        rotation,
        width: number.1,
    }];
    if let Some((text, width)) = name {
        pieces.push(Piece {
            text: text.to_string(),
            center: origin + dir * (length + 1.5 + width / 2.0),
            rotation,
            width,
        });
    }
    pieces
}

/// The centres of a piece's characters laid one after another along its
/// (turned) baseline, for drawing each character upright when the text cannot
/// be turned.
pub fn upright_centers(piece: &Piece, widths: &[f64]) -> Vec<Pt> {
    let dir = Pt::polar(1.0, piece.rotation);
    let mut s = -widths.iter().sum::<f64>() / 2.0;
    widths
        .iter()
        .map(|w| {
            let c = piece.center + dir * (s + w / 2.0);
            s += w;
            c
        })
        .collect()
}

/// True when a rotation is (close enough to) none, so the text can be drawn
/// as an ordinary shaped line.
pub fn is_level(rotation: f64) -> bool {
    (rotation - TAU * (rotation / TAU).round()).abs() < 1e-4
}

/// A model rotation (anticlockwise, y up) as a screen rotation (y down), where
/// a positive angle turns clockwise.
pub fn screen_rotation(rotation: f64) -> f32 {
    -rotation as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_names_start_past_the_attach_point_and_read_forwards() {
        let o = Pt::new(0.0, 0.0);
        let right = inline_label_piece("SW13", 8.0, o, 0.0);
        assert!(close(right.center, Pt::new(LABEL_GAP + 4.0, 0.0)));
        // Pointing left, the name sits left of the wire end, still upright.
        let left = inline_label_piece("SW13", 8.0, o, std::f64::consts::PI);
        assert!(close(left.center, Pt::new(-(LABEL_GAP + 4.0), 0.0)));
        assert!(left.rotation.abs() < 1e-9);
    }

    #[test]
    fn flags_point_at_the_wire_and_round_to_the_grid() {
        let o = Pt::new(0.0, 0.0);
        let (outline, piece) = flag_label("VCC", 7.0, 3.0, o, 0.0);
        assert!(close(outline[0], o));
        let length = outline[2].x;
        assert!((length / FLAG_STEP).fract().abs() < 1e-9, "{length}");
        assert!(piece.center.x > 0.0 && piece.center.x < length);
        // Similar names make the same size flag.
        let (other, _) = flag_label("GND", 7.5, 3.0, o, 0.0);
        assert!((other[2].x - length).abs() < 1e-9);
    }

    #[test]
    fn piece_bounds_cover_level_and_turned_text() {
        let level = Piece {
            text: "AB".into(),
            center: Pt::new(10.0, 5.0),
            rotation: 0.0,
            width: 8.0,
        };
        let r = piece_bounds(&level, 2.0);
        assert!((r.x - 6.0).abs() < 1e-9 && (r.w - 8.0).abs() < 1e-9);
        assert!((r.y - 4.0).abs() < 1e-9 && (r.h - 2.0).abs() < 1e-9);

        let turned = Piece {
            rotation: FRAC_PI_2,
            ..level
        };
        let r = piece_bounds(&turned, 2.0);
        assert!((r.w - 2.0).abs() < 1e-9 && (r.h - 8.0).abs() < 1e-9);
    }
    use std::f64::consts::FRAC_PI_2;

    fn close(a: Pt, b: Pt) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    #[test]
    fn straight_text_is_centred_and_never_upside_down() {
        let o = Pt::new(5.0, 7.0);
        let level = text_pieces("AB", &[2.0, 3.0], o, 0.0, 0.0);
        assert_eq!(level.len(), 1);
        assert_eq!(level[0].text, "AB");
        assert!(close(level[0].center, o));
        assert!(level[0].rotation.abs() < 1e-9);
        assert!((level[0].width - 5.0).abs() < 1e-9);
        // A quarter turn clockwise reads bottom to top, not top to bottom.
        let turned = text_pieces("AB", &[2.0, 3.0], o, FRAC_PI_2, 0.0);
        assert!((turned[0].rotation - FRAC_PI_2).abs() < 1e-9);
        let back = text_pieces("AB", &[2.0, 3.0], o, -FRAC_PI_2, 0.0);
        assert!((back[0].rotation - FRAC_PI_2).abs() < 1e-9);
        // Half a turn is turned back over.
        let over = text_pieces("AB", &[2.0, 3.0], o, PI, 0.0);
        assert!(over[0].rotation.abs() < 1e-9);
    }

    #[test]
    fn arc_text_on_the_upper_half_runs_clockwise() {
        let pieces = text_pieces("AB", &[2.0, 2.0], Pt::ORIGIN, 0.0, 10.0);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].text, "A");
        let phi: f64 = -0.1;
        assert!(close(
            pieces[0].center,
            Pt::new(10.0 * phi.sin(), 10.0 * phi.cos())
        ));
        assert!((pieces[0].rotation - 0.1).abs() < 1e-9);
        assert!(pieces[0].center.x < 0.0 && pieces[1].center.x > 0.0);
        assert!((pieces[1].rotation + 0.1).abs() < 1e-9);
    }

    #[test]
    fn arc_text_on_the_lower_half_still_reads_left_to_right() {
        let pieces = text_pieces("AB", &[2.0, 2.0], Pt::ORIGIN, PI, 10.0);
        assert!(pieces[0].center.x < 0.0 && pieces[1].center.x > 0.0);
        assert!(pieces[0].center.y < -9.0);
        assert!((pieces[0].rotation + 0.1).abs() < 1e-9);
        assert!((pieces[1].rotation - 0.1).abs() < 1e-9);
    }

    #[test]
    fn small_arc_radius_is_clamped_to_one() {
        let pieces = text_pieces("A", &[0.0], Pt::ORIGIN, 0.0, 0.6);
        assert!(close(pieces[0].center, Pt::new(0.0, 1.0)));
    }

    #[test]
    fn plain_net_label_sits_above_the_wire() {
        let o = Pt::new(1.0, 2.0);
        let right = net_label_piece("GND", 6.0, 4.0, o, 0.0, None);
        assert!(close(right.center, Pt::new(1.0 + 4.0, 2.0 + 2.3)));
        assert!(right.rotation.abs() < 1e-9);
        // Pointing left: turned over, still above the wire, ending near the point.
        let left = net_label_piece("GND", 6.0, 4.0, o, PI, None);
        assert!(close(left.center, Pt::new(1.0 - 4.0, 2.0 + 2.3)));
        assert!(left.rotation.abs() < 1e-9);
        // Pointing down (clockwise a quarter turn): reads bottom to top, left of the wire.
        let down = net_label_piece("GND", 6.0, 4.0, o, FRAC_PI_2, None);
        assert!((down.rotation - FRAC_PI_2).abs() < 1e-9);
        assert!(close(down.center, Pt::new(1.0 - 2.3, 2.0 - 4.0)));
    }

    #[test]
    fn symbol_name_is_centred_past_the_symbol() {
        let s = SymbolAxis {
            axis: Pt::new(0.0, 1.0),
            text_distance: 4.0,
        };
        let p = net_label_piece("VCC", 6.0, 4.0, Pt::ORIGIN, 0.0, Some(s));
        assert!(close(p.center, Pt::new(0.0, 7.0)));
    }

    #[test]
    fn pin_labels_follow_the_pin_and_stay_readable() {
        let o = Pt::ORIGIN;
        let right = pin_pieces(("1", 2.0), Some(("CLK", 6.0)), o, 0.0, 10.0);
        assert_eq!(right.len(), 2);
        assert!(close(right[0].center, Pt::new(5.0, 0.0)));
        assert!(close(right[1].center, Pt::new(14.5, 0.0)));
        assert!(right[1].rotation.abs() < 1e-9);
        let left = pin_pieces(("1", 2.0), None, o, PI, 10.0);
        assert_eq!(left.len(), 1);
        assert!(left[0].rotation.abs() < 1e-9);
        let up = pin_pieces(("1", 2.0), None, o, FRAC_PI_2, 10.0);
        assert!((up[0].rotation - FRAC_PI_2).abs() < 1e-9);
        let down = pin_pieces(("1", 2.0), None, o, 3.0 * FRAC_PI_2, 10.0);
        assert!((down[0].rotation - FRAC_PI_2).abs() < 1e-9);
        assert!(close(down[0].center, Pt::new(0.0, -5.0)));
    }

    #[test]
    fn upright_characters_run_along_the_baseline() {
        let piece = Piece {
            text: "AB".into(),
            center: Pt::new(1.0, 1.0),
            rotation: FRAC_PI_2,
            width: 4.0,
        };
        let c = upright_centers(&piece, &[2.0, 2.0]);
        assert!(close(c[0], Pt::new(1.0, 0.0)));
        assert!(close(c[1], Pt::new(1.0, 2.0)));
    }

    #[test]
    fn level_and_screen_rotation() {
        assert!(is_level(0.0) && is_level(TAU) && is_level(-TAU + 1e-6));
        assert!(!is_level(FRAC_PI_2) && !is_level(PI) && !is_level(0.01));
        assert!((screen_rotation(FRAC_PI_2) + FRAC_PI_2 as f32).abs() < 1e-6);
    }
}
