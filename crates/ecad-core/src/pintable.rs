//! Build an IC symbol from a pasted datasheet pin table: a box with every pin
//! on the 10 mm grid, names inside, numbers on the pins, and the pin types set.

use crate::geometry::Pt;
use crate::model::{LabelField, Part, PartInfo, PinType, Primitive, PrimitiveKind};
use crate::primitive::{approx_text_size, PIN_FONT_SIZE};
use crate::GRID_PITCH;

/// Which side of the symbol a pin is drawn on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PinSide {
    Left,
    Right,
    Top,
    Bottom,
}

/// One row of a pin table.
#[derive(Clone, Debug, PartialEq)]
pub struct PinRow {
    pub number: i32,
    pub name: String,
    pub pin_type: PinType,
    /// From the table, if it said; otherwise the layout decides.
    pub side: Option<PinSide>,
}

/// How the box is filled from the table order.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    PowerLeft,
    Split,
    Package,
}

pub struct PinTable;

impl PinTable {
    /// One pin per line: number and name, then optionally a type (in, out, io,
    /// power, passive, nc, oc) and a side (L, R, T, B), separated by tabs,
    /// commas or spaces. Lines without a pin number (headers) are skipped.
    pub fn parse(text: &str) -> Vec<PinRow> {
        let mut rows = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields: Vec<String> = if line.contains('\t') {
                line.split('\t').map(|s| s.trim().to_string()).collect()
            } else if line.contains(',') {
                line.split(',').map(|s| s.trim().to_string()).collect()
            } else {
                line.split_whitespace().map(|s| s.to_string()).collect()
            };
            fields.retain(|f| !f.is_empty());
            if fields.len() < 2 {
                continue;
            }
            // Number then name, or name then number.
            if fields[0].parse::<i32>().is_err() && fields[1].parse::<i32>().is_ok() {
                fields.swap(0, 1);
            }
            let Ok(number) = fields[0].parse::<i32>() else {
                continue;
            };
            let name = fields[1].clone();
            let mut pin_type: Option<PinType> = None;
            let mut side: Option<PinSide> = None;
            for word in &fields[2..] {
                if let Some(t) = Self::pin_type(word) {
                    pin_type = Some(t);
                } else if let Some(s) = Self::side(word) {
                    side = Some(s);
                }
            }
            rows.push(PinRow {
                number,
                pin_type: pin_type.unwrap_or_else(|| Self::guess_type(&name)),
                name,
                side,
            });
        }
        rows
    }

    fn pin_type(word: &str) -> Option<PinType> {
        let w = word.to_lowercase().replace(' ', "");
        match w.as_str() {
            "in" | "input" | "i" => Some(PinType::Input),
            "out" | "output" | "o" => Some(PinType::Output),
            "io" | "i/o" | "bidir" | "bidirectional" | "inout" => Some(PinType::Bidirectional),
            "pwr" | "power" | "p" | "supply" | "ground" | "gnd" => Some(PinType::Power),
            "passive" | "pas" | "analog" | "a" => Some(PinType::Passive),
            "nc" | "noconnect" | "notconnected" => Some(PinType::NoConnect),
            "oc" | "od" | "opencollector" | "opendrain" => Some(PinType::OpenCollector),
            _ => None,
        }
    }

    fn side(word: &str) -> Option<PinSide> {
        match word.to_lowercase().as_str() {
            "l" | "left" => Some(PinSide::Left),
            "r" | "right" => Some(PinSide::Right),
            "t" | "top" => Some(PinSide::Top),
            "b" | "bottom" => Some(PinSide::Bottom),
            _ => None,
        }
    }

    /// Supplies, grounds and NC by name; everything else passive.
    pub fn guess_type(name: &str) -> PinType {
        let n = name.to_uppercase();
        if n == "NC" || n == "N/C" || n == "DNC" {
            return PinType::NoConnect;
        }
        let supplies = [
            "VDD", "VCC", "VSS", "GND", "VBAT", "VIN", "VBUS", "AVDD", "DVDD", "AGND", "DGND",
            "PGND", "VEE", "V+", "V-",
        ];
        if supplies.iter().any(|s| {
            n == *s || n.starts_with(&format!("{}_", s)) || n.starts_with(&format!("{}/", s))
        }) {
            return PinType::Power;
        }
        PinType::Passive
    }

    /// The symbol, centred near the origin with every pin end on the grid.
    pub fn make_part(
        rows: &[PinRow],
        name: &str,
        prefix: &str,
        footprint: &str,
        layout: Layout,
    ) -> Part {
        let mut left: Vec<PinRow> = Vec::new();
        let mut right: Vec<PinRow> = Vec::new();
        let mut top: Vec<PinRow> = Vec::new();
        let mut bottom: Vec<PinRow> = Vec::new();
        let mut free: Vec<PinRow> = Vec::new();
        for row in rows {
            match row.side {
                Some(PinSide::Left) => left.push(row.clone()),
                Some(PinSide::Right) => right.push(row.clone()),
                Some(PinSide::Top) => top.push(row.clone()),
                Some(PinSide::Bottom) => bottom.push(row.clone()),
                None => free.push(row.clone()),
            }
        }
        match layout {
            Layout::PowerLeft => {
                let power: Vec<PinRow> = free
                    .iter()
                    .filter(|r| r.pin_type == PinType::Power)
                    .cloned()
                    .collect();
                if power.is_empty() {
                    let n = free.len().div_ceil(2);
                    left.extend(free[..n].iter().cloned());
                    right.extend(free[n..].iter().cloned());
                } else {
                    left.extend(power);
                    right.extend(
                        free.iter()
                            .filter(|r| r.pin_type != PinType::Power)
                            .cloned(),
                    );
                }
            }
            Layout::Split => {
                let n = free.len().div_ceil(2);
                left.extend(free[..n].iter().cloned());
                right.extend(free[n..].iter().cloned());
            }
            Layout::Package => {
                // Anticlockwise from pin 1 at the top of the left side.
                let mut sorted = free;
                sorted.sort_by_key(|r| r.number);
                let quarter = ((sorted.len() as f64) / 4.0).ceil() as usize;
                let step = quarter.max(1);
                let mut chunks: Vec<Vec<PinRow>> = Vec::new();
                let mut i = 0;
                while i < sorted.len() {
                    let end = (i + step).min(sorted.len());
                    chunks.push(sorted[i..end].to_vec());
                    i = end;
                }
                if !chunks.is_empty() {
                    left.extend(chunks[0].iter().cloned());
                }
                if chunks.len() > 1 {
                    bottom.extend(chunks[1].iter().cloned());
                }
                if chunks.len() > 2 {
                    right.extend(chunks[2].iter().rev().cloned());
                }
                if chunks.len() > 3 {
                    top.extend(chunks[3].iter().rev().cloned());
                }
            }
        }

        let width = |rows: &[PinRow]| -> f64 {
            rows.iter()
                .map(|r| approx_text_size(&r.name, PIN_FONT_SIZE).0 + 1.5)
                .fold(0.0, f64::max)
        };
        let up = |x: f64| (x / GRID_PITCH).ceil() * GRID_PITCH;

        let half_width = up((width(&left) + width(&right) + 6.0) / 2.0)
            .max(up(
                (top.len().max(bottom.len()) as f64 + 1.0) * GRID_PITCH / 2.0
            ))
            .max(GRID_PITCH);
        let top_room = if top.is_empty() {
            0.0
        } else {
            up(width(&top) + 2.0)
        };
        let bottom_room = if bottom.is_empty() {
            0.0
        } else {
            up(width(&bottom) + 2.0)
        };
        let rows_high = left.len().max(right.len()).max(1) as i32;
        let first_row = ((rows_high - 1) / 2) as f64 * GRID_PITCH;
        let body_top = first_row + GRID_PITCH + top_room;
        let body_bottom = first_row - rows_high as f64 * GRID_PITCH - bottom_room;

        let make_pin = |row: &PinRow, origin: Pt, angle: f64| -> Primitive {
            let mut p = Primitive::new(PrimitiveKind::Pin, vec![origin]);
            p.number = row.number;
            p.text = row.name.clone();
            p.angle = angle;
            p.radius = GRID_PITCH;
            p.pin_type = Some(row.pin_type);
            p
        };

        let mut items = vec![Primitive::new(
            PrimitiveKind::Rectangle,
            vec![
                Pt::new(-half_width, body_bottom),
                Pt::new(-half_width, body_top),
                Pt::new(half_width, body_top),
                Pt::new(half_width, body_bottom),
            ],
        )];
        for (i, row) in left.iter().enumerate() {
            items.push(make_pin(
                row,
                Pt::new(-half_width - GRID_PITCH, first_row - i as f64 * GRID_PITCH),
                0.0,
            ));
        }
        for (i, row) in right.iter().enumerate() {
            items.push(make_pin(
                row,
                Pt::new(half_width + GRID_PITCH, first_row - i as f64 * GRID_PITCH),
                std::f64::consts::PI,
            ));
        }
        let across = |count: usize| -(((count as i32) - 1) / 2) as f64 * GRID_PITCH;
        for (i, row) in top.iter().enumerate() {
            items.push(make_pin(
                row,
                Pt::new(
                    across(top.len()) + i as f64 * GRID_PITCH,
                    body_top + GRID_PITCH,
                ),
                -std::f64::consts::FRAC_PI_2,
            ));
        }
        for (i, row) in bottom.iter().enumerate() {
            items.push(make_pin(
                row,
                Pt::new(
                    across(bottom.len()) + i as f64 * GRID_PITCH,
                    body_bottom - GRID_PITCH,
                ),
                std::f64::consts::FRAC_PI_2,
            ));
        }

        let mut reference = Primitive::new(
            PrimitiveKind::Text,
            vec![Pt::new(
                0.0,
                body_top
                    + if top.is_empty() {
                        5.0
                    } else {
                        GRID_PITCH + 5.0
                    },
            )],
        );
        reference.field = Some(LabelField::Reference);
        items.push(reference);
        let mut name_label = Primitive::new(
            PrimitiveKind::Text,
            vec![Pt::new(
                0.0,
                body_bottom
                    - if bottom.is_empty() {
                        5.0
                    } else {
                        GRID_PITCH + 5.0
                    },
            )],
        );
        name_label.field = Some(LabelField::Name);
        items.push(name_label);

        let info = PartInfo {
            prefix: if prefix.is_empty() {
                "U".to_string()
            } else {
                prefix.to_string()
            },
            name: name.to_string(),
            footprint: footprint.to_string(),
            ..PartInfo::default()
        };
        let mut part = Part::new(items, Some(info));
        part.sync_labels();
        part
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_types_sides_and_swapped_columns() {
        let rows =
            PinTable::parse("Pin\tName\tType\n1\tVDD\tpower\n2\tP0.00\tio\tR\nNC,3\n4 nRESET in");
        assert_eq!(
            rows.iter().map(|r| r.number).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(rows[0].pin_type, PinType::Power);
        assert_eq!(rows[1].pin_type, PinType::Bidirectional);
        assert_eq!(rows[1].side, Some(PinSide::Right));
        assert_eq!(rows[2].name, "NC");
        assert_eq!(rows[2].pin_type, PinType::NoConnect);
        assert_eq!(rows[3].pin_type, PinType::Input);
    }

    #[test]
    fn guesses_supply_and_ground_names() {
        assert_eq!(PinTable::guess_type("VDD"), PinType::Power);
        assert_eq!(PinTable::guess_type("GND_PAD"), PinType::Power);
        assert_eq!(PinTable::guess_type("NC"), PinType::NoConnect);
        assert_eq!(PinTable::guess_type("P0.00"), PinType::Passive);
    }
}
