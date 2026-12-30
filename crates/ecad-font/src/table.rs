//! A font as the table `gerber/font.rs` lays text out with. It holds each
//! glyph's left and right edge as the font has them, so fitting arcs doesn't
//! change the spacing.

use std::collections::BTreeMap;
use std::fmt::Write;

use anyhow::{bail, ensure, Context, Result};

use crate::bene::{Font, Point};
use crate::fit_arcs::{self, arc_points, fit, to_line};

/// The table's units in one of the font's.
const SCALE: f64 = 100.0;
/// A half circle's bend in the table.
const HALF_TURN: i32 = 900;
/// How many degrees a bulge of 1 turns through.
const DEGREES: f64 = 20.0;

/// Points, and the bend of the piece leaving each, in the table's units.
pub type Stroke = Vec<(i32, i32, i32)>;

#[derive(Default)]
pub struct Outline {
    left: i32,
    right: i32,
    space: i32,
    pub strokes: Vec<Stroke>,
}

/// Every glyph with those it's drawn on top of put in, which come before it
/// in the file, and with arcs if they're to be `fitted`.
pub fn outlines(font: &Font, fitted: bool) -> Result<BTreeMap<char, Outline>> {
    let mut out: BTreeMap<char, Outline> = BTreeMap::new();
    for glyph in &font.glyphs {
        let mut outline = Outline::default();
        let mut edges = Vec::new();
        for on in &glyph.refs {
            let on = out
                .get(on)
                .with_context(|| format!("{:?} is on {on:?}, not there yet", glyph.letter))?;
            outline.strokes.extend(on.strokes.iter().cloned());
            if !on.strokes.is_empty() {
                edges.extend([on.left, on.right]);
            }
            outline.space = on.space;
        }
        for polyline in &glyph.polylines {
            let made = stroke(polyline, fitted);
            outline
                .strokes
                .push(made.with_context(|| format!("{:?}", glyph.letter))?);
            edges.extend(polyline.iter().map(|p| scaled(p.0)));
        }
        if let Some(space) = glyph.space {
            outline.space = scaled(space);
        }
        outline.left = edges.iter().copied().min().unwrap_or(0);
        outline.right = edges.iter().copied().max().unwrap_or(0);
        out.insert(glyph.letter, outline);
    }
    Ok(out)
}

fn scaled(value: f64) -> i32 {
    (value * SCALE).round_ties_even() as i32
}

/// `points` as they're written, with arcs fitted if they have none.
fn stroke(points: &[Point], fitted: bool) -> Result<Stroke> {
    let bulges = points.iter().any(|p| p.2.is_some_and(|bulge| bulge != 0.0));
    if !fitted || bulges {
        // A bulge on the last point has no piece to bend.
        let last = points.len() - 1;
        let bend = |i: usize, bulge: Option<f64>| match bulge {
            Some(bulge) if i < last => scaled(bulge),
            _ => 0,
        };
        let points = points.iter().enumerate();
        return Ok(points
            .map(|(i, &(x, y, bulge))| (scaled(x), scaled(y), bend(i, bulge)))
            .collect());
    }
    let line: Vec<fit_arcs::Point> = points.iter().map(|p| (p.0, p.1)).collect();
    let stroke: Stroke = fit(&line)
        .into_iter()
        .map(|(x, y, sweep)| (scaled(x), scaled(y), scaled(sweep.to_degrees() / DEGREES)))
        .collect();
    check(&line, &stroke)?;
    Ok(stroke)
}

/// Fails where the fitted `stroke`, as it's written, strays from `line`.
fn check(line: &[fit_arcs::Point], stroke: &Stroke) -> Result<()> {
    let at = |x: i32, y: i32| (f64::from(x) / SCALE, f64::from(y) / SCALE);
    let mut drawn = vec![at(stroke[0].0, stroke[0].1)];
    for (from, to) in stroke.iter().zip(&stroke[1..]) {
        let bend = from.2;
        ensure!(bend.abs() <= HALF_TURN, "an arc of over half a turn");
        let sweep = (f64::from(bend) / SCALE * DEGREES).to_radians();
        let arc = arc_points(at(from.0, from.1), at(to.0, to.1), sweep);
        drawn.extend(arc);
    }
    if line.len() < 2 || drawn.len() < 2 {
        return Ok(());
    }
    let most = fit_arcs::TOLERANCE + 0.02;
    ensure!(
        drawn.iter().all(|&p| to_line(p, line) <= most)
            && line.iter().all(|&p| to_line(p, &drawn) <= most),
        "the arcs fitted to {line:?} stray from it"
    );
    Ok(())
}

