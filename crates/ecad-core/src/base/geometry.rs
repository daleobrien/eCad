//! Point arithmetic and the maths the Swift app did on `CGPoint` / in
//! `Geometry.swift`. Ported so the numbers come out the same: this is what
//! keeps pins on the grid, wires snapping and circles through three points.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// How close two points must be to count as the same point, in millimetres.
pub const TOLERANCE: f64 = 0.01;

/// A point in sheet millimetres. Serialises as `[x, y]`, matching the file
/// format written by the Swift app and by `Tools/make_starter_library.py`.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const ORIGIN: Pt = Pt { x: 0.0, y: 0.0 };

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// A point `radius` away from the origin at `angle` radians.
    pub fn polar(radius: f64, angle: f64) -> Self {
        Self::new(radius * angle.cos(), radius * angle.sin())
    }

    pub fn length(self) -> f64 {
        // Not `hypot`: it guards against squares too large or small to hold,
        // which no board has, and took a tenth of routing's time.
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }

    pub fn distance(self, other: Pt) -> f64 {
        (self - other).length()
    }

    pub fn dot(self, other: Pt) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// The unit vector in this direction, or `None` for the zero vector.
    pub fn unit(self) -> Option<Pt> {
        let l = self.length();
        (l > 1e-9).then(|| self * (1.0 / l))
    }

    /// This point turned by `angle` radians about `centre`.
    pub fn rotated(self, angle: f64, about: Pt) -> Pt {
        let d = self - about;
        let (s, co) = angle.sin_cos();
        Pt::new(about.x + d.x * co - d.y * s, about.y + d.x * s + d.y * co)
    }

    /// This point mirrored left to right about the vertical line `x = about_x`.
    pub fn mirrored(self, about_x: f64) -> Pt {
        Pt::new(2.0 * about_x - self.x, self.y)
    }

    /// The nearest lattice point for a grid of `grid` millimetres. A grid of
    /// zero (or less) leaves the point alone.
    pub fn snapped(self, grid: f64) -> Pt {
        if grid <= 0.0 {
            return self;
        }
        Pt::new(
            (self.x / grid).round() * grid,
            (self.y / grid).round() * grid,
        )
    }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Pt {
    type Output = Pt;
    fn mul(self, s: f64) -> Pt {
        Pt::new(self.x * s, self.y * s)
    }
}

impl AddAssign for Pt {
    fn add_assign(&mut self, o: Pt) {
        *self = *self + o;
    }
}

impl Neg for Pt {
    type Output = Pt;
    fn neg(self) -> Pt {
        Pt::new(-self.x, -self.y)
    }
}

impl Serialize for Pt {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (self.x, self.y).serialize(s)
    }
}

impl<'de> Deserialize<'de> for Pt {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (x, y) = <(f64, f64)>::deserialize(d)?;
        Ok(Pt::new(x, y))
    }
}

