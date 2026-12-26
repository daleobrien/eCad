//! Silkscreen text as strokes of lines and true arcs: lays out the stroke
//! font's glyphs (`glyphs.rs`) for the Gerbers and the board view.

use super::glyphs::{GLYPHS, LETTER_SPACING};
use crate::arc_path::{ArcPath, Piece};
use crate::geometry::Pt;

/// A character's strokes, y up from the baseline, in hundredths of the font's
/// own unit.
pub(super) struct Glyph {
    /// The edges the spacing goes by: where the font's points end, which its
    /// arcs may pass by a hair.
    pub left: i16,
    pub right: i16,
    /// Extra room after it, which is all a space has.
    pub space: i16,
    /// Each stroke's points, x and y, and how the piece on to the next one
    /// bends: [`HALF_TURN`] is half a turn anticlockwise, 0 is straight.
    pub strokes: &'static [&'static [(i16, i16, i16)]],
}

/// A capital's height, in the glyphs' units.
const CAP_HEIGHT: f64 = 900.0;

/// The bend of a half circle.
const HALF_TURN: f64 = 900.0;

/// The glyph for `c`, or its capital's where the font lacks it.
fn glyph(c: char) -> Option<&'static Glyph> {
    let find = |c: char| {
        let at = GLYPHS.binary_search_by_key(&c, |(c, _)| *c).ok()?;
        Some(&GLYPHS[at].1)
    };
    find(c).or_else(|| find(c.to_ascii_uppercase()))
}

/// The piece from `from` to `to`, turning through `bend`.
fn piece(from: Pt, to: Pt, bend: f64) -> Piece {
    if bend == 0.0 {
        return Piece::Line(to);
    }
    let half = bend / HALF_TURN * std::f64::consts::FRAC_PI_2;
    let across = to - from;
    // The centre is left of an anticlockwise arc's chord, on it for a half
    // circle.
    let off = 0.5 * half.cos() / half.sin();
    Piece::Arc {
        end: to,
        center: (from + to) * 0.5 + Pt::new(-across.y, across.x) * off,
        anticlockwise: bend > 0.0,
    }
}

/// `text` as strokes in board millimetres, centred on `center`, `size`
/// millimetres tall; when `mirrored`, turned left for right, as text on the
/// bottom face is seen from above (and as the Gerber draws it). A character
/// the font lacks takes no ink.
pub fn silk_strokes(text: &str, size: f64, center: Pt, mirrored: bool) -> Vec<ArcPath> {
    let scale = size / CAP_HEIGHT;
    let mut placed = Vec::new();
    let mut pen = 0.0;
    let mut ink = (f64::INFINITY, f64::NEG_INFINITY);
    for c in text.chars() {
        if let Some(glyph) = glyph(c) {
            if !glyph.strokes.is_empty() {
                ink.0 = ink.0.min(pen + f64::from(glyph.left));
                ink.1 = ink.1.max(pen + f64::from(glyph.right));
                placed.push((pen, glyph));
            }
            pen += f64::from(glyph.right) + f64::from(glyph.space);
        }
        pen += f64::from(LETTER_SPACING);
    }

    let middle = (ink.0 + ink.1) / 2.0;
    let side = if mirrored { -scale } else { scale };
    let mut out = Vec::new();
    for (pen, glyph) in placed {
        let place = |x: i16, y: i16| {
            Pt::new(
                center.x + (pen + f64::from(x) - middle) * side,
                center.y + (f64::from(y) - CAP_HEIGHT / 2.0) * scale,
            )
        };
        for stroke in glyph.strokes {
            let pieces: Vec<Piece> = stroke
                .windows(2)
                .map(|pair| {
                    let (x, y, bend) = pair[0];
                    let bend = f64::from(if mirrored { -bend } else { bend });
                    piece(place(x, y), place(pair[1].0, pair[1].1), bend)
                })
                .collect();
            if !pieces.is_empty() {
                let (x, y, _) = stroke[0];
                out.push(ArcPath {
                    start: place(x, y),
                    pieces,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_in_order_and_their_strokes_well_made() {
        assert!(GLYPHS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (c, glyph) in GLYPHS {
            assert!(glyph.left <= glyph.right, "{c:?}");
            for stroke in glyph.strokes {
                assert_eq!(stroke.last().map(|p| p.2), Some(0), "{c:?}");
                for pair in stroke.windows(2) {
                    let bend = pair[0].2;
                    assert!(f64::from(bend.abs()) <= HALF_TURN, "{c:?}");
                    let still = (pair[0].0, pair[0].1) == (pair[1].0, pair[1].1);
                    assert!(bend == 0 || !still, "{c:?}");
                }
            }
        }
    }

    #[test]
    fn round_letters_are_arcs_and_straight_ones_lines() {
        let bends = |text: &str| {
            silk_strokes(text, 1.0, Pt::ORIGIN, false)
                .iter()
                .flat_map(|path| &path.pieces)
                .filter(|piece| matches!(piece, Piece::Arc { .. }))
                .count()
        };
        assert_eq!(bends("AEFHIKLMNTVWXYZ47"), 0);
        for c in "BCDGJOPQRSUabcdefghmnopqrstu01235689".chars() {
            assert!(bends(&c.to_string()) > 0, "{c}");
        }
    }

    #[test]
    fn a_curve_keeps_its_shape_when_mirrored() {
        let flat = |mirrored| -> Vec<Pt> {
            silk_strokes("S2", 2.0, Pt::new(3.0, 1.0), mirrored)
                .iter()
                .flat_map(ArcPath::flat)
                .collect()
        };
        let (plain, turned) = (flat(false), flat(true));
        assert_eq!(plain.len(), turned.len());
        for (a, b) in plain.iter().zip(turned) {
            assert!((a.x + b.x - 6.0).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
            // Between the baseline and a capital's height, or just past it.
            assert!((a.y - 1.0).abs() < 1.05);
        }
    }
}
