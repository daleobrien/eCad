//! Symbols drawn line by line, from `lists/symbols.txt`, for parts that
//! aren't a box of pins and that no part in the library is drawn as: a
//! P-channel MOSFET, a potentiometer, a relay. A part takes one by its name,
//! with `like`. Millimetres, right and up from the symbol's middle.

use anyhow::{bail, Context, Result};
use ecad_core::geometry::Pt;
use ecad_core::model::{LabelField, Part, Primitive, PrimitiveKind};

use crate::list::Block;

/// A pin's length on the sheet, and the grid its end is on.
const PIN: f64 = 10.0;

/// The drawing `block` describes, with no details of any part.
pub fn read(block: &Block) -> Result<Part> {
    let once = ["reference", "name", "value"];
    let many = ["line", "thick", "circle", "box", "arc", "pin", "named"];
    block.allow(&once, &many)?;
    let mut items = Vec::new();
    for line in &block.lines {
        let made = shape(&line.key, &line.value);
        items.extend(made.with_context(|| format!("{}: {} {}", block.name, line.key, line.value))?);
    }
    if !items.iter().any(|i| i.kind == PrimitiveKind::Pin) {
        bail!("{} has no pins", block.name);
    }
    Ok(Part::new(items, None))
}

fn shape(key: &str, text: &str) -> Result<Vec<Primitive>> {
    if let "pin" | "named" = key {
        return Ok(vec![pin(text, key == "named")?]);
    }
    let numbers: Result<Vec<f64>, _> = text.split_whitespace().map(str::parse).collect();
    let n = numbers.context("not all numbers")?;
    let points: Vec<Pt> = n
        .chunks(2)
        .map(|p| Pt::new(p[0], *p.last().unwrap()))
        .collect();
    let label = |field| {
        let mut item = Primitive::new(PrimitiveKind::Text, points.clone());
        item.field = Some(field);
        item
    };
    Ok(match (key, n.len()) {
        ("line" | "thick", 4..) if n.len() % 2 == 0 => {
            let ends = points.windows(2);
            ends.map(|ends| {
                let mut item = Primitive::new(PrimitiveKind::Line, ends.to_vec());
                item.line_width = if key == "thick" { 1.0 } else { 0.5 };
                item
            })
            .collect()
        }
        ("circle", 3) => {
            let edge = Pt::new(n[0] + n[2], n[1]);
            let points = vec![points[0], edge];
            vec![Primitive::new(PrimitiveKind::Circle2pt, points)]
        }
        ("box", 4) => {
            let (a, b) = (points[0], points[1]);
            let corners = vec![a, Pt::new(a.x, b.y), b, Pt::new(b.x, a.y)];
            vec![Primitive::new(PrimitiveKind::Rectangle, corners)]
        }
        ("arc", 6) => vec![Primitive::new(PrimitiveKind::Arc3pt, points)],
        ("reference", 2) => vec![label(LabelField::Reference)],
        ("name", 2) => vec![label(LabelField::Name)],
        ("value", 2) => vec![label(LabelField::Value)],
        _ => bail!("the wrong count of numbers"),
    })
}

/// `-20 0 right B`: where its end is, which way it goes from there to the
/// body, and its name (`~` for none).
fn pin(text: &str, shown: bool) -> Result<Primitive> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [x, y, way, name] = words[..] else {
        bail!("give its end, its direction and its name");
    };
    let quarters = ["right", "up", "left", "down"];
    let quarter = quarters.iter().position(|q| *q == way);
    let quarter = quarter.context("right, up, left or down")?;
    let end = Pt::new(x.parse()?, y.parse()?);
    if end.x % PIN != 0.0 || end.y % PIN != 0.0 {
        bail!("its end is off the 10 mm grid");
    }
    let mut pin = Primitive::new(PrimitiveKind::Pin, vec![end]);
    pin.text = name.trim_start_matches('~').to_string();
    pin.angle = quarter as f64 * std::f64::consts::FRAC_PI_2;
    pin.radius = PIN;
    pin.name_hidden = (!shown).then_some(true);
    Ok(pin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list;

    fn made(lines: &str) -> Result<Part> {
        read(&list::read(&format!("symbol S\n{lines}")).unwrap()[0])
    }

    #[test]
    fn a_line_goes_through_all_its_points() {
        let part = made("  line 0 0 1 0 1 1\n  pin -10 0 right A\n").unwrap();
        let kinds: Vec<_> = part.items.iter().map(|i| i.kind).collect();
        let line = PrimitiveKind::Line;
        assert_eq!(kinds, [line, line, PrimitiveKind::Pin]);
        assert_eq!(part.items[1].points, [Pt::new(1.0, 0.0), Pt::new(1.0, 1.0)]);
        assert_eq!(part.items[2].name_hidden, Some(true));
    }

    #[test]
    fn slips_are_refused() {
        for wrong in [
            "  line 0 0 1 1\n",
            "  pin -10 0 east A\n",
            "  pin -11 0 right A\n",
            "  pin 0 0 right A\n  line 0 0 1\n",
            "  pin 0 0 right A\n  circle 0 0\n",
        ] {
            assert!(made(wrong).is_err(), "{wrong}");
        }
    }
}
