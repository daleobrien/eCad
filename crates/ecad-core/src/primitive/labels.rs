//! Pins and net labels: where a pin's number and name go, the lines of power
//! and ground symbols, and which items can be styled, filled or hidden.

use super::*;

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

    /// Whether a pin's number is drawn on the sheet.
    pub fn shows_pin_number(&self) -> bool {
        self.number_hidden != Some(true)
    }

    /// Whether a pin's name is drawn on the sheet: it has one, not hidden.
    pub fn shows_pin_name(&self) -> bool {
        self.name_hidden != Some(true) && !self.text.is_empty()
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

    /// The pin's drawn line, split into two pieces with a gap for its number,
    /// or whole when its number is hidden.
    pub fn pin_segments(&self) -> Vec<(Pt, Pt)> {
        if self.points.is_empty() {
            return Vec::new();
        }
        let o = self.points[0];
        let length = self.radius.max(1.0);
        let dir = Pt::polar(1.0, self.angle);
        let end = o + dir * length;
        if !self.shows_pin_number() {
            return vec![(o, end)];
        }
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
        // Every symbol hangs off the same side of its label's direction, so
        // changing the symbol never flips it: at angle 0 they all point down.
        let out = Pt::new((-self.angle).cos(), (-self.angle).sin());
        let axis = Pt::new(out.y, -out.x);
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
    fn every_symbol_points_the_same_way() {
        for angle in [0.0, std::f64::consts::FRAC_PI_2] {
            let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
            label.angle = angle;
            let axes: Vec<Pt> = NetStyle::ALL
                .into_iter()
                .filter(|&style| style != NetStyle::Label)
                .map(|style| {
                    label.net_style = Some(style);
                    label.net_symbol().unwrap().axis
                })
                .collect();
            assert!(
                axes.iter().all(|a| (*a - axes[0]).length() < 1e-9),
                "{axes:?}"
            );
        }
        let mut power = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
        power.net_style = Some(NetStyle::PowerArrow);
        assert!(
            power.net_symbol().unwrap().axis.y < -0.99,
            "points down at angle 0"
        );
    }
}