/// A rectangle in sheet millimetres, with the usual origin/minimum corner.
/// (The Swift app used `CGRect`; this is the small part of it we rely on.)
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// The rectangle spanned by two opposite corners.
    pub fn from_corners(a: Pt, b: Pt) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }

    pub fn min_x(&self) -> f64 {
        self.x
    }
    pub fn min_y(&self) -> f64 {
        self.y
    }
    pub fn max_x(&self) -> f64 {
        self.x + self.w
    }
    pub fn max_y(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> Pt {
        Pt::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The smallest rectangle containing both.
    pub fn union(&self, o: Rect) -> Rect {
        let min_x = self.min_x().min(o.min_x());
        let min_y = self.min_y().min(o.min_y());
        let max_x = self.max_x().max(o.max_x());
        let max_y = self.max_y().max(o.max_y());
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// Whether `p` is inside or on the edge.
    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.x && p.x <= self.max_x() && p.y >= self.y && p.y <= self.max_y()
    }

    /// Whether it and `other` meet, if only at an edge.
    pub fn intersects(&self, other: &Rect) -> bool {
        self.min_x() <= other.max_x()
            && other.min_x() <= self.max_x()
            && self.min_y() <= other.max_y()
            && other.min_y() <= self.max_y()
    }

    /// Grown by `d` on every side (shrunk, when it's negative).
    pub fn inset(&self, d: f64) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

/// The bits of maths the original `OSTypes` / `OSGraphic` code did.
pub struct Geometry;

impl Geometry {
    pub const TWO_PI: f64 = std::f64::consts::TAU;

    /// Wrap an angle into `[0, 2π)`.
    pub fn normalize(a: f64) -> f64 {
        let r = a % Self::TWO_PI;
        if r < 0.0 {
            r + Self::TWO_PI
        } else {
            r
        }
    }

    /// The direction to draw text so it reads left to right, or bottom to top
    /// when vertical: `r` turned by half a turn if needed, into `(-π/2, π/2]`.
    pub fn readable(r: f64) -> f64 {
        let mut a = r % Self::TWO_PI;
        let pi = std::f64::consts::PI;
        if a <= -pi {
            a += Self::TWO_PI;
        } else if a > pi {
            a -= Self::TWO_PI;
        }
        if a > pi / 2.0 + 1e-6 {
            a -= pi;
        } else if a <= -pi / 2.0 + 1e-6 {
            a += pi;
        }
        a
    }

    /// Distance from a point to the segment `a`–`b`.
    pub fn distance_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
        Self::square_to_segment(p, a, b).sqrt()
    }

    /// The square of [`Self::distance_to_segment`]: for the least of many,
    /// whose root is then taken once.
    fn square_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
        let ab = b - a;
        let len2 = ab.dot(ab);
        let t = if len2 <= 0.0 {
            0.0
        } else {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        };
        let off = p - (a + ab * t);
        off.dot(off)
    }

    /// The distance from `p` to the closed line through `points`:
    /// [`segment_distance`] from a segment with no length to each of its
    /// sides, the least of them, to the last bit.
    pub fn distance_to_ring(p: Pt, points: &[Pt]) -> f64 {
        let n = points.len();
        let least = (0..n).fold(f64::MAX, |least, i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let off = p - a;
            least
                .min(Self::square_to_segment(p, a, b))
                .min(off.dot(off))
        });
        least.sqrt()
    }

    /// Centre of the circle through three points (the original
    /// `convertThreePointsToTwoPoints`); `None` when the points are collinear.
    pub fn circle_center(p1: Pt, p2: Pt, p3: Pt) -> Option<Pt> {
        let d = 2.0 * (p1.x * (p2.y - p3.y) + p2.x * (p3.y - p1.y) + p3.x * (p1.y - p2.y));
        if d.abs() <= 1e-9 {
            return None;
        }
        let s1 = p1.dot(p1);
        let s2 = p2.dot(p2);
        let s3 = p3.dot(p3);
        let ux = (s1 * (p2.y - p3.y) + s2 * (p3.y - p1.y) + s3 * (p1.y - p2.y)) / d;
        let uy = (s1 * (p3.x - p2.x) + s2 * (p1.x - p3.x) + s3 * (p2.x - p1.x)) / d;
        Some(Pt::new(ux, uy))
    }

    /// The point at `t` on a cubic Bézier.
    pub fn bezier_point(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f64) -> Pt {
        let u = 1.0 - t;
        let a = u * u * u;
        let b = 3.0 * u * u * t;
        let c = 3.0 * u * t * t;
        let d = t * t * t;
        Pt::new(
            a * p0.x + b * p1.x + c * p2.x + d * p3.x,
            a * p0.y + b * p1.y + c * p2.y + d * p3.y,
        )
    }

    /// Distance from a point to a cubic Bézier by a coarse-to-fine search, the
    /// same approach as the original `OSGraphic.distanceFromPoint`.
    pub fn distance_to_bezier(p: Pt, p0: Pt, p1: Pt, p2: Pt, p3: Pt) -> f64 {
        let mut best = p.distance(p0);
        let mut best_t = 0.0f64;
        let mut lo = 0.0f64;
        let mut hi = 1.0f64;
        let mut step = 0.05f64;
        for _ in 0..4 {
            let mut t = lo;
            while t <= hi + 1e-9 {
                let d = p.distance(Self::bezier_point(p0, p1, p2, p3, t));
                if d < best {
                    best = d;
                    best_t = t;
                }
                t += step;
            }
            lo = (best_t - step).max(0.0);
            hi = (best_t + step).min(1.0);
            step /= 10.0;
        }
        best.min(p.distance(p3))
    }
}

