//! [`Extent`] for primitives and parts: their bounds, and how far the
//! pointer is from them.

use super::*;

impl Extent for Primitive {
    fn bounds(&self) -> Rect {
        match self.kind {
            PrimitiveKind::Text => text_box(self),
            PrimitiveKind::NetLabel => {
                // The name where it is drawn (see `text_layout`), with its
                // power or ground symbol, or the off-page flag's outline (which
                // covers a plain label's inline name too).
                let Size(w, h) = approx_text_size(&self.text, NET_LABEL_FONT_SIZE);
                let o = self.points[0];
                match self.net_symbol() {
                    Some(symbol) => {
                        let axis = SymbolAxis {
                            axis: symbol.axis,
                            text_distance: symbol.text_distance,
                        };
                        let piece = net_label_piece(&self.text, w, h, o, self.angle, Some(axis));
                        let mut r = piece_bounds(&piece, h);
                        for (a, b) in symbol.segments {
                            r = r.union(Rect::from_corners(a, b).inset(self.line_width / 2.0));
                        }
                        r
                    }
                    None => {
                        let (outline, _) = flag_label(&self.text, w, h, o, self.angle);
                        outline.iter().fold(Rect::from_corners(o, o), |r, &p| {
                            r.union(Rect::from_corners(p, p))
                        })
                    }
                }
            }
            PrimitiveKind::Bus => {
                // The line and its name.
                let r = self.outline_bounds();
                if self.points.len() < 2 || self.text.trim().is_empty() {
                    r
                } else {
                    r.union(crate::bus::name_box(&self.points, self.text.trim()))
                }
            }
            PrimitiveKind::Pin => {
                // The line, its number, and its name where it is drawn.
                let mut r =
                    Rect::from_corners(self.points[0], self.pin_end()).inset(self.line_width / 2.0);
                if let Some((number, name)) = self.pin_label_boxes() {
                    if self.shows_pin_number() {
                        r = r.union(number);
                    }
                    if self.shows_pin_name() {
                        r = r.union(name);
                    }
                }
                r
            }
            _ => {
                let r = self.outline_bounds();
                if r.w == 0.0 && r.h == 0.0 && self.points.is_empty() {
                    return r;
                }
                r.inset(self.line_width / 2.0)
            }
        }
    }

