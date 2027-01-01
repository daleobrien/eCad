//! Editing a primitive's shape: control points (the handles you drag) and
//! tidying wires.

use super::*;

/// A text whose arc is smaller than this is straight.
const STRAIGHT_BELOW: f64 = 0.5;

/// The radius of a new text's arc.
pub(super) const TEXT_ARC_RADIUS: f64 = 2.0 * GRID_PITCH;

impl Primitive {
    pub fn control_points(&self) -> Vec<Pt> {
        match self.kind {
            PrimitiveKind::Text if self.is_straight_text() => vec![self.points[0]],
            PrimitiveKind::Text => vec![self.points[0], self.text_anchor()],
            PrimitiveKind::Pin => vec![self.points[0], self.pin_end()],
            _ => self.points.clone(),
        }
    }

    /// Whether this is text in a straight line, not along an arc.
    pub fn is_straight_text(&self) -> bool {
        self.kind == PrimitiveKind::Text && self.radius < STRAIGHT_BELOW
    }

    /// Lay a text out in a straight line, or along an arc. The middle of
    /// the words stays where it is, facing the same way.
    pub fn set_straight_text(&mut self, straight: bool) {
        if self.kind != PrimitiveKind::Text || self.is_straight_text() == straight {
            return;
        }
        if straight {
            self.points[0] = self.text_anchor();
            self.radius = 0.0;
        } else {
            let middle = self.points[0];
            self.radius = TEXT_ARC_RADIUS;
            self.points[0] = middle - (self.text_anchor() - middle);
        }
    }

    /// Point on the text's arc at the middle of the text.
    pub fn text_anchor(&self) -> Pt {
        self.points[0]
            + Pt::new(
                self.radius * self.angle.sin(),
                self.radius * self.angle.cos(),
            )
    }

    pub fn pin_end(&self) -> Pt {
        self.points[0] + Pt::polar(self.radius, self.angle)
    }

    /// Whether a control point should snap to the grid when released.
    pub fn snaps_control_point(&self, index: usize) -> bool {
        !(self.kind == PrimitiveKind::Text && index == 1)
    }

    pub fn move_control_point(&mut self, i: usize, q: Pt) {
        match self.kind {
            PrimitiveKind::Text => {
                if i == 0 {
                    self.move_by(q - self.points[0]);
                } else {
                    let v = q - self.points[0];
                    self.radius = v.length().max(1.0);
                    self.angle = v.x.atan2(v.y);
                }
            }
            PrimitiveKind::Pin => {
                if i == 0 {
                    self.move_by(q - self.points[0]);
                } else {
                    let v = q - self.points[0];
                    self.radius = v.length().max(2.0);
                    self.angle = v.y.atan2(v.x);
                }
            }
            PrimitiveKind::Rectangle => self.move_rectangle_corner(i, q),
            PrimitiveKind::Circle2pt => {
                if i == 0 {
                    self.move_by(q - self.points[0]);
                } else if let Some(p) = self.points.get_mut(1) {
                    *p = q;
                }
            }
            PrimitiveKind::Arc2pt => {
                let c = self.points[0];
                if i == 0 {
                    self.move_by(q - c);
                } else if self.points.len() >= 3 {
                    self.points[i] = q;
                    let r = (q - c).length();
                    let other = if i == 1 { 2 } else { 1 };
                    if let Some(u) = (self.points[other] - c).unit() {
                        self.points[other] = c + u * r;
                    }
                }
            }
            _ => {
                if let Some(p) = self.points.get_mut(i) {
                    *p = q;
                }
            }
        }
    }

    /// Keep a rectangle rectangular (in its own rotation) while a corner is dragged.
    fn move_rectangle_corner(&mut self, i: usize, q: Pt) {
        if self.points.len() < 4 {
            return;
        }
        let opposite = self.points[(i + 2) % 4];
        let axis_x = (self.points[3] - self.points[0])
            .unit()
            .or_else(|| (self.points[2] - self.points[1]).unit())
            .unwrap_or(Pt::new(1.0, 0.0));
        let axis_y = Pt::new(-axis_x.y, axis_x.x);
        let diag = q - opposite;
        let along_x = opposite + axis_x * diag.dot(axis_x);
        let along_y = opposite + axis_y * diag.dot(axis_y);
        self.points[i] = opposite + axis_x * diag.dot(axis_x) + axis_y * diag.dot(axis_y);
        if i % 2 == 0 {
            self.points[(i + 1) % 4] = along_x;
            self.points[(i + 3) % 4] = along_y;
        } else {
            self.points[(i + 1) % 4] = along_y;
            self.points[(i + 3) % 4] = along_x;
        }
    }

    /// Drop repeated corners and corners in the middle of a straight run.
    pub fn simplify_wire(&mut self) {
        if self.kind != PrimitiveKind::Wire {
            return;
        }
        let out = crate::path_tidy::straighten(&self.points);
        if out.len() >= 2 {
            self.points = out;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_straightened_stays_put_and_curves_back() {
        for angle in [0.0, 0.7, 3.0] {
            let mut text = Primitive::template(PrimitiveKind::Text);
            text.angle = angle;
            let (origin, middle) = (text.points[0], text.text_anchor());
            text.set_straight_text(true);
            assert!(text.is_straight_text());
            assert!(text.points[0].distance(middle) < 1e-9);
            // One handle, so a drag can't bend it.
            assert_eq!(text.control_points().len(), 1);
            text.set_straight_text(false);
            assert!(!text.is_straight_text());
            assert!(text.points[0].distance(origin) < 1e-9);
            assert_eq!(text.control_points().len(), 2);
        }
    }

    #[test]
    fn simplify_drops_collinear_corners() {
        let mut wire = Primitive::new(
            PrimitiveKind::Wire,
            vec![Pt::new(0.0, 0.0), Pt::new(5.0, 0.0), Pt::new(10.0, 0.0)],
        );
        wire.simplify_wire();
        assert_eq!(wire.points, vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)]);
    }
}
