//! An example's picture, an SVG of its board as it would look made: green
//! mask, the tracks under it, pads, holes and white silkscreen. Plain shapes
//! with no text, as the app draws it too and has its own fonts. Board
//! millimetres, y turned over (a board's runs up, SVG's down).

use std::collections::HashMap;
use std::fmt::Write;

use anyhow::{Context, Result};
use ecad_core::board::Footprint;
use ecad_core::footprint::FootprintLayer;
use ecad_core::geometry::Pt;
use ecad_core::gerber::styled_polylines;
use ecad_core::model::Drawing;
use ecad_core::reference_spot::drawing_spots;
use ecad_core::{BoardCopper, CopperLayer};

/// How wide the picture says it is: twice what the app shows it at, for
/// screens with small pixels.
const WIDTH: f64 = 480.0;
const SHAPE: f64 = 0.75;
/// Room round the board, of its size.
const MARGIN: f64 = 0.05;

const MASK: &str = "#1f6b45";
const EDGE: &str = "#164d32";
const TOP: &str = "#3f9468";
const BOTTOM: &str = "#195a3a";
const PLATED: &str = "#d8b45a";
const SILK: &str = "#f4f4ee";
const HOLE: &str = "#ffffff";

/// The picture of `drawing`'s board, always 4 by 3 with the board in the
/// middle and nothing behind it.
pub fn draw(drawing: &Drawing, footprints: &HashMap<String, Footprint>) -> Result<String> {
    let page = drawing.board_page_index().context("it has no board")?;
    let board = drawing.pages[page].board.as_ref().context("no board")?;
    let on = board.outline_bounds();
    let wide = on.w.max(on.h / SHAPE) * (1.0 + 2.0 * MARGIN);
    let tall = wide * SHAPE;
    let (left, top) = (
        on.x + on.w / 2.0 - wide / 2.0,
        on.y + on.h / 2.0 + tall / 2.0,
    );
    let xy = |p: Pt| format!("{:.2} {:.2}", p.x - left, top - p.y);
    let path = |points: &[Pt]| {
        let points: Vec<String> = points.iter().map(|&p| xy(p)).collect();
        format!("M{}", points.join("L"))
    };
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH:.0}" height="{:.0}" viewBox="0 0 {wide:.2} {tall:.2}">"#,
        WIDTH * SHAPE
    );
    svg.push('\n');
    let line = |svg: &mut String, d: &str, colour: &str, width: f64| {
        let _ = writeln!(
            svg,
            r#"<path d="{d}" fill="none" stroke="{colour}" stroke-width="{width:.2}" stroke-linecap="round" stroke-linejoin="round"/>"#
        );
    };
    let circle = |svg: &mut String, at: Pt, r: f64, colour: &str| {
        let (x, y) = (at.x - left, top - at.y);
        let _ = writeln!(
            svg,
            r#"<circle cx="{x:.2}" cy="{y:.2}" r="{r:.2}" fill="{colour}"/>"#
        );
    };
    let _ = writeln!(
        svg,
        r#"<path d="{}Z" fill="{MASK}" stroke="{EDGE}" stroke-width="0.3" stroke-linejoin="round"/>"#,
        path(&board.outline)
    );
    for hole in board.cutouts.iter().filter(|c| c.is_area()) {
        let _ = writeln!(
            svg,
            r##"<path d="{}Z" fill="#ffffff" stroke="{EDGE}" stroke-width="0.3" stroke-linejoin="round"/>"##,
            path(&hole.outline)
        );
    }
    for (layer, colour) in [(CopperLayer::Bottom, BOTTOM), (CopperLayer::Top, TOP)] {
        for track in board.tracks.iter().filter(|t| t.layer == layer) {
            line(&mut svg, &path(&track.points), colour, track.width);
        }
    }
    for via in &board.vias {
        circle(&mut svg, via.at, via.diameter / 2.0, TOP);
        circle(&mut svg, via.at, via.drill / 2.0, BOTTOM);
    }

    let spots = drawing_spots(drawing, board, footprints);
    for placed in board.placements.iter().filter(|p| !p.is_bottom()) {
        let Some(footprint) = footprints.get(&placed.footprint) else {
            continue;
        };
        for item in footprint.silk() {
            for run in styled_polylines(item, 24) {
                let run: Vec<Pt> = run.iter().map(|&p| placed.world(p)).collect();
                line(&mut svg, &path(&run), SILK, item.line_width.max(0.15));
            }
        }
        let part = drawing.placement_part(placed);
        let Some(info) = part.and_then(|part| part.info.as_ref()) else {
            continue;
        };
        let (reference, value) = (info.reference(), info.value.clone());
        let mut write = |words: &str, size: f64, at: Pt| {
            for run in ecad_core::gerber::silk_strokes(words, size, at, false) {
                line(&mut svg, &path(&run.flat()), SILK, size * 0.15);
            }
        };
        for text in &footprint.texts {
            if text.hidden || text.back || text.layer != FootprintLayer::Silk {
                continue;
            }
            let Some(words) = placed.shown_text(text, Some((&reference, &value))) else {
                continue;
            };
            write(&words, text.size, placed.world(text.at));
        }
        // One that places no reference gets it clear of the pads, as it's made.
        if let Some(spot) = spots.get(&placed.id) {
            write(&reference, spot.size, spot.at);
        }
    }

    for text in &board.texts {
        if !text.back && text.layer == FootprintLayer::Silk {
            for run in text.strokes() {
                line(&mut svg, &path(&run.flat()), SILK, text.pen());
            }
        }
    }

    // Over the silkscreen, which isn't printed on pads.
    let copper = BoardCopper::new(drawing, footprints);
    for pad in copper.pads.iter().filter(|p| !p.unplated && !p.bottom) {
        match pad.edges() {
            Some(corners) => {
                let _ = writeln!(svg, r#"<path d="{}Z" fill="{PLATED}"/>"#, path(corners));
            }
            None => circle(&mut svg, pad.center, pad.radius, PLATED),
        }
    }
    for pad in &copper.pads {
        if let Some(drill) = pad.drill {
            match pad.slot {
                Some((a, b)) => line(&mut svg, &path(&[a, b]), HOLE, drill),
                None => circle(&mut svg, pad.hole, drill / 2.0, HOLE),
            }
        }
    }
    svg.push_str("</svg>\n");
    Ok(svg)
}

