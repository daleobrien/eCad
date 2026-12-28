//! 2.54 mm pin headers, part and footprint together: `headers 1x07 2x20` in
//! `lists/parts.txt`. Drawn as the ones made before the lists were.

use anyhow::{bail, Context, Result};
use ecad_core::footprint::{Footprint, Pad, PadShape};
use ecad_core::geometry::Pt;
use ecad_core::model::{LabelField, PartInfo, PinType, Primitive, PrimitiveKind, Size};

use crate::list::Block;
use crate::package::{silk, tidy};
use crate::part::named;
use crate::Made;

const PITCH: f64 = 2.54;
/// Samtec's TSW, a usual one: 1 to 50 pins a row, in one row or two.
const DATASHEET: &str = "https://suddendocs.samtec.com/catalog_english/tsw_th.pdf";
/// Between pins on the sheet.
const GRID: f64 = 10.0;

pub fn make(block: &Block) -> Result<Vec<Made>> {
    block.allow(&[], &[])?;
    let mut made = Vec::new();
    for size in block.name.split_whitespace() {
        let (rows, pins) = read_size(size)?;
        let footprint = footprint(size, rows, pins);
        let part = part(size, rows, pins, &footprint.name);
        let path = format!("Connectors/Pin Header 2.54mm/{size}");
        made.push(Made::footprint("Connectors/Pin Headers", footprint));
        made.push(Made::part(format!("{path}.ecadpart"), named(part, &path)));
    }
    Ok(made)
}

/// `2x05`: two rows of five.
fn read_size(size: &str) -> Result<(usize, usize)> {
    let (rows, pins) = size
        .split_once('x')
        .with_context(|| format!("{size} isn't rows x pins"))?;
    let (rows, count): (usize, usize) = (rows.parse()?, pins.parse()?);
    if !(1..=2).contains(&rows) || count == 0 || pins.len() != 2 {
        bail!("{size}: one or two rows, and two digits of pins");
    }
    Ok((rows, count))
}

fn footprint(size: &str, rows: usize, pins: usize) -> Footprint {
    let pads = (0..rows * pins).map(|i| Pad {
        number: i as i32 + 1,
        shape: if i == 0 {
            PadShape::Rect
        } else {
            PadShape::Circle
        },
        center: Pt::new(
            (i % rows) as f64 * PITCH,
            tidy(-((i / rows) as f64) * PITCH),
        ),
        size: Size(1.7, 1.7),
        drill: Some(1.0),
        ..Default::default()
    });
    let half = PITCH / 2.0;
    let (right, bottom) = (
        tidy((rows - 1) as f64 * PITCH + half),
        tidy(-((pins - 1) as f64) * PITCH - half),
    );
    let corners = [
        Pt::new(-half, bottom),
        Pt::new(-half, half),
        Pt::new(right, half),
        Pt::new(right, bottom),
    ];
    let sides = (0..4).map(|i| silk(PrimitiveKind::Line, vec![corners[i], corners[(i + 1) % 4]]));
    Footprint {
        name: format!("PinHeader_{size}_P2.54mm"),
        description: format!("{} pins, 2.54 mm pitch, through-hole", rows * pins),
        pads: pads.collect(),
        graphics: sides.collect(),
        ..Default::default()
    }
}

fn part(size: &str, rows: usize, pins: usize, footprint: &str) -> ecad_core::model::Part {
    let right = if rows == 1 { 0.0 } else { GRID };
    let (top, bottom) = (GRID / 2.0, -((pins - 1) as f64) * GRID - GRID / 2.0);
    let mut items = vec![Primitive::new(
        PrimitiveKind::Rectangle,
        vec![
            Pt::new(-GRID, bottom),
            Pt::new(-GRID, top),
            Pt::new(right, top),
            Pt::new(right, bottom),
        ],
    )];
    for i in 0..rows * pins {
        let on_right = i % rows == 1;
        let x = if on_right { 2.0 * GRID } else { -2.0 * GRID };
        let y = -((i / rows) as f64) * GRID + 0.0;
        let mut pin = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, y)]);
        pin.number = i as i32 + 1;
        pin.angle = if on_right { std::f64::consts::PI } else { 0.0 };
        pin.radius = GRID;
        pin.pin_type = Some(PinType::Passive);
        pin.name_hidden = Some(true);
        items.push(pin);
    }
    let middle = (right - GRID) / 2.0;
    let mut label = |field: LabelField, text: &str, y: f64| {
        let mut item = Primitive::new(PrimitiveKind::Text, vec![Pt::new(middle, y)]);
        item.text = text.to_string();
        item.field = Some(field);
        items.push(item);
    };
    label(LabelField::Reference, "J?", GRID);
    label(LabelField::Value, size, -(pins as f64) * GRID);
    let row = if rows == 1 { "row" } else { "rows" };
    let info = PartInfo {
        prefix: "J".to_string(),
        value: size.to_string(),
        footprint: footprint.to_string(),
        description: format!("Pin header, {rows} {row}, 2.54 mm"),
        datasheet: DATASHEET.to_string(),
        ..Default::default()
    };
    ecad_core::model::Part::new(items, Some(info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library_folder, list, Content};
    use ecad_core::document::{load_footprint, load_part};

    /// The headers made by hand come out the same from here, but for ids.
    #[test]
    fn they_match_the_ones_made_by_hand() {
        let text = "headers 1x01 1x02 1x03 1x04 1x05 1x06 1x08 1x10 2x02 2x03 2x04 2x05 2x10\n";
        let made = make(&list::read(text).unwrap()[0]).unwrap();
        assert_eq!(made.len(), 26);
        for file in made {
            let path = library_folder().join(&file.path);
            match file.content {
                Content::Part(mut part) => {
                    let old = load_part(&path).unwrap();
                    part.id = old.id;
                    assert_eq!(*part, old, "{}", path.display());
                }
                Content::Footprint(footprint) => {
                    // Some of the old corners are 1.2699999999999996.
                    let mut old = load_footprint(&path).unwrap();
                    for graphic in &mut old.graphics {
                        for p in &mut graphic.item.points {
                            *p = Pt::new(tidy(p.x), tidy(p.y));
                        }
                    }
                    assert_eq!(footprint, old);
                }
            }
        }
    }

    #[test]
    fn sizes_that_arent_are_refused() {
        for wrong in ["3x04", "1x7", "1x00", "7"] {
            assert!(read_size(wrong).is_err(), "{wrong}");
        }
    }
}
