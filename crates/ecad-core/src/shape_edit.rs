//! The numbers and text of a single drawn item that the details panel can
//! edit: a line's ends, a rectangle's position and size, a circle's centre
//! and radius, a text's words and angle, and so on.
//!
//! Each kind of item lists its [`ShapeField`]s; [`ShapeField::value`] shows
//! one as text and [`ShapeField::apply`] sets it from what was typed.

use crate::geometry::{Pt, Rect};
use crate::model::{Primitive, PrimitiveKind};

/// One editable property of a drawn item.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShapeField {
    /// Line width in millimetres.
    Width,
    /// The words of a text, a net label's net name or a pin's name.
    Text,
    /// A pin's number.
    Number,
    /// One coordinate of the item's `n`th point.
    X(usize),
    Y(usize),
    /// A rectangle's left and bottom edges, width and height.
    Left,
    Bottom,
    RectWidth,
    RectHeight,
    /// A two-point circle's radius.
    Radius,
    /// A pin's length.
    Length,
    /// Degrees: a pin's direction (anticlockwise from +x), or a text's turn.
    Angle,
}

impl ShapeField {
    /// The fields shown for `item`, in order.
    pub fn for_item(item: &Primitive) -> Vec<ShapeField> {
        let points = |n: usize| (0..n).flat_map(|i| [ShapeField::X(i), ShapeField::Y(i)]);
        let mut fields = Vec::new();
        match item.kind {
            PrimitiveKind::Rectangle => fields.extend([
                ShapeField::Left,
                ShapeField::Bottom,
                ShapeField::RectWidth,
                ShapeField::RectHeight,
            ]),
            PrimitiveKind::Circle2pt => {
                fields.extend(points(1));
                fields.push(ShapeField::Radius);
            }
            PrimitiveKind::Text | PrimitiveKind::NetLabel => {
                fields.push(ShapeField::Text);
                fields.extend(points(1));
                if item.kind == PrimitiveKind::Text {
                    fields.push(ShapeField::Angle);
                }
            }
            PrimitiveKind::Pin => {
                fields.extend([ShapeField::Text, ShapeField::Number]);
                fields.extend(points(1));
                fields.extend([ShapeField::Length, ShapeField::Angle]);
            }
            _ => fields.extend(points(item.points.len())),
        }
        if !matches!(item.kind, PrimitiveKind::Text | PrimitiveKind::NetLabel) {
            fields.insert(0, ShapeField::Width);
        }
        fields
    }

    /// The row label for this field of `item`.
    pub fn label(self, item: &Primitive) -> String {
        let point = |i: usize, axis: &str| match item.kind {
            PrimitiveKind::Line => format!("{} {axis}", if i == 0 { "Start" } else { "End" }),
            PrimitiveKind::Circle2pt => format!("Centre {axis}"),
            PrimitiveKind::Text | PrimitiveKind::NetLabel | PrimitiveKind::Pin => axis.to_string(),
            _ => format!("Point {} {axis}", i + 1),
        };
        match self {
            ShapeField::Width => "Width".into(),
            ShapeField::Text => match item.kind {
                PrimitiveKind::NetLabel => "Net".into(),
                PrimitiveKind::Pin => "Name".into(),
                _ => "Text".into(),
            },
            ShapeField::Number => "Number".into(),
            ShapeField::X(i) => point(i, "X"),
            ShapeField::Y(i) => point(i, "Y"),
            ShapeField::Left => "Left".into(),
            ShapeField::Bottom => "Bottom".into(),
            ShapeField::RectWidth => "Width".into(),
            ShapeField::RectHeight => "Height".into(),
            ShapeField::Radius => "Radius".into(),
            ShapeField::Length => "Length".into(),
            ShapeField::Angle => "Angle".into(),
        }
    }

    /// The field's current value, as text.
    pub fn value(self, item: &Primitive) -> String {
        let r = rect_of(item);
        match self {
            ShapeField::Width => num(item.line_width),
            ShapeField::Text => item.text.clone(),
            ShapeField::Number => item.number.to_string(),
            ShapeField::X(i) => item.points.get(i).map(|p| num(p.x)).unwrap_or_default(),
            ShapeField::Y(i) => item.points.get(i).map(|p| num(p.y)).unwrap_or_default(),
            ShapeField::Left => num(r.x),
            ShapeField::Bottom => num(r.y),
            ShapeField::RectWidth => num(r.w),
            ShapeField::RectHeight => num(r.h),
            ShapeField::Radius => match item.points.as_slice() {
                [c, rim, ..] => num(c.distance(*rim)),
                _ => String::new(),
            },
            ShapeField::Length => num(item.radius),
            ShapeField::Angle => num(item.angle.to_degrees()),
        }
    }

