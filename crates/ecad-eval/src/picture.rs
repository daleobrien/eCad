//! A routed board as an SVG (E1 of `docs/evals.md`), one per
//! result, `svg/<board>.<router>.svg`: the outline and cut-outs, the fill
//! faint, tracks coloured by layer (inner ones faint), pads, vias, each
//! open connection as a red straight line and each gate problem as a red
//! ring. Board millimetres, y flipped (board y runs up, SVG's down), as
//! `ecad-core`'s `svg.rs` does for sheets. Plain text, no crate.

use std::fmt::Write;

use ecad_core::geometry::Pt;
use ecad_core::model::Drawing;
use ecad_core::pour::Fill;
use ecad_core::{BoardCopper, CopperLayer};

use crate::judge::Judged;

/// Room round the outline, millimetres.
const MARGIN: f64 = 2.0;

/// Whether a result is drawn: `failed` (the default) draws the results
/// that aren't clean, `all` every one.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pictures {
    Failed,
    All,
}

impl Pictures {
    pub fn by_name(name: &str) -> Option<Self> {
        match name {
            "failed" => Some(Self::Failed),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::All => "all",
        }
    }

    /// Whether a result judged `judged` is drawn.
    pub fn wants(self, judged: &Judged) -> bool {
        self == Self::All || !judged.clean()
    }
}

/// A layer's colour, and how strongly it's drawn: top and bottom full,
/// inner layers faint.
fn layer_style(layer: CopperLayer) -> (&'static str, f64) {
    match layer {
        CopperLayer::Top => ("#d0661e", 0.85),
        CopperLayer::Bottom => ("#2f6fbf", 0.85),
        CopperLayer::Inner(n) => {
            const INNER: [&str; 4] = ["#3a9a4a", "#9a4ab0", "#b0a030", "#30a0a0"];
            (INNER[usize::from(n.saturating_sub(1)) % INNER.len()], 0.35)
        }
    }
}

/// The order layers are painted in: bottom first, top last.
fn depth(layer: CopperLayer) -> i32 {
    match layer {
        CopperLayer::Bottom => 0,
        CopperLayer::Inner(n) => 1 + i32::from(n),
        CopperLayer::Top => 1000,
    }
}

/// What a picture is drawn from.
pub struct Drawn<'a> {
    pub laid: &'a Drawing,
    pub fill: &'a [Fill],
    pub copper: &'a BoardCopper,
    pub open_ends: &'a [(Pt, Pt)],
    pub gate_at: &'a [Pt],
}

impl<'a> From<&'a Judged> for Drawn<'a> {
    fn from(judged: &'a Judged) -> Self {
        Self {
            laid: &judged.laid,
            fill: &judged.fill,
            copper: &judged.laid_copper,
            open_ends: &judged.open_ends,
            gate_at: &judged.gate_at,
        }
    }
}

