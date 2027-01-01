//! The part a need wants, drawn and wired: a capacitor or resistor beside
//! the pin, upright, its top joined by name to the pin's net and its
//! bottom to ground or a supply, each with a stub and label (as
//! [`crate::pin_net::connect_pin`] does). Design Check offers it as a fix,
//! shown as a ghost first.

use crate::findings::Fix;
use crate::geometry::{Pt, Rect};
use crate::model::{LabelField, NetStyle, Page, Part, PartInfo, Primitive, PrimitiveKind};
use crate::pin_net::connect_pin;
use crate::primitive::{Extent, Transform};
use crate::GRID_PITCH;

/// How far from the pin's end the part stands, in grid steps.
const AWAY: f64 = 6.0;

/// What to add for a need.
pub(super) struct Wanted<'a> {
    /// `"C"` or `"R"`.
    pub prefix: &'a str,
    /// Its value, as written on it: "100nF", "10kΩ".
    pub value: String,
    /// Sheet the pin is on.
    pub page: usize,
    /// The pin's outer end, and the way out of the part from there.
    pub at: Pt,
    pub out: Pt,
    /// The net the pin is on, by name, and whether it already has that
    /// name (else a label at the pin gives it one).
    pub net: String,
    pub named: bool,
    pub net_style: NetStyle,
    /// The net the part's other end goes to.
    pub to: String,
    pub to_style: NetStyle,
    /// The boxes of what's on the sheet already, to keep clear of.
    pub taken: &'a [Rect],
}

impl Wanted<'_> {
    /// The fix that adds it, its button saying what it adds.
    pub fn fix(&self) -> Fix {
        let mut parts = Vec::new();
        if !self.named {
            let mut label = Primitive::template(PrimitiveKind::NetLabel);
            label.move_by(self.at);
            label.text = self.net.clone();
            label.net_style = Some(NetStyle::Label);
            label.angle = self.out.angle();
            parts.push(Part::new(vec![label], None));
        }
        // Out from the pin, then further and to either side, till it
        // clears what's on the sheet.
        let side = Pt::new(-self.out.y, self.out.x);
        let tries = (0..6).flat_map(|far| {
            [0.0, 3.0, -3.0, 6.0, -6.0].map(move |aside| (AWAY + 3.0 * far as f64, aside))
        });
        let mut first = None;
        let mut placed = None;
        for (far, aside) in tries {
            let centre =
                snap(self.at + self.out * (far * GRID_PITCH) + side * (aside * GRID_PITCH));
            let wired = self.wired_at(centre);
            let bounds = wired
                .iter()
                .map(|part| part.bounds())
                .reduce(|a, b| a.union(b));
            let clear = bounds.is_some_and(|b| !self.taken.iter().any(|t| overlap(b, *t)));
            if clear {
                placed = Some(wired);
                break;
            }
            first.get_or_insert(wired);
        }
        parts.extend(placed.or(first).unwrap_or_default());
        Fix::AddParts {
            page: self.page,
            parts,
            label: format!("Add {}", self.value),
        }
    }
}

impl Wanted<'_> {
    /// The part standing at `centre`, wired.
    fn wired_at(&self, centre: Pt) -> Vec<Part> {
        let mut symbol = symbol(self.prefix, &self.value);
        symbol.move_by(centre);
        let id = symbol.id;
        let mut page = Page {
            parts: vec![symbol],
            ..Page::default()
        };
        connect_pin(&mut page, id, 0, &self.net, self.net_style);
        connect_pin(&mut page, id, 1, &self.to, self.to_style);
        page.parts
    }
}

fn snap(p: Pt) -> Pt {
    Pt::new(
        (p.x / GRID_PITCH).round() * GRID_PITCH,
        (p.y / GRID_PITCH).round() * GRID_PITCH,
    )
}

/// An upright capacitor (`"C"`) or resistor about the origin, sized as the
/// library's: pin 1 at the top, pin 2 at the bottom, its reference and
/// value to the right.
fn symbol(prefix: &str, value: &str) -> Part {
    let p = |x: f64, y: f64| Pt::new(x, y);
    let (inner, body) = if prefix == "C" {
        let plate = |y: f64| {
            let mut line = Primitive::new(PrimitiveKind::Line, vec![p(-5.0, y), p(5.0, y)]);
            line.line_width = 1.0;
            line
        };
        (1.5, vec![plate(1.5), plate(-1.5)])
    } else {
        let mut body = Primitive::new(
            PrimitiveKind::Rectangle,
            vec![p(-3.5, -10.0), p(-3.5, 10.0), p(3.5, 10.0), p(3.5, -10.0)],
        );
        body.line_width = 0.5;
        (10.0, vec![body])
    };
    let half_pi = std::f64::consts::FRAC_PI_2;
    let pin = |number: i32, end: f64, angle: f64| {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![p(0.0, end)]);
        pin.number = number;
        pin.radius = 20.0 - inner;
        pin.angle = angle;
        pin.line_width = 0.5;
        pin.number_hidden = Some(true);
        pin
    };
    let mut items = vec![pin(1, 20.0, -half_pi), pin(2, -20.0, half_pi)];
    items.extend(body);
    for (field, y) in [(LabelField::Reference, 4.0), (LabelField::Value, -4.0)] {
        let mut text = Primitive::new(PrimitiveKind::Text, vec![p(12.0, y)]);
        text.field = Some(field);
        text.line_width = 0.5;
        items.push(text);
    }
    let mut part = Part::new(
        items,
        Some(PartInfo {
            prefix: prefix.into(),
            value: value.into(),
            ..PartInfo::default()
        }),
    );
    part.sync_labels();
    part
}

/// Whether boxes `a` and `b` overlap.
fn overlap(a: Rect, b: Rect) -> bool {
    a.min_x() < b.max_x() && b.min_x() < a.max_x() && a.min_y() < b.max_y() && b.min_y() < a.max_y()
}
