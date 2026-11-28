//! Templates, control points, transforms, hit testing and measurements for
//! primitives and parts (the job of `OSGraphicLine` / `Rectangle` / `Circle` /
//! `Bezier`, `OSText` and `OSPin` in the original).
//!
//! Text metrics come from the platform font system; the exact glyph layout the
//! Swift app did with `NSAttributedString` is replaced in the GPUI app (Phase 3).
//! Here, text is measured with a small approximation so bounds and hit testing
//! still work without a window.

use crate::geometry::{Geometry, Pt, Rect};
use crate::model::{LabelField, NetStyle, Part, Primitive, PrimitiveKind, Size};
use crate::netlist::TOLERANCE;
use crate::text_layout::{net_label_piece, piece_bounds, pin_pieces, SymbolAxis};
use crate::GRID_PITCH;

/// Font sizes used by the original (`Primitive.textFontSize` etc.).
pub const TEXT_FONT_SIZE: f64 = 5.0;
pub const PIN_FONT_SIZE: f64 = 3.5;
pub const NET_LABEL_FONT_SIZE: f64 = 4.0;

/// A rough width/height for a run of text, until the real font metrics are
/// available. Average glyph width is taken as 0.6 em.
pub fn approx_text_size(text: &str, font: f64) -> Size {
    Size::new(text.chars().count() as f64 * font * 0.6, font)
}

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

/// The lines of a power or ground symbol, and how far from the wire its name
/// starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetSymbol {
    pub segments: Vec<(Pt, Pt)>,
    /// Closed shapes drawn solid (the power arrow's head).
    pub solid: Vec<Vec<Pt>>,
    pub text_distance: f64,
    /// Unit vector from the attachment point along the symbol.
    pub axis: Pt,
}

impl Primitive {
    // MARK: - New parts