/// `drawn` as SVG text; `title` heads it.
pub fn draw(drawn: &Drawn, title: &str) -> String {
    let Some(board) = drawn
        .laid
        .board_page_index()
        .and_then(|page| drawn.laid.pages[page].board.as_ref())
    else {
        return String::new();
    };
    // Bounds: the outline and everything on or off it (a pad off the
    // board is a reason it didn't route).
    let mut points: Vec<Pt> = board.outline.clone();
    points.extend(drawn.copper.pads.iter().map(|p| p.center));
    points.extend(board.tracks.iter().flat_map(|t| t.points.iter().copied()));
    if points.is_empty() {
        points.push(Pt::new(0.0, 0.0));
    }
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min) - MARGIN;
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max) + MARGIN;
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min) - MARGIN;
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max) + MARGIN;
    let (w, h) = (max_x - min_x, max_y - min_y + 4.0);
    // Board to picture: x along, y flipped, 4 mm at the top for the title.
    let at = |p: Pt| (p.x - min_x, max_y - p.y + 4.0);
    let xy = |p: Pt| {
        let (x, y) = at(p);
        format!("{x:.3},{y:.3}")
    };
    let path_of = |contours: &[Vec<Pt>]| {
        let mut d = String::new();
        for contour in contours.iter().filter(|c| c.len() >= 2) {
            d.push('M');
            d.push_str(
                &contour
                    .iter()
                    .map(|&p| xy(p))
                    .collect::<Vec<_>>()
                    .join(" L"),
            );
            d.push('Z');
        }
        d
    };

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}mm" height="{:.0}mm" viewBox="0 0 {w:.3} {h:.3}">"#,
        w, h
    );
    let _ = writeln!(svg, "<title>{}</title>", escape(title));
    let _ = writeln!(
        svg,
        r##"<rect width="100%" height="100%" fill="#ffffff"/>"##
    );
    // The title, small enough to fit across.
    let size = (w / (title.chars().count() as f64 * 0.55)).clamp(0.8, 2.4);
    let _ = writeln!(
        svg,
        r##"<text x="1" y="3" font-family="sans-serif" font-size="{size:.2}" fill="#222">{}</text>"##,
        escape(title)
    );

    // Outline and cut-outs.
    if board.outline.len() >= 3 {
        let _ = writeln!(
            svg,
            r##"<path d="{}" fill="#f6f4ea" stroke="#333" stroke-width="0.12"/>"##,
            path_of(std::slice::from_ref(&board.outline))
        );
    }
    for hole in board.cutouts.iter().filter(|c| c.is_area()) {
        let _ = writeln!(
            svg,
            r##"<path d="{}" fill="#ffffff" stroke="#333" stroke-width="0.1"/>"##,
            path_of(std::slice::from_ref(&hole.outline))
        );
    }
    for keepout in board.keepouts.iter().filter(|k| k.is_area()) {
        let _ = writeln!(
            svg,
            r##"<path d="{}" fill="none" stroke="#333" stroke-width="0.1" stroke-dasharray="0.6 0.4"/>"##,
            path_of(std::slice::from_ref(&keepout.outline))
        );
    }

    // The fill, faint, bottom first.
    let mut fills: Vec<_> = drawn.fill.iter().collect();
    fills.sort_by_key(|f| depth(f.layer));
    for fill in fills {
        let (colour, _) = layer_style(fill.layer);
        for piece in &fill.shapes {
            let _ = writeln!(
                svg,
                r#"<path d="{}" fill="{colour}" fill-opacity="0.15" fill-rule="evenodd"/>"#,
                path_of(piece)
            );
        }
    }

    // Tracks, bottom first.
    let mut tracks: Vec<_> = board.tracks.iter().collect();
    tracks.sort_by_key(|t| depth(t.layer));
    for track in tracks.iter().filter(|t| t.points.len() >= 2) {
        let (colour, opacity) = layer_style(track.layer);
        let points: Vec<String> = track.points.iter().map(|&p| xy(p)).collect();
        let _ = writeln!(
            svg,
            r#"<polyline points="{}" fill="none" stroke="{colour}" stroke-opacity="{opacity}" stroke-width="{:.3}" stroke-linecap="round" stroke-linejoin="round"/>"#,
            points.join(" "),
            track.width.max(0.05)
        );
    }

    // Pads.
    for pad in drawn.copper.pads.iter().filter(|p| !p.unplated) {
        let fill = if pad.drill.is_some() {
            "#a08850"
        } else if pad.bottom {
            "#6f8fbf"
        } else {
            "#c09060"
        };
        match pad.edges() {
            Some(corners) => {
                let points: Vec<String> = corners.iter().map(|&p| xy(p)).collect();
                let _ = writeln!(
                    svg,
                    r#"<polygon points="{}" fill="{fill}"/>"#,
                    points.join(" ")
                );
            }
            None => {
                let (x, y) = at(pad.center);
                let _ = writeln!(
                    svg,
                    r#"<circle cx="{x:.3}" cy="{y:.3}" r="{:.3}" fill="{fill}"/>"#,
                    pad.radius
                );
            }
        }
        if let Some(drill) = pad.drill {
            let (x, y) = at(pad.hole);
            let _ = writeln!(
                svg,
                r##"<circle cx="{x:.3}" cy="{y:.3}" r="{:.3}" fill="#ffffff"/>"##,
                drill / 2.0
            );
        }
    }
    for pad in drawn.copper.pads.iter().filter(|p| p.unplated) {
        let (x, y) = at(pad.hole);
        let r = pad.drill.unwrap_or(pad.radius * 2.0) / 2.0;
        let _ = writeln!(
            svg,
            r##"<circle cx="{x:.3}" cy="{y:.3}" r="{r:.3}" fill="#ffffff" stroke="#333" stroke-width="0.08"/>"##
        );
    }

    // Vias.
    for via in &board.vias {
        let (x, y) = at(via.at);
        let _ = writeln!(
            svg,
            r##"<circle cx="{x:.3}" cy="{y:.3}" r="{:.3}" fill="#707070"/><circle cx="{x:.3}" cy="{y:.3}" r="{:.3}" fill="#ffffff"/>"##,
            via.diameter / 2.0,
            via.drill / 2.0
        );
    }

    // What's wrong: open connections, gate problems.
    for &(a, b) in drawn.open_ends {
        let ((x1, y1), (x2, y2)) = (at(a), at(b));
        let _ = writeln!(
            svg,
            r##"<line x1="{x1:.3}" y1="{y1:.3}" x2="{x2:.3}" y2="{y2:.3}" stroke="#e00000" stroke-width="0.15"/>"##
        );
    }
    for &p in drawn.gate_at {
        let (x, y) = at(p);
        let _ = writeln!(
            svg,
            r##"<circle cx="{x:.3}" cy="{y:.3}" r="0.8" fill="none" stroke="#e00000" stroke-width="0.2"/>"##
        );
    }
    svg.push_str("</svg>\n");
    svg
}

/// `text` with `&`, `<` and `>` escaped, for SVG.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
