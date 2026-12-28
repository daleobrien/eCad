//! Connecting a pin by net name: a short wire out of the pin's end (two
//! grid steps, the way the pin points) and a net label naming the net, so
//! the pin joins every other place with that name, with no wire across the
//! sheet. The label takes the look the net's labels already have (a ground
//! or power symbol), else a ground symbol for a name like GND, else a plain
//! label.

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Drawing, NetStyle, Page, Part, Primitive, PrimitiveKind};
use crate::primitive::Transform;
use crate::GRID_PITCH;

/// How far the stub runs out of the pin, in grid steps.
pub(crate) const STUB: f64 = 2.0;

/// Join pin `item` of part `part` on `page` to net `name` with a stub and
/// a label of `style`. Returns whether it did (the pin found, and a name).
pub fn connect_pin(page: &mut Page, part: Uuid, item: usize, name: &str, style: NetStyle) -> bool {
    connect_pin_by(page, part, item, name, style, STUB)
}

/// [`connect_pin`] with a stub of `steps` grid steps: at none, the label is
/// on the pin's end.
pub(crate) fn connect_pin_by(
    page: &mut Page,
    part: Uuid,
    item: usize,
    name: &str,
    style: NetStyle,
    steps: f64,
) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    let Some(pin) = page
        .parts
        .iter()
        .find(|p| p.id == part)
        .and_then(|p| p.items.get(item))
        .filter(|i| i.kind == PrimitiveKind::Pin)
    else {
        return false;
    };
    let Some(&end) = pin.points.first() else {
        return false;
    };
    // Out of the pin: from where it meets the part to its end.
    let out = (end - pin.pin_end()).unit().unwrap_or(Pt::new(1.0, 0.0));
    let at = end + out * (steps * GRID_PITCH);
    if steps > 0.0 {
        let mut wire = Primitive::new(PrimitiveKind::Wire, vec![end, at]);
        wire.line_width = pin.line_width;
        page.parts.push(Part::new(vec![wire], None));
    }
    let label = label_at(at, name, style, out);
    page.parts.push(Part::new(vec![label], None));
    true
}

/// A label naming net `name` at `at`, its name running on the way `out`.
pub(crate) fn label_at(at: Pt, name: &str, style: NetStyle, out: Pt) -> Primitive {
    let mut label = Primitive::template(PrimitiveKind::NetLabel);
    label.move_by(at);
    label.text = name.to_string();
    label.net_style = Some(style);
    label.angle = match style {
        // A label's angle goes clockwise.
        NetStyle::Label => -out.angle(),
        // Supply symbols point down at no angle: a power one turns up.
        NetStyle::PowerBar | NetStyle::PowerArrow => std::f64::consts::PI,
        _ => 0.0,
    };
    label
}

/// The look a label for net `name` should have: what its labels already
/// have, else a ground symbol for a ground-like name, else plain.
pub fn label_style(drawing: &Drawing, name: &str) -> NetStyle {
    let name = name.trim();
    let existing = drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .flat_map(|part| part.items.iter())
        .filter(|item| item.kind == PrimitiveKind::NetLabel && item.text.trim() == name)
        .filter_map(|item| item.net_style)
        .find(|style| *style != NetStyle::Label);
    if let Some(style) = existing {
        return style;
    }
    let upper = name.to_uppercase();
    if upper == "GND" || upper == "VSS" || upper.ends_with("GND") {
        NetStyle::Ground
    } else {
        NetStyle::Label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{ItemRef, Netlist};
    use crate::primitive::Extent;

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    /// A part with one pin ending at `end`, pointing left out of a body to
    /// its right.
    fn chip(end: Pt) -> Part {
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![end]);
        pin.radius = 20.0;
        pin.angle = 0.0;
        Part::new(vec![pin], None)
    }

    fn drawing(parts: Vec<Part>) -> Drawing {
        Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts,
                ..Page::default()
            }],
            ..Drawing::default()
        }
    }

    #[test]
    fn two_pins_named_alike_join() {
        let (a, b) = (chip(pt(0.0, 0.0)), chip(pt(200.0, 100.0)));
        let (a_id, b_id) = (a.id, b.id);
        let mut d = drawing(vec![a, b]);
        assert!(connect_pin(
            &mut d.pages[0],
            a_id,
            0,
            "SDA",
            NetStyle::Label
        ));
        assert!(connect_pin(
            &mut d.pages[0],
            b_id,
            0,
            " SDA ",
            NetStyle::Label
        ));
        let netlist = Netlist::new(&d);
        let net = |part| netlist.net_of.get(&ItemRef { part, item: 0 }).copied();
        assert!(net(a_id).is_some());
        assert_eq!(net(a_id), net(b_id));
        assert_eq!(netlist.nets[net(a_id).unwrap()].name, "SDA");
    }

    #[test]
    fn the_stub_runs_out_of_the_pin() {
        let a = chip(pt(0.0, 0.0));
        let id = a.id;
        let mut d = drawing(vec![a]);
        connect_pin(&mut d.pages[0], id, 0, "TX", NetStyle::Label);
        let wire = &d.pages[0].parts[1].items[0];
        // The pin runs right into the part, so the stub goes left.
        assert_eq!(wire.points, vec![pt(0.0, 0.0), pt(-20.0, 0.0)]);
        let label = &d.pages[0].parts[2].items[0];
        assert_eq!(label.points[0], pt(-20.0, 0.0));
        assert_eq!(label.text, "TX");
    }

    #[test]
    fn a_plain_name_runs_on_past_the_stub_whichever_way_it_goes() {
        for out in [pt(1.0, 0.0), pt(-1.0, 0.0), pt(0.0, 1.0), pt(0.0, -1.0)] {
            let label = label_at(Pt::ORIGIN, "RESET", NetStyle::Label, out);
            let middle = label.bounds().center();
            let past = middle.x * out.x + middle.y * out.y;
            assert!(past > 5.0, "{out:?}: {middle:?}");
        }
    }

    #[test]
    fn no_name_no_change() {
        let a = chip(pt(0.0, 0.0));
        let id = a.id;
        let mut d = drawing(vec![a]);
        assert!(!connect_pin(&mut d.pages[0], id, 0, "  ", NetStyle::Label));
        assert_eq!(d.pages[0].parts.len(), 1);
    }

    #[test]
    fn labels_look_like_the_nets_others() {
        let mut d = drawing(Vec::new());
        assert_eq!(label_style(&d, "GND"), NetStyle::Ground);
        assert_eq!(label_style(&d, "AGND"), NetStyle::Ground);
        assert_eq!(label_style(&d, "SDA"), NetStyle::Label);
        let mut power = Primitive::new(PrimitiveKind::NetLabel, vec![pt(0.0, 0.0)]);
        power.text = "+3V3".into();
        power.net_style = Some(NetStyle::PowerBar);
        d.pages[0].parts.push(Part::new(vec![power], None));
        assert_eq!(label_style(&d, "+3V3"), NetStyle::PowerBar);
    }
}