    /// Set the field from `text`. Returns false (changing nothing) if the
    /// text isn't a usable value or the value is unchanged.
    pub fn apply(self, item: &mut Primitive, text: &str) -> bool {
        if self == ShapeField::Text {
            if item.text == text {
                return false;
            }
            item.text = text.to_string();
            return true;
        }
        let Ok(v) = text.trim().parse::<f64>() else {
            return false;
        };
        if !v.is_finite() || self.value(item) == num(v) {
            return false;
        }
        let r = rect_of(item);
        match self {
            ShapeField::Width if v > 0.0 => item.line_width = v,
            ShapeField::Number => item.number = v.round() as i32,
            ShapeField::X(i) if i < item.points.len() => {
                let d = v - item.points[i].x;
                move_point(item, i, Pt::new(d, 0.0));
            }
            ShapeField::Y(i) if i < item.points.len() => {
                let d = v - item.points[i].y;
                move_point(item, i, Pt::new(0.0, d));
            }
            ShapeField::Left => set_rect(item, Rect::new(v, r.y, r.w, r.h)),
            ShapeField::Bottom => set_rect(item, Rect::new(r.x, v, r.w, r.h)),
            ShapeField::RectWidth if v > 0.0 => set_rect(item, Rect::new(r.x, r.y, v, r.h)),
            ShapeField::RectHeight if v > 0.0 => set_rect(item, Rect::new(r.x, r.y, r.w, v)),
            ShapeField::Radius if v > 0.0 && item.points.len() >= 2 => {
                let c = item.points[0];
                let dir = (item.points[1] - c).unit().unwrap_or(Pt::new(1.0, 0.0));
                item.points[1] = c + dir * v;
            }
            ShapeField::Length if v > 0.0 => item.radius = v,
            ShapeField::Angle => item.angle = v.to_radians(),
            _ => return false,
        }
        true
    }
}

/// Moving a two-point circle's centre takes its rim along; any other point
/// moves on its own.
fn move_point(item: &mut Primitive, i: usize, d: Pt) {
    if item.kind == PrimitiveKind::Circle2pt && i == 0 {
        for p in &mut item.points {
            *p += d;
        }
    } else {
        item.points[i] += d;
    }
}

fn rect_of(item: &Primitive) -> Rect {
    let mut points = item.points.iter();
    let Some(&first) = points.next() else {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    };
    points.fold(Rect::from_corners(first, first), |r, &p| {
        r.union(Rect::from_corners(p, p))
    })
}

fn set_rect(item: &mut Primitive, r: Rect) {
    item.points = vec![
        Pt::new(r.x, r.y),
        Pt::new(r.max_x(), r.y),
        Pt::new(r.max_x(), r.max_y()),
        Pt::new(r.x, r.max_y()),
    ];
}

/// A number as the panel shows it: up to three decimals, no trailing zeros.
fn num(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    #[test]
    fn a_lines_ends_and_width_are_editable() {
        let mut line = Primitive::new(PrimitiveKind::Line, vec![pt(0.0, 0.0), pt(10.0, 5.0)]);
        let fields = ShapeField::for_item(&line);
        assert_eq!(fields[0], ShapeField::Width);
        assert_eq!(ShapeField::X(1).label(&line), "End X");
        assert_eq!(ShapeField::Y(1).value(&line), "5");

        assert!(ShapeField::X(1).apply(&mut line, "20"));
        assert_eq!(line.points[1], pt(20.0, 5.0));
        assert!(ShapeField::Width.apply(&mut line, "0.25"));
        assert!((line.line_width - 0.25).abs() < 1e-12);
        // Nonsense, zero widths and unchanged values change nothing.
        assert!(!ShapeField::Width.apply(&mut line, "wide"));
        assert!(!ShapeField::Width.apply(&mut line, "0"));
        assert!(!ShapeField::X(1).apply(&mut line, "20.000"));
    }

    #[test]
    fn a_rectangle_is_edited_by_position_and_size() {
        let mut rect = Primitive::new(
            PrimitiveKind::Rectangle,
            vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 5.0), pt(0.0, 5.0)],
        );
        assert_eq!(ShapeField::RectWidth.value(&rect), "10");
        assert!(ShapeField::RectHeight.apply(&mut rect, "8"));
        assert!(ShapeField::Left.apply(&mut rect, "2"));
        assert_eq!(
            rect.points,
            vec![pt(2.0, 0.0), pt(12.0, 0.0), pt(12.0, 8.0), pt(2.0, 8.0)]
        );
    }

    #[test]
    fn a_circles_centre_moves_its_rim_and_its_radius_scales() {
        let mut circle = Primitive::new(PrimitiveKind::Circle2pt, vec![pt(0.0, 0.0), pt(0.0, 3.0)]);
        assert_eq!(ShapeField::Radius.value(&circle), "3");
        assert!(ShapeField::X(0).apply(&mut circle, "10"));
        assert_eq!(circle.points, vec![pt(10.0, 0.0), pt(10.0, 3.0)]);
        assert!(ShapeField::Radius.apply(&mut circle, "5"));
        assert_eq!(circle.points[1], pt(10.0, 5.0));
    }

    #[test]
    fn text_has_words_and_an_angle_but_no_width() {
        let mut text = Primitive::new(PrimitiveKind::Text, vec![pt(0.0, 0.0)]);
        let fields = ShapeField::for_item(&text);
        assert!(!fields.contains(&ShapeField::Width));
        assert!(fields.contains(&ShapeField::Angle));
        assert!(ShapeField::Text.apply(&mut text, "Hello"));
        assert!(ShapeField::Angle.apply(&mut text, "90"));
        assert!((text.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(ShapeField::Angle.value(&text), "90");
    }

    #[test]
    fn pins_have_a_name_number_length_and_direction() {
        let pin = Primitive::new(PrimitiveKind::Pin, vec![pt(0.0, 0.0)]);
        let fields = ShapeField::for_item(&pin);
        for field in [
            ShapeField::Text,
            ShapeField::Number,
            ShapeField::Length,
            ShapeField::Angle,
        ] {
            assert!(fields.contains(&field), "{field:?}");
        }
        assert_eq!(ShapeField::Text.label(&pin), "Name");
    }

    #[test]
    fn numbers_drop_trailing_zeros() {
        assert_eq!(num(1.5), "1.5");
        assert_eq!(num(2.0), "2");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(0.12345), "0.123");
    }
}