    /// A new primitive centred on the origin, sized to the 10 mm grid.
    pub fn template(kind: PrimitiveKind) -> Primitive {
        let m = GRID_PITCH;
        let p = |x: f64, y: f64| Pt::new(x, y);
        match kind {
            PrimitiveKind::Text => {
                let mut p = Primitive::new(PrimitiveKind::Text, vec![Pt::ORIGIN]);
                p.text = "BC108.3".to_string();
                p.radius = 2.0 * m;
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
        }
    }

    // MARK: - Control points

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

    // MARK: - Transforms

    pub fn move_by(&mut self, d: Pt) {
        for p in &mut self.points {
            *p += d;
        }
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

    pub fn rotate(&mut self, a: f64, about: Pt) {
        for p in &mut self.points {
            *p = p.rotated(a, about);
        }
        match self.kind {
            PrimitiveKind::Text | PrimitiveKind::NetLabel => self.angle -= a,
            PrimitiveKind::Pin => self.angle += a,
            _ => {}
        }
    }

    pub fn mirror(&mut self, about_x: f64) {
        for p in &mut self.points {
            *p = p.mirrored(about_x);
        }
        match self.kind {
            PrimitiveKind::Arc2pt => {
                if self.points.len() >= 3 {
                    self.points.swap(1, 2);
                }
            }
            PrimitiveKind::Text | PrimitiveKind::NetLabel => self.angle = -self.angle,
            PrimitiveKind::Pin => self.angle = std::f64::consts::PI - self.angle,
            _ => {}
        }
    }

    // MARK: - Arcs and circles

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

    /// Where a pin's number and name are drawn, as (number, name) boxes in
    /// sheet millimetres. The name's box is there even when the name is empty
    /// or hidden, so it can be clicked to type one.
    pub fn pin_label_boxes(&self) -> Option<(Rect, Rect)> {
        if self.kind != PrimitiveKind::Pin || self.points.is_empty() {
            return None;
        }
        let number = self.number.to_string();
        let number_size = approx_text_size(&number, PIN_FONT_SIZE);
        let name_size = approx_text_size(&self.text, PIN_FONT_SIZE);
        let name_width = name_size.0.max(3.0);
        let pieces = pin_pieces(
            (&number, number_size.0),
            Some((&self.text, name_width)),
            self.points[0],
            self.angle,
            self.radius.max(1.0),
        );
        let height = number_size.1.max(name_size.1);
        Some((
            piece_bounds(&pieces[0], height),
            piece_bounds(&pieces[1], height),
        ))
    }

    /// A turned-off part label (see [`Part::set_label`]).
    pub fn is_hidden(&self) -> bool {
        self.hidden == Some(true)
    }

    /// Whether the item can be dashed or dotted: drawn lines and shapes, not
    /// wires, pins or text.
    pub fn can_style(&self) -> bool {
        matches!(
            self.kind,
            PrimitiveKind::Line
                | PrimitiveKind::Rectangle
                | PrimitiveKind::Circle2pt
                | PrimitiveKind::Circle3pt
                | PrimitiveKind::Arc2pt
                | PrimitiveKind::Arc3pt
                | PrimitiveKind::Bezier
        )
    }

    pub fn can_fill(&self) -> bool {
        !matches!(
            self.kind,
            PrimitiveKind::Line
                | PrimitiveKind::Text
                | PrimitiveKind::Pin
                | PrimitiveKind::Wire
                | PrimitiveKind::NetLabel
        )
    }

    // MARK: - Pins and net symbols

    /// The pin's drawn line, split into two pieces with a gap for its number.
    pub fn pin_segments(&self) -> Vec<(Pt, Pt)> {
        if self.points.is_empty() {
            return Vec::new();
        }
        let o = self.points[0];
        let length = self.radius.max(1.0);
        let dir = Pt::polar(1.0, self.angle);
        let end = o + dir * length;
        let mid = o + dir * (length / 2.0);
        let number_width = approx_text_size(&self.number.to_string(), PIN_FONT_SIZE).0;
        let gap = (number_width + 1.0).min(length * 0.8);
        vec![(o, mid - dir * (gap / 2.0)), (mid + dir * (gap / 2.0), end)]
    }

    /// The lines of a power or ground symbol, or `None` for a plain label.
    pub fn net_symbol(&self) -> Option<NetSymbol> {
        let style = self.net_style.unwrap_or(NetStyle::Label);
        if self.kind != PrimitiveKind::NetLabel || style == NetStyle::Label {
            return None;
        }
        let out = Pt::new((-self.angle).cos(), (-self.angle).sin());
        let axis = if style.points_up() {
            Pt::new(-out.y, out.x)
        } else {
            Pt::new(out.y, -out.x)
        };
        let o = self.points[0];
        let stem = 4.0;
        let at = |along: f64, across: f64| o + axis * along + out * across;
        let outline = |corners: [Pt; 3]| -> Vec<(Pt, Pt)> {
            let c = corners;
            vec![(c[0], c[1]), (c[1], c[2]), (c[2], c[0])]
        };
        let mut symbol = NetSymbol {
            segments: vec![(o, at(stem, 0.0))],
            solid: Vec::new(),
            text_distance: stem,
            axis,
        };
        match style {
            NetStyle::Label => return None,
            NetStyle::PowerBar => symbol.segments.push((at(stem, -3.0), at(stem, 3.0))),
            NetStyle::PowerArrow => {
                let head = [at(stem, -1.5), at(stem + 2.5, 0.0), at(stem, 1.5)];
                symbol.segments.extend(outline(head));
                symbol.solid.push(head.to_vec());
                symbol.text_distance = stem + 2.5;
            }
            NetStyle::Ground => {
                for (i, half) in [3.0, 2.0, 1.0].into_iter().enumerate() {
                    let d = stem + 1.2 * i as f64;
                    symbol.segments.push((at(d, -half), at(d, half)));
                }
                symbol.text_distance = stem + 2.4;
            }
            NetStyle::SignalGround => {
                let tri = [at(stem, -3.0), at(stem, 3.0), at(stem + 3.0, 0.0)];
                symbol.segments.extend(outline(tri));
                symbol.text_distance = stem + 3.0;
            }
            NetStyle::Chassis => {
                symbol.segments.push((at(stem, -3.0), at(stem, 3.0)));
                for x in [-3.0, 0.0, 3.0] {
                    symbol.segments.push((at(stem, x), at(stem + 2.0, x - 1.5)));
                }
                symbol.text_distance = stem + 2.0;
            }
        }
        Some(symbol)
    }

    /// Length of the underline drawn beneath a net label's name.
    pub fn net_label_length(&self) -> f64 {
        approx_text_size(&self.text, NET_LABEL_FONT_SIZE).0 + 2.0
    }

    // MARK: - Measurement

    pub fn bounds(&self) -> Rect {
        match self.kind {
            PrimitiveKind::Text => text_box(self),
            PrimitiveKind::NetLabel => {
                // The name where it is drawn (see `text_layout`), plus the
                // underline or the power or ground symbol.
                let Size(w, h) = approx_text_size(&self.text, NET_LABEL_FONT_SIZE);
                let symbol = self.net_symbol();
                let axis = symbol.as_ref().map(|s| SymbolAxis {
                    axis: s.axis,
                    text_distance: s.text_distance,
                });
                let piece = net_label_piece(&self.text, w, h, self.points[0], self.angle, axis);
                let mut r = piece_bounds(&piece, h);
                match symbol {
                    Some(symbol) => {
                        for (a, b) in symbol.segments {
                            r = r.union(Rect::from_corners(a, b).inset(self.line_width / 2.0));
                        }
                    }
                    None => {
                        let a = self.points[0];
                        let out = Pt::new((-self.angle).cos(), (-self.angle).sin());
                        r = r.union(
                            Rect::from_corners(a, a + out * self.net_label_length())
                                .inset(self.line_width / 2.0),
                        );
                    }
                }
                r
            }
            PrimitiveKind::Pin => {
                // The line, its number, and its name where it is drawn.
                let mut r =
                    Rect::from_corners(self.points[0], self.pin_end()).inset(self.line_width / 2.0);
                if let Some((number, name)) = self.pin_label_boxes() {
                    r = r.union(number);
                    if self.name_hidden != Some(true) && !self.text.is_empty() {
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

    /// The bounds of the geometric outline (before line width).
    fn outline_bounds(&self) -> Rect {
        match self.kind {
            PrimitiveKind::Line => Rect::from_corners(self.points[0], self.points[1]),
            PrimitiveKind::Rectangle | PrimitiveKind::Wire => points_bounds(&self.points),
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

    /// Distance from `p` to the drawn shape. Filled shapes are not treated as
    /// solid here (the app refines this with the real path in Phase 3).
    pub fn distance_to(&self, p: Pt) -> f64 {
        let raw = match self.kind {
            PrimitiveKind::Line => Geometry::distance_to_segment(p, self.points[0], self.points[1]),
            PrimitiveKind::Wire => self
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
                    let shown = self.name_hidden != Some(true) && !self.text.is_empty();
                    number.contains(p) || (shown && name.contains(p))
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

    // MARK: - Tidy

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

impl Part {
    pub fn is_primitive(&self) -> bool {
        self.items.len() == 1
    }

    pub fn is_wiring(&self) -> bool {
        !self.items.is_empty()
            && self
                .items
                .iter()
                .all(|i| matches!(i.kind, PrimitiveKind::Wire | PrimitiveKind::NetLabel))
    }

    /// Indices of the pin items, in pin-number order.
    pub fn pin_indices(&self) -> Vec<usize> {
        let mut idx: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.kind == PrimitiveKind::Pin)
            .map(|(i, _)| i)
            .collect();
        idx.sort_by_key(|&i| self.items[i].number);
        idx
    }

    /// Refresh label text from the part's fields.
    pub fn sync_labels(&mut self) {
        // Pieces of an exploded part keep showing the part's details.
        let info = self
            .info
            .clone()
            .or_else(|| self.exploded_from.as_ref().and_then(|e| e.info.clone()))
            .unwrap_or_default();
        for item in &mut self.items {
            if let Some(field) = item.field {
                item.text = info.text_for(field);
            }
        }
    }

    pub fn has_pins(&self) -> bool {
        self.items.iter().any(|i| i.kind == PrimitiveKind::Pin)
    }

    pub fn shows_pin_names(&self) -> bool {
        self.items
            .iter()
            .any(|i| i.kind == PrimitiveKind::Pin && i.name_hidden != Some(true))
    }

    pub fn set_pin_names(&mut self, visible: bool) {
        for item in &mut self.items {
            if item.kind == PrimitiveKind::Pin {
                item.name_hidden = if visible { None } else { Some(true) };
            }
        }
    }

    pub fn shows_label(&self, field: LabelField) -> bool {
        self.items
            .iter()
            .any(|i| i.field == Some(field) && !i.is_hidden())
    }

    /// The items drawn on the sheet (turned-off labels aren't).
    pub fn visible_items(&self) -> impl Iterator<Item = &Primitive> {
        self.items.iter().filter(|i| !i.is_hidden())
    }

    /// Show or hide the sheet label for a field. A hidden label keeps its
    /// place, so showing it again puts it back where it was; a label that
    /// never existed is added, stacked to the right of the part.
    pub fn set_label(&mut self, field: LabelField, visible: bool) {
        let mut found = false;
        for item in self.items.iter_mut().filter(|i| i.field == Some(field)) {
            item.hidden = (!visible).then_some(true);
            found = true;
        }
        if found || !visible {
            return;
        }
        let body = self
            .items
            .iter()
            .filter(|i| i.field.is_none())
            .map(|i| i.bounds())
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| self.bounds());
        let row = self.items.iter().filter(|i| i.field.is_some()).count() as f64;
        let mut label = Primitive::new(
            PrimitiveKind::Text,
            vec![Pt::new(
                body.max_x() + 12.0,
                body.y + body.h / 2.0 + 4.0 - row * 7.0,
            )],
        );
        label.field = Some(field);
        label.color = self.items.first().map(|i| i.color).unwrap_or_default();
        label.text = self.info.clone().unwrap_or_default().text_for(field);
        self.items.push(label);
    }

    /// The point snapped to the grid when the part is moved: its first pin's
    /// connection point if it has pins, otherwise its first item's first point.
    pub fn reference_point(&self) -> Pt {
        if let Some(pin) = self.items.iter().find(|i| i.kind == PrimitiveKind::Pin) {
            return pin.points[0];
        }
        self.items
            .first()
            .and_then(|i| i.points.first().copied())
            .unwrap_or(Pt::ORIGIN)
    }

    pub fn has_pins_or_wires(&self) -> bool {
        self.items.iter().any(|i| {
            matches!(
                i.kind,
                PrimitiveKind::Pin | PrimitiveKind::Wire | PrimitiveKind::NetLabel
            )
        })
    }

    pub fn bounds(&self) -> Rect {
        self.visible_items()
            .map(|i| i.bounds())
            .reduce(|a, b| a.union(b))
            .unwrap_or_else(|| Rect::from_corners(self.reference_point(), self.reference_point()))
    }

    pub fn distance_to(&self, p: Pt) -> f64 {
        self.visible_items()
            .map(|i| i.distance_to(p))
            .fold(f64::INFINITY, f64::min)
    }

    pub fn move_by(&mut self, d: Pt) {
        for item in &mut self.items {
            item.move_by(d);
        }
        if let Some(link) = &mut self.link {
            link.move_by(d);
        }
    }

    pub fn rotate(&mut self, a: f64, about: Pt) {
        for item in &mut self.items {
            item.rotate(a, about);
        }
        if let Some(link) = &mut self.link {
            link.rotate(a, about);
        }
    }

    pub fn mirror(&mut self, about_x: f64) {
        for item in &mut self.items {
            item.mirror(about_x);
        }
        if let Some(link) = &mut self.link {
            link.mirror(about_x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pins_number_sits_on_the_line_and_its_name_past_the_end() {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
        pin.radius = 20.0;
        pin.text = "VCC".to_string();
        let (number, name) = pin.pin_label_boxes().unwrap();
        assert!(
            number.center().x > 5.0 && number.center().x < 15.0,
            "{number:?}"
        );
        assert!(name.x > 20.0, "{name:?}");
        // An empty name still has somewhere to click.
        pin.text.clear();
        let (_, name) = pin.pin_label_boxes().unwrap();
        assert!(name.w >= 3.0);
        let line = Primitive::new(PrimitiveKind::Line, vec![Pt::ORIGIN, Pt::new(1.0, 0.0)]);
        assert!(line.pin_label_boxes().is_none());
    }

    #[test]
    fn hiding_a_label_keeps_its_place_for_when_it_is_shown_again() {
        let pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(0.0, 0.0)]);
        let mut part = Part::new(vec![pin], Some(crate::model::PartInfo::default()));
        part.set_label(LabelField::Value, true);
        let i = part
            .items
            .iter()
            .position(|i| i.field == Some(LabelField::Value))
            .unwrap();
        part.items[i].points[0] = Pt::new(33.0, -7.0);
        part.items[i].angle = 0.5;

        part.set_label(LabelField::Value, false);
        assert!(!part.shows_label(LabelField::Value));
        assert_eq!(part.visible_items().count(), 1);

        part.set_label(LabelField::Value, true);
        assert!(part.shows_label(LabelField::Value));
        assert_eq!(part.items.len(), 2);
        assert_eq!(part.items[i].points[0], Pt::new(33.0, -7.0));
        assert!((part.items[i].angle - 0.5).abs() < 1e-12);
    }

    #[test]
    fn rotating_a_pin_turns_its_direction() {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(-20.0, 0.0)]);
        pin.radius = 10.0;
        pin.rotate(std::f64::consts::FRAC_PI_2, Pt::ORIGIN);
        assert!((pin.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((pin.points[0].x - 0.0).abs() < 1e-12);
        assert!((pin.points[0].y + 20.0).abs() < 1e-12);
    }

    #[test]
    fn mirroring_a_pin_flips_its_direction() {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(20.0, 0.0)]);
        pin.radius = 10.0;
        pin.mirror(0.0);
        assert!((pin.angle - std::f64::consts::PI).abs() < 1e-12);
        assert!((pin.points[0].x + 20.0).abs() < 1e-12);
    }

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