/// The table as Rust, made from the file called `source`.
pub fn write(font: &Font, outlines: &BTreeMap<char, Outline>, source: &str) -> Result<String> {
    if !font.about("monospace_width").is_empty() {
        bail!("fonts with letters all one width aren't read yet");
    }
    let about = |key: &str| font.about(key).last().map_or("", String::as_str);
    let mut named = match about("name") {
        "" => "FontoBene font".to_string(),
        name => name.to_string(),
    };
    if !about("version").is_empty() {
        let _ = write!(named, " {}", about("version"));
    }
    if !about("id").is_empty() {
        let _ = write!(named, " ({})", about("id"));
    }
    let spacing = match about("letter_spacing") {
        "" => 0.0,
        spacing => spacing.parse().context("letter_spacing isn't a number")?,
    };

    let mut out = format!(
        "//! The stroke font's glyphs, made by `ecad-font` (`crates/ecad-font`) from\n\
         //! `{source}`: change that, not this. `font.rs` lays them out.\n\
         //!\n\
         //! Font: {named}\n"
    );
    for author in font.about("author") {
        let _ = writeln!(out, "//! Author: {author}");
    }
    if !about("license").is_empty() {
        let _ = writeln!(out, "//! License: {}", about("license"));
    }
    let _ = write!(
        out,
        "\nuse super::font::Glyph;\n\
         \n\
         /// Between letters, in the table's units.\n\
         pub(super) const LETTER_SPACING: i16 = {};\n\
         \n\
         /// Every glyph, in the order of their characters.\n\
         #[rustfmt::skip]\n\
         pub(super) static GLYPHS: &[(char, Glyph)] = &[\n",
        scaled(spacing)
    );
    for (letter, glyph) in outlines {
        let strokes: Vec<String> = glyph.strokes.iter().map(points).collect();
        let _ = writeln!(
            out,
            "    ({}, Glyph {{ left: {}, right: {}, space: {}, strokes: &[{}] }}),",
            quoted(*letter),
            glyph.left,
            glyph.right,
            glyph.space,
            strokes.join(",")
        );
    }
    out.push_str("];\n");
    Ok(out)
}

fn points(stroke: &Stroke) -> String {
    let points = stroke
        .iter()
        .map(|(x, y, bend)| format!("({x},{y},{bend})"));
    format!("&[{}]", points.collect::<Vec<_>>().join(","))
}

/// `letter` as Rust has it, by its code unless it's plain ASCII.
fn quoted(letter: char) -> String {
    match letter {
        '\'' => r"'\''".to_string(),
        '\\' => r"'\\'".to_string(),
        ' '..='~' => format!("'{letter}'"),
        _ => format!("'\\u{{{:X}}}'", u32::from(letter)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bene::parse;

    /// NewStroke's own `!`, as it's in `glyphs.rs`, and a glyph on it.
    const FONT: &str = "[font]\nname = Try\nletter_spacing = 1.8\n---\n\
        [0021]\n.43,.86;.86,.43;.43,0;0,.43;.43,.86;.43,0\n\
        .43,3.43;0,8.57;.43,9;.86,8.57;.43,3.43;.43,9\n\
        [00A1]\n@0021\n~3.6\n";

    #[test]
    fn a_dot_keeps_its_corners_and_a_stem_gets_its_arcs() {
        let font = parse(FONT).unwrap();
        let made = write(&font, &outlines(&font, true).unwrap(), "try.bene").unwrap();
        let strokes = "strokes: &[&[(43,86,0),(86,43,0),(43,0,0),(0,43,0),(43,86,0),(43,0,0)],\
            &[(43,343,0),(0,857,-298),(13,884,-75),(43,900,-75),(73,884,-298),(86,857,0),\
            (43,343,0),(43,900,0)]] }),\n";
        for line in [
            "LETTER_SPACING: i16 = 180;\n".to_string(),
            format!("    ('!', Glyph {{ left: 0, right: 86, space: 0, {strokes}"),
            format!("    ('\\u{{A1}}', Glyph {{ left: 0, right: 86, space: 360, {strokes}"),
        ] {
            assert!(made.contains(&line), "{line}\nisn't in\n{made}");
        }
        let straight = outlines(&font, false).unwrap();
        assert!(straight[&'!'].strokes[1].iter().all(|p| p.2 == 0));
        assert_eq!(straight[&'!'].strokes[1].len(), 6);
    }

    #[test]
    fn a_fonts_own_arcs_are_kept_and_a_glyph_on_a_later_one_is_refused() {
        let font = parse("---\n[0041]\n0,0,9;1,0,4\n").unwrap();
        let made = outlines(&font, true).unwrap();
        assert_eq!(made[&'A'].strokes, [[(0, 0, 900), (100, 0, 0)]]);
        let font = parse("---\n[0041]\n@0042\n[0042]\n0,0;1,0\n").unwrap();
        assert!(outlines(&font, true).is_err());
    }
}