/// Whether two pictures are alike but for their numbers' last digit: a point
/// halfway between two is rounded either way, by the kind of computer.
pub fn is_same(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (pieces(a), pieces(b));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => match (a.parse::<f64>(), b.parse::<f64>()) {
                (Ok(a), Ok(b)) if (a - b).abs() < 0.015 => {}
                _ => return false,
            },
            _ => return false,
        }
    }
}

/// `text` cut into its numbers and what's between them.
fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let numeric = |c: char| c.is_ascii_digit() || c == '.' || c == '-';
    text.split_inclusive(move |c| !numeric(c))
        .flat_map(move |piece| {
            let end = piece.trim_end_matches(|c| !numeric(c)).len();
            [&piece[..end], &piece[end..]]
        })
}

#[cfg(test)]
mod tests {
    use super::is_same;

    #[test]
    fn a_last_digit_rounded_the_other_way_is_the_same_picture() {
        let picture = r##"<path d="M1.25 -0.00L30.10 4.00" fill="#1f6b45"/>"##;
        assert!(is_same(picture, picture));
        assert!(is_same(picture, &picture.replace("1.25", "1.26")));
        assert!(is_same(picture, &picture.replace("-0.00", "0.00")));
        assert!(!is_same(picture, &picture.replace("1.25", "1.27")));
        assert!(!is_same(picture, &picture.replace("6b", "6c")));
        assert!(!is_same(picture, &picture.replace("L30.10 4.00", "")));
    }
}
