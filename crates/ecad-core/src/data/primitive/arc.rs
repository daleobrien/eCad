//! Circles and arcs: the arc a curved primitive draws.

use super::*;

/// The circle or arc a primitive draws, if it is one of the curved kinds.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Arc {
    pub center: Pt,
    pub radius: f64,
    /// Start angle, radians anticlockwise from +x.
    pub start: f64,
    /// Anticlockwise sweep in radians; 2π for a full circle.
    pub sweep: f64,
}

impl Arc {
    pub fn is_full_circle(&self) -> bool {
        self.sweep >= Geometry::TWO_PI - 1e-6
    }
}

impl Primitive {
    pub fn arc(&self) -> Option<Arc> {
        match self.kind {
            PrimitiveKind::Circle2pt => {
                let r = self.points[0].distance(self.points[1]);
                (r > 1e-6).then(|| Arc {
                    center: self.points[0],
                    radius: r,
                    start: 0.0,
                    sweep: Geometry::TWO_PI,
                })
            }
            PrimitiveKind::Circle3pt => {
                let c = Geometry::circle_center(self.points[0], self.points[1], self.points[2])?;
                Some(Arc {
                    center: c,
                    radius: self.points[0].distance(c),
                    start: 0.0,
                    sweep: Geometry::TWO_PI,
                })
            }
            PrimitiveKind::Arc2pt => {
                let c = self.points[0];
                let r = self.points[1].distance(c);
                if r <= 1e-6 {
                    return None;
                }
                let a0 = (self.points[1] - c).angle();
                let a1 = (self.points[2] - c).angle();
                let mut sweep = Geometry::normalize(a1 - a0);
                if sweep < 1e-6 {
                    sweep = Geometry::TWO_PI;
                }
                Some(Arc {
                    center: c,
                    radius: r,
                    start: a0,
                    sweep,
                })
            }
            PrimitiveKind::Arc3pt => {
                let c = Geometry::circle_center(self.points[0], self.points[1], self.points[2])?;
                let r = self.points[0].distance(c);
                let a0 = (self.points[0] - c).angle();
                let am = (self.points[1] - c).angle();
                let a1 = (self.points[2] - c).angle();
                let sweep = Geometry::normalize(a1 - a0);
                if Geometry::normalize(am - a0) <= sweep {
                    Some(Arc {
                        center: c,
                        radius: r,
                        start: a0,
                        sweep,
                    })
                } else {
                    Some(Arc {
                        center: c,
                        radius: r,
                        start: a1,
                        sweep: Geometry::normalize(a0 - a1),
                    })
                }
            }
            _ => None,
        }
    }
}