/// Ray-casting point-in-polygon test.
pub fn polygon_contains(poly: &[Pt], p: Pt) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[j];
        if (a.y > p.y) != (b.y > p.y) {
            let x = (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
            if p.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// The least distance between two segments (0 if they cross).
pub fn segment_distance(a1: Pt, a2: Pt, b1: Pt, b2: Pt) -> f64 {
    let cross = |o: Pt, a: Pt, b: Pt| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let d1 = cross(b1, b2, a1);
    let d2 = cross(b1, b2, a2);
    let d3 = cross(a1, a2, b1);
    let d4 = cross(a1, a2, b2);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return 0.0;
    }
    Geometry::square_to_segment(a1, b1, b2)
        .min(Geometry::square_to_segment(a2, b1, b2))
        .min(Geometry::square_to_segment(b1, a1, a2))
        .min(Geometry::square_to_segment(b2, a1, a2))
        .sqrt()
}

/// The length of the path through `points`.
pub fn path_length(points: &[Pt]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_contain_their_inside_and_edges() {
        let r = Rect::new(0.0, 0.0, 10.0, 5.0);
        assert!(r.contains(Pt::new(5.0, 2.0)));
        assert!(r.contains(Pt::new(10.0, 5.0)));
        assert!(!r.contains(Pt::new(10.1, 2.0)));
    }
    use std::f64::consts::{FRAC_PI_2, PI};

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    #[test]
    fn point_arithmetic() {
        assert_eq!(pt(1.0, 2.0) + pt(3.0, 4.0), pt(4.0, 6.0));
        assert_eq!(pt(3.0, 4.0) - pt(1.0, 1.0), pt(2.0, 3.0));
        assert_eq!(pt(3.0, 4.0) * 2.0, pt(6.0, 8.0));
        assert_eq!(pt(3.0, 4.0).length(), 5.0);
    }

    #[test]
    fn rotation_is_anticlockwise() {
        let r = pt(1.0, 0.0).rotated(FRAC_PI_2, Pt::ORIGIN);
        assert!((r.x - 0.0).abs() < 1e-12);
        assert!((r.y - 1.0).abs() < 1e-12);
    }

    #[test]
    fn mirror_about_a_vertical_line() {
        assert_eq!(pt(8.0, 3.0).mirrored(5.0), pt(2.0, 3.0));
    }

    #[test]
    fn snapping_to_the_grid() {
        assert_eq!(pt(14.0, 16.0).snapped(10.0), pt(10.0, 20.0));
        assert_eq!(pt(14.0, 16.0).snapped(0.0), pt(14.0, 16.0));
    }

    #[test]
    fn distance_to_a_segment() {
        let d = Geometry::distance_to_segment(pt(5.0, 5.0), pt(0.0, 0.0), pt(10.0, 0.0));
        assert!((d - 5.0).abs() < 1e-12);
        // Beyond the end, the nearest point is the endpoint.
        let d = Geometry::distance_to_segment(pt(15.0, 0.0), pt(0.0, 0.0), pt(10.0, 0.0));
        assert!((d - 5.0).abs() < 1e-12);
    }

    #[test]
    fn circle_through_three_points() {
        let c = Geometry::circle_center(pt(0.0, 0.0), pt(10.0, 0.0), pt(5.0, 5.0)).unwrap();
        assert!((c.x - 5.0).abs() < 1e-9);
        assert!(c.y.abs() < 1e-9);
        assert!(Geometry::circle_center(pt(0.0, 0.0), pt(1.0, 1.0), pt(2.0, 2.0)).is_none());
    }

    #[test]
    fn normalise_and_readable() {
        assert!((Geometry::normalize(-FRAC_PI_2) - 3.0 * FRAC_PI_2).abs() < 1e-9);
        // Upside-down text turns the right way up.
        assert!(Geometry::readable(PI).abs() < 1e-9);
        assert!((Geometry::readable(3.0 * FRAC_PI_2) - FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn bezier_midpoint() {
        let p = Geometry::bezier_point(
            pt(0.0, 0.0),
            pt(0.0, 0.0),
            pt(10.0, 0.0),
            pt(10.0, 0.0),
            0.5,
        );
        assert!((p.x - 5.0).abs() < 1e-12);
        assert!(p.y.abs() < 1e-12);
    }

    #[test]
    fn point_serialises_as_an_array() {
        let json = serde_json::to_string(&pt(420.0, 297.0)).unwrap();
        assert_eq!(json, "[420.0,297.0]");
        let back: Pt = serde_json::from_str(&json).unwrap();
        assert_eq!(back, pt(420.0, 297.0));
    }

    #[test]
    fn polygon_and_segment_helpers() {
        let square = [
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(0.0, 10.0),
        ];
        assert!(polygon_contains(&square, Pt::new(5.0, 5.0)));
        assert!(!polygon_contains(&square, Pt::new(15.0, 5.0)));
        // Crossing segments are zero apart.
        assert_eq!(
            segment_distance(
                Pt::new(0.0, 0.0),
                Pt::new(10.0, 10.0),
                Pt::new(0.0, 10.0),
                Pt::new(10.0, 0.0)
            ),
            0.0
        );
    }
}