    /// Distance from `p` to the drawn shape. Filled shapes are not treated as
    /// solid here (the app refines this with the real path in Phase 3).
    fn distance_to(&self, p: Pt) -> f64 {
        let raw = match self.kind {
            PrimitiveKind::Line => Geometry::distance_to_segment(p, self.points[0], self.points[1]),
            PrimitiveKind::Wire | PrimitiveKind::Bus => self
                .points
                .windows(2)
                .map(|w| Geometry::distance_to_segment(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min),
            PrimitiveKind::Rectangle => (0..self.points.len())
                .map(|i| {
                    Geometry::distance_to_segment(
                        p,
                        self.points[i],
                        self.points[(i + 1) % self.points.len()],
                    )
                })
                .fold(f64::INFINITY, f64::min),
            PrimitiveKind::Circle2pt
            | PrimitiveKind::Circle3pt
            | PrimitiveKind::Arc2pt
            | PrimitiveKind::Arc3pt => match self.arc() {
                Some(a) => {
                    let d = p.distance(a.center);
                    if a.is_full_circle()
                        || Geometry::normalize((p - a.center).angle() - a.start) <= a.sweep
                    {
                        (d - a.radius).abs()
                    } else {
                        let s = a.center + Pt::polar(a.radius, a.start);
                        let e = a.center + Pt::polar(a.radius, a.start + a.sweep);
                        p.distance(s).min(p.distance(e))
                    }
                }
                None => self
                    .points
                    .windows(2)
                    .map(|w| Geometry::distance_to_segment(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min),
            },
            PrimitiveKind::Bezier => Geometry::distance_to_bezier(
                p,
                self.points[0],
                self.points[1],
                self.points[2],
                self.points[3],
            ),
            PrimitiveKind::Pin => {
                // On the line, or anywhere on its number or shown name.
                let line = Geometry::distance_to_segment(p, self.points[0], self.pin_end());
                let on_label = self.pin_label_boxes().is_some_and(|(number, name)| {
                    (self.shows_pin_number() && number.contains(p))
                        || (self.shows_pin_name() && name.contains(p))
                });
                if on_label {
                    0.0
                } else {
                    line
                }
            }
            PrimitiveKind::Text | PrimitiveKind::NetLabel => {
                // Anywhere on the words (or a power or ground symbol) counts,
                // not just the anchor point.
                let b = self.bounds();
                let dx = (b.x - p.x).max(p.x - b.max_x()).max(0.0);
                let dy = (b.y - p.y).max(p.y - b.max_y()).max(0.0);
                dx.hypot(dy).min(p.distance(self.points[0]))
            }
        };
        (raw - self.line_width / 2.0).max(0.0)
    }
}

impl Extent for Part {
    fn bounds(&self) -> Rect {
        self.visible_items()
            .map(|i| i.bounds())
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| Rect::from_corners(self.reference_point(), self.reference_point()))
    }

    fn distance_to(&self, p: Pt) -> f64 {
        self.visible_items()
            .map(|i| i.distance_to(p))
            .fold(f64::INFINITY, f64::min)
    }
}

impl Primitive {
    /// The bounds of the geometric outline (before line width).
    pub(crate) fn outline_bounds(&self) -> Rect {
        match self.kind {
            PrimitiveKind::Line | PrimitiveKind::Rectangle | PrimitiveKind::Wire => {
                points_bounds(&self.points)
            }
            PrimitiveKind::Circle2pt
            | PrimitiveKind::Circle3pt
            | PrimitiveKind::Arc2pt
            | PrimitiveKind::Arc3pt => match self.arc() {
                Some(a) => arc_bounds(&a),
                None => points_bounds(&self.points),
            },
            PrimitiveKind::Bezier => {
                let pts = &self.points;
                let mut r = Rect::from_corners(pts[0], pts[0]);
                for k in 0..=64 {
                    let t = k as f64 / 64.0;
                    let q = Geometry::bezier_point(pts[0], pts[1], pts[2], pts[3], t);
                    r = r.union(Rect::from_corners(q, q));
                }
                r
            }
            _ => points_bounds(&self.points),
        }
    }
}

fn points_bounds(points: &[Pt]) -> Rect {
    match points.first() {
        None => Rect::new(0.0, 0.0, 0.0, 0.0),
        Some(first) => {
            let mut r = Rect::from_corners(*first, *first);
            for p in points {
                r = r.union(Rect::from_corners(*p, *p));
            }
            r
        }
    }
}

fn arc_bounds(a: &Arc) -> Rect {
    let steps = 48;
    let mut r: Option<Rect> = None;
    for k in 0..=steps {
        let ang = a.start + a.sweep * (k as f64 / steps as f64);
        let p = a.center + Pt::polar(a.radius, ang);
        r = Some(match r {
            Some(rect) => rect.union(Rect::from_corners(p, p)),
            None => Rect::from_corners(p, p),
        });
    }
    r.unwrap_or_else(|| Rect::from_corners(a.center, a.center))
}

fn text_box(p: &Primitive) -> Rect {
    let size = approx_text_size(&p.text, TEXT_FONT_SIZE);
    let center = if p.radius < 0.5 {
        p.points[0]
    } else {
        p.text_anchor()
    };
    Rect::new(
        center.x - size.0 / 2.0,
        center.y - size.1 / 2.0,
        size.0,
        size.1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_net_labels_are_hit_anywhere_on_their_words() {
        for kind in [PrimitiveKind::Text, PrimitiveKind::NetLabel] {
            let mut label = Primitive::new(kind, vec![Pt::new(0.0, 0.0)]);
            label.text = "LONG_NET_NAME".to_string();
            let b = label.bounds();
            assert!(b.w > 5.0, "{kind:?} {b:?}");
            // The far end of the words, well away from the anchor.
            let far = Pt::new(b.max_x() - 0.5, b.y + b.h / 2.0);
            assert!(far.distance(Pt::new(0.0, 0.0)) > 5.0);
            assert_eq!(label.distance_to(far), 0.0, "{kind:?}");
            // Just outside the words is a small distance, not zero.
            let outside = Pt::new(b.max_x() + 2.0, b.y + b.h / 2.0);
            assert!((label.distance_to(outside) - (2.0 - label.line_width / 2.0)).abs() < 1e-9);
        }
    }
}
