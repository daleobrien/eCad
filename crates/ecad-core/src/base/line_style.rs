//! Dashed, dotted and dash-dotted lines.
//!
//! A style is a repeating pattern of drawn and blank lengths, scaled to the
//! line's width so a thick dashed line has longer dashes. Drawing code that
//! can't dash a path itself splits it with [`dash`]; the SVG export uses the
//! same pattern as a `stroke-dasharray`.

use serde::{Deserialize, Serialize};

use crate::geometry::Pt;

/// How a line is drawn.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

impl LineStyle {
    pub const ALL: [LineStyle; 4] = [
        LineStyle::Solid,
        LineStyle::Dashed,
        LineStyle::Dotted,
        LineStyle::DashDot,
    ];

    pub fn is_solid(&self) -> bool {
        *self == LineStyle::Solid
    }

    pub fn name(self) -> &'static str {
        match self {
            LineStyle::Solid => "Solid",
            LineStyle::Dashed => "Dashed",
            LineStyle::Dotted => "Dotted",
            LineStyle::DashDot => "Dash-dot",
        }
    }

    /// Drawn and blank lengths, in millimetres, alternating and starting
    /// with a drawn one, for a line `width` wide. Empty for a solid line.
    pub fn pattern(self, width: f64) -> Vec<f64> {
        // Thin lines still get dashes big enough to see.
        let u = width.max(0.35);
        match self {
            LineStyle::Solid => Vec::new(),
            LineStyle::Dashed => vec![6.0 * u, 3.0 * u],
            LineStyle::Dotted => vec![u, 2.0 * u],
            LineStyle::DashDot => vec![6.0 * u, 2.0 * u, u, 2.0 * u],
        }
    }

    /// The pattern as an SVG `stroke-dasharray` value, or `None` if solid.
    pub fn dasharray(self, width: f64) -> Option<String> {
        let pattern = self.pattern(width);
        (!pattern.is_empty()).then(|| {
            pattern
                .iter()
                .map(|v| format!("{}", (v * 1000.0).round() / 1000.0))
                .collect::<Vec<_>>()
                .join(" ")
        })
    }
}

/// Split the polyline `points` (closed back to its start if `closed`) into
/// the drawn runs of `pattern`. The pattern carries on round corners, so a
/// dash can bend. An empty pattern gives the whole line back as one run.
pub fn dash(points: &[Pt], closed: bool, pattern: &[f64]) -> Vec<Vec<Pt>> {
    let mut path = points.to_vec();
    if closed && points.len() > 2 {
        path.push(points[0]);
    }
    if path.len() < 2 {
        return Vec::new();
    }
    if pattern.is_empty() || pattern.iter().all(|&v| v <= 0.0) {
        return vec![path];
    }

    let mut runs = Vec::new();
    let mut current: Vec<Pt> = Vec::new();
    let mut phase = 0;
    let mut left = pattern[0];
    for pair in path.windows(2) {
        let (mut a, b) = (pair[0], pair[1]);
        let mut length = a.distance(b);
        if length <= 0.0 {
            continue;
        }
        let dir = (b - a) * (1.0 / length);
        let drawing = |phase: usize| phase.is_multiple_of(2);
        while length > 0.0 {
            if drawing(phase) && current.is_empty() {
                current.push(a);
            }
            let step = left.min(length);
            a += dir * step;
            length -= step;
            left -= step;
            if drawing(phase) {
                current.push(a);
            }
            if left <= 1e-9 {
                if drawing(phase) && current.len() >= 2 {
                    runs.push(std::mem::take(&mut current));
                }
                current.clear();
                phase = (phase + 1) % pattern.len();
                left = pattern[phase];
            }
        }
    }
    if current.len() >= 2 {
        runs.push(current);
    }
    runs
}

/// Points along a cubic Bézier `[p0, control1, control2, p3]`, for dashing.
pub fn bezier_points(points: &[Pt], steps: usize) -> Vec<Pt> {
    if points.len() < 4 {
        return points.to_vec();
    }
    let (p0, c1, c2, p3) = (points[0], points[1], points[2], points[3]);
    (0..=steps.max(1))
        .map(|k| {
            let t = k as f64 / steps.max(1) as f64;
            let s = 1.0 - t;
            p0 * (s * s * s) + c1 * (3.0 * s * s * t) + c2 * (3.0 * s * t * t) + p3 * (t * t * t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    fn close(a: Pt, b: Pt) -> bool {
        a.distance(b) < 1e-9
    }

    #[test]
    fn solid_lines_come_back_whole() {
        let line = [pt(0.0, 0.0), pt(10.0, 0.0)];
        assert_eq!(dash(&line, false, &[]), vec![line.to_vec()]);
        assert!(LineStyle::Solid.pattern(0.5).is_empty());
        assert_eq!(LineStyle::Solid.dasharray(0.5), None);
    }

    #[test]
    fn dashes_repeat_along_a_straight_line() {
        let runs = dash(&[pt(0.0, 0.0), pt(10.0, 0.0)], false, &[2.0, 1.0]);
        // 0–2, 3–5, 6–8, 9–10.
        assert_eq!(runs.len(), 4);
        assert!(close(runs[1][0], pt(3.0, 0.0)) && close(runs[1][1], pt(5.0, 0.0)));
        assert!(close(runs[3][1], pt(10.0, 0.0)));
    }

    #[test]
    fn a_dash_bends_round_a_corner() {
        let runs = dash(
            &[pt(0.0, 0.0), pt(1.0, 0.0), pt(1.0, 5.0)],
            false,
            &[3.0, 1.0],
        );
        assert_eq!(runs[0], vec![pt(0.0, 0.0), pt(1.0, 0.0), pt(1.0, 2.0)]);
        assert!(close(runs[1][0], pt(1.0, 3.0)));
    }

    #[test]
    fn closed_shapes_dash_back_to_the_start() {
        let square = [pt(0.0, 0.0), pt(4.0, 0.0), pt(4.0, 4.0), pt(0.0, 4.0)];
        let total: f64 = dash(&square, true, &[1.0, 1.0])
            .iter()
            .map(|run| run.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>())
            .sum();
        // Half of the 16 mm outline is drawn.
        assert!((total - 8.0).abs() < 1e-9, "{total}");
    }

    #[test]
    fn patterns_scale_with_width_and_have_a_floor() {
        assert_eq!(LineStyle::Dashed.pattern(1.0), vec![6.0, 3.0]);
        assert_eq!(
            LineStyle::Dashed.pattern(0.1),
            LineStyle::Dashed.pattern(0.35)
        );
        assert_eq!(LineStyle::DashDot.pattern(1.0).len(), 4);
        assert_eq!(LineStyle::Dotted.dasharray(1.0).as_deref(), Some("1 2"));
    }

    #[test]
    fn bezier_points_run_from_end_to_end() {
        let curve = [pt(0.0, 0.0), pt(0.0, 10.0), pt(10.0, 10.0), pt(10.0, 0.0)];
        let points = bezier_points(&curve, 16);
        assert_eq!(points.len(), 17);
        assert!(close(points[0], curve[0]) && close(points[16], curve[3]));
    }

    #[test]
    fn styles_serialise_in_snake_case() {
        assert_eq!(
            serde_json::to_string(&LineStyle::DashDot).unwrap(),
            "\"dash_dot\""
        );
    }
}
