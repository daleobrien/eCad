//! New items, centred on the origin and sized to the 10 mm grid.

use super::*;

impl Primitive {
    /// A new primitive centred on the origin, sized to the 10 mm grid.
    pub fn template(kind: PrimitiveKind) -> Primitive {
        let m = GRID_PITCH;
        let p = |x: f64, y: f64| Pt::new(x, y);
        match kind {
            PrimitiveKind::Text => {
                let mut p = Primitive::new(PrimitiveKind::Text, vec![Pt::ORIGIN]);
                p.text = "BC108.3".to_string();
                p.radius = super::edit::TEXT_ARC_RADIUS;
                p
            }
            PrimitiveKind::Line => Primitive::new(PrimitiveKind::Line, vec![p(-m, 0.0), p(m, 0.0)]),
            PrimitiveKind::Rectangle => Primitive::new(
                PrimitiveKind::Rectangle,
                vec![
                    p(-2.0 * m, -3.0 * m),
                    p(-2.0 * m, 3.0 * m),
                    p(2.0 * m, 3.0 * m),
                    p(2.0 * m, -3.0 * m),
                ],
            ),
            PrimitiveKind::Circle3pt => Primitive::new(
                PrimitiveKind::Circle3pt,
                vec![p(-m, 0.0), p(0.0, m), p(0.0, -m)],
            ),
            PrimitiveKind::Circle2pt => {
                Primitive::new(PrimitiveKind::Circle2pt, vec![Pt::ORIGIN, p(2.0 * m, m)])
            }
            PrimitiveKind::Arc3pt => Primitive::new(
                PrimitiveKind::Arc3pt,
                vec![p(-m, 0.0), p(0.0, m), p(m, 0.0)],
            ),
            PrimitiveKind::Arc2pt => Primitive::new(
                PrimitiveKind::Arc2pt,
                vec![Pt::ORIGIN, p(2.0 * m, 0.0), p(0.0, 2.0 * m)],
            ),
            PrimitiveKind::Bezier => Primitive::new(
                PrimitiveKind::Bezier,
                vec![
                    p(-2.0 * m, 0.0),
                    p(-m, 2.0 * m),
                    p(m, -2.0 * m),
                    p(2.0 * m, 0.0),
                ],
            ),
            PrimitiveKind::Pin => {
                let mut p = Primitive::new(PrimitiveKind::Pin, vec![Pt::ORIGIN]);
                p.text = "Name".to_string();
                p.number = 1;
                p.radius = 2.0 * m;
                p
            }
            PrimitiveKind::Wire => Primitive::new(PrimitiveKind::Wire, vec![p(-m, 0.0), p(m, 0.0)]),
            PrimitiveKind::NetLabel => {
                let mut p = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
                p.text = "NET".to_string();
                p
            }
            PrimitiveKind::Bus => {
                let mut p =
                    Primitive::new(PrimitiveKind::Bus, vec![p(-2.0 * m, 0.0), p(2.0 * m, 0.0)]);
                p.text = "D[0..7]".to_string();
                p.line_width = super::bus::WIDTH;
                p
            }
        }
    }
}
