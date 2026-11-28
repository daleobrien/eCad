//! Editing a primitive's shape: control points (the handles you drag) and
//! tidying wires.

use super::*;

impl Primitive {
    pub fn control_points(&self) -> Vec<Pt> {
        match self.kind {
            PrimitiveKind::Text => vec![self.points[0], self.text_anchor()],
            PrimitiveKind::Pin => vec![self.points[0], self.pin_end()],
            _ => self.points.clone(),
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
        let mut out: Vec<Pt> = Vec::new();
        for p in &self.points {
            if out
                .last()
                .map(|last| last.distance(*p) > TOLERANCE)
                .unwrap_or(true)
            {
                out.push(*p);
            }
        }
        let mut i = 1;
        while i + 1 < out.len() {
            let a = out[i] - out[i - 1];
            let b = out[i + 1] - out[i];
            let cross = a.x * b.y - a.y * b.x;
            if cross.abs() < 1e-6 && a.dot(b) > 0.0 {
                out.remove(i);
            } else {
                i += 1;
            }
        }
        if out.len() >= 2 {
            self.points = out;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
