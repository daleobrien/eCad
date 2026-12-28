//! Footprints for packages with pins down two sides: DIP, SOIC, TSSOP and
//! SOT, from the dimensions in `lists/packages.txt`. Pin 1 is top left and
//! the numbers go anticlockwise. The middle of the package is at (0, 0).

use anyhow::{bail, Context, Result};
use ecad_core::footprint::{
    Footprint, FootprintAttributes, FootprintGraphic, FootprintLayer, Pad, PadShape,
};
use ecad_core::geometry::Pt;
use ecad_core::model::{Primitive, PrimitiveKind, Size};

use crate::list::Block;

/// Silkscreen line width, and how far its middle keeps from a pad.
pub(crate) const SILK: f64 = 0.12;
pub(crate) const SILK_GAP: f64 = 0.26;
/// How far the courtyard reaches past the part and its pads.
pub(crate) const COURTYARD: f64 = 0.25;
/// Radius of the notch at a DIP's pin 1 end.
const NOTCH: f64 = 1.0;

/// A package's dimensions, in millimetres.
#[derive(Debug)]
pub struct Package {
    name: String,
    description: String,
    pitch: f64,
    /// Between the middles of the two rows of pads.
    rows: f64,
    /// Across the part, and along its side.
    pad: Size,
    drill: Option<f64>,
    body: Size,
    /// The left side's pins from the top, `None` for a gap.
    left: Vec<Option<i32>>,
    /// The right side's, from the bottom up.
    right: Vec<Option<i32>>,
    /// One pad in place of the right side: its pin and size.
    tab: Option<(i32, Size)>,
    /// A pad under the body, to take its heat away: its pin and size.
    middle: Option<(i32, Size)>,
}

impl Package {
    pub fn read(block: &Block) -> Result<Package> {
        let once = [
            "description",
            "from",
            "pins",
            "pitch",
            "rows",
            "pad",
            "drill",
            "body",
            "left",
            "right",
            "tab",
            "middle",
        ];
        if block.kind != "package" {
            bail!("\"{}\" isn't a package", block.kind);
        }
        block.allow(&once, &[])?;
        block.need("from")?;
        let size = |key: &str| block.numbers(key, 2).map(|n| Size(n[0], n[1]));
        let one = |key: &str| block.numbers(key, 1).map(|n| n[0]);
        let (left, right) = match block.get("pins") {
            Some(pins) => {
                let pins: i32 = pins.parse().with_context(|| format!("pins {pins}"))?;
                if pins < 2 || pins % 2 != 0 || block.get("left").is_some() {
                    bail!("{}: pins is an even number, or give left", block.name);
                }
                let half = pins / 2;
                let side = |range: std::ops::RangeInclusive<i32>| range.map(Some).collect();
                (side(1..=half), side(half + 1..=pins))
            }
            None => {
                let right = block.get("right").map(side).transpose()?;
                (side(block.need("left")?)?, right.unwrap_or_default())
            }
        };
        let big = |key: &str| match block.get(key) {
            Some(_) => {
                let n = block.numbers(key, 3)?;
                anyhow::Ok(Some((n[0] as i32, Size(n[1], n[2]))))
            }
            None => Ok(None),
        };
        let (tab, middle) = (big("tab")?, big("middle")?);
        if right.is_empty() == tab.is_none() {
            bail!("{}: give the right side or a tab", block.name);
        }
        Ok(Package {
            name: block.name.clone(),
            description: block.need("description")?.to_string(),
            pitch: one("pitch")?,
            rows: one("rows")?,
            pad: size("pad")?,
            drill: block.get("drill").map(|_| one("drill")).transpose()?,
            body: size("body")?,
            left,
            right,
            tab,
            middle,
        })
    }

    pub fn footprint(&self) -> Footprint {
        let pads = self.pads();
        let mut graphics = self.silk(&pads);
        graphics.extend(self.outlines(&pads, &graphics));
        Footprint {
            name: self.name.clone(),
            description: self.description.clone(),
            pads,
            graphics,
            attributes: FootprintAttributes {
                through_hole: self.drill.is_some(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn pads(&self) -> Vec<Pad> {
        let x = self.rows / 2.0;
        // From the middle of a side, going up for `up` of 1.
        let along = |i: usize, count: usize, up: f64| {
            tidy(up * (i as f64 - (count as f64 - 1.0) / 2.0) * self.pitch)
        };
        let mut pads = Vec::new();
        for (side, x, up) in [(&self.left, -x, -1.0), (&self.right, x, 1.0)] {
            for (i, number) in side.iter().enumerate() {
                let Some(number) = *number else { continue };
                let shape = match (self.drill, number) {
                    (None, _) => PadShape::RoundRect,
                    (Some(_), 1) => PadShape::Rect,
                    (Some(_), _) if self.pad.0 == self.pad.1 => PadShape::Circle,
                    (Some(_), _) => PadShape::Oval,
                };
                pads.push(Pad {
                    number,
                    shape,
                    center: Pt::new(x, along(i, side.len(), up)),
                    size: self.pad,
                    drill: self.drill,
                    ..Default::default()
                });
            }
        }
        for (big, x) in [(self.tab, x), (self.middle, 0.0)] {
            let Some((number, size)) = big else { continue };
            pads.push(Pad {
                number,
                shape: PadShape::RoundRect,
                center: Pt::new(x, 0.0),
                size,
                // A quarter of a big pad's side would round it too much.
                roundrect_ratio: Some(0.1),
                ..Default::default()
            });
        }
        pads
    }

    /// Through-hole: the body, between the rows, notched at pin 1's end.
    /// Surface mount: a line at each end of the body, clear of the pads, the
    /// top one running out over pin 1.
    fn silk(&self, pads: &[Pad]) -> Vec<FootprintGraphic> {
        let inner = (self.rows - self.pad.0) / 2.0 - SILK_GAP;
        let top_pad = pads.iter().map(|p| p.center.y + p.size.1 / 2.0);
        let clear = top_pad.fold(0.0, f64::max) + SILK_GAP;
        let mut out = Vec::new();
        let mut line = |a: Pt, b: Pt| out.push(silk(PrimitiveKind::Line, vec![a, b]));
        if self.drill.is_some() {
            let (x, y) = (tidy(inner), self.body.1 / 2.0);
            line(Pt::new(-x, y), Pt::new(-x, -y));
            line(Pt::new(-x, -y), Pt::new(x, -y));
            line(Pt::new(x, -y), Pt::new(x, y));
            line(Pt::new(x, y), Pt::new(NOTCH, y));
            line(Pt::new(-NOTCH, y), Pt::new(-x, y));
            out.push(silk(
                PrimitiveKind::Arc3pt,
                vec![
                    Pt::new(-NOTCH, y),
                    Pt::new(0.0, y - NOTCH),
                    Pt::new(NOTCH, y),
                ],
            ));
        } else {
            let x = self.body.0 / 2.0;
            let y = tidy((self.body.1 / 2.0 + SILK / 2.0).max(clear));
            let out_to = tidy(-(self.rows + self.pad.0) / 2.0);
            line(Pt::new(out_to, y), Pt::new(x, y));
            line(Pt::new(-x, -y), Pt::new(x, -y));
        }
        out
    }

    /// The body on the assembly layer, its corner cut at pin 1, and the
    /// courtyard round it all, `silk` too.
    fn outlines(&self, pads: &[Pad], silk: &[FootprintGraphic]) -> Vec<FootprintGraphic> {
        let (x, y) = (self.body.0 / 2.0, self.body.1 / 2.0);
        let cut = (x / 2.0).min(1.0);
        let corners = [
            Pt::new(tidy(cut - x), y),
            Pt::new(x, y),
            Pt::new(x, -y),
            Pt::new(-x, -y),
            Pt::new(-x, tidy(y - cut)),
        ];
        let mut out: Vec<FootprintGraphic> = (0..corners.len())
            .map(|i| {
                let ends = vec![corners[i], corners[(i + 1) % corners.len()]];
                graphic(FootprintLayer::Fab, PrimitiveKind::Line, ends, 0.1)
            })
            .collect();
        let reach = |body: f64, of: fn(&Pad) -> f64| {
            tidy(pads.iter().map(of).fold(body, f64::max) + COURTYARD)
        };
        let x = reach(x, |p| p.center.x.abs() + p.size.0 / 2.0);
        let silk = silk.iter().flat_map(|g| &g.item.points);
        let y = silk.map(|p| p.y.abs() + SILK / 2.0).fold(y, f64::max);
        let y = reach(y, |p| p.center.y.abs() + p.size.1 / 2.0);
        let corners = vec![
            Pt::new(-x, -y),
            Pt::new(-x, y),
            Pt::new(x, y),
            Pt::new(x, -y),
        ];
        out.push(graphic(
            FootprintLayer::Courtyard,
            PrimitiveKind::Rectangle,
            corners,
            0.05,
        ));
        out
    }
}

/// `1 2 -`: a side's pins, a dash for a gap.
fn side(text: &str) -> Result<Vec<Option<i32>>> {
    text.split_whitespace()
        .map(|word| match word {
            "-" => Ok(None),
            _ => word
                .parse()
                .map(Some)
                .with_context(|| format!("\"{word}\" isn't a pin number")),
        })
        .collect()
}

/// Rounded to a millionth of a millimetre, so sums come out as typed; adding
/// 0 turns -0 into 0.
pub(crate) fn tidy(mm: f64) -> f64 {
    (mm * 1e6).round() / 1e6 + 0.0
}

pub(crate) fn silk(kind: PrimitiveKind, points: Vec<Pt>) -> FootprintGraphic {
    graphic(FootprintLayer::Silk, kind, points, SILK)
}

pub(crate) fn graphic(
    layer: FootprintLayer,
    kind: PrimitiveKind,
    points: Vec<Pt>,
    line_width: f64,
) -> FootprintGraphic {
    let mut item = Primitive::new(kind, points);
    item.line_width = line_width;
    FootprintGraphic {
        layer,
        back: false,
        item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list;

    fn package(text: &str) -> Result<Footprint> {
        Package::read(&list::read(text).unwrap()[0]).map(|p| p.footprint())
    }

    const SIZES: &str = "  description d\n  from f\n  pitch 1\n  rows 6\n  pad 1 0.5\n  body 4 5\n";

    fn at(footprint: &Footprint, number: i32) -> Vec<Pt> {
        let pads = footprint.pads.iter().filter(|p| p.number == number);
        pads.map(|p| p.center).collect()
    }

    #[test]
    fn numbers_go_anticlockwise_from_the_top_left() {
        let f = package(&format!("package P\n{SIZES}  pins 8\n")).unwrap();
        assert_eq!(at(&f, 1), [Pt::new(-3.0, 1.5)]);
        assert_eq!(at(&f, 4), [Pt::new(-3.0, -1.5)]);
        assert_eq!(at(&f, 5), [Pt::new(3.0, -1.5)]);
        assert_eq!(at(&f, 8), [Pt::new(3.0, 1.5)]);
        assert!(!f.attributes.through_hole);
    }

    #[test]
    fn a_side_can_have_a_gap_or_a_tab() {
        let sides = "  left 1 2 3\n  right 4 - 5\n";
        let f = package(&format!("package P\n{SIZES}{sides}")).unwrap();
        assert_eq!(f.pads.len(), 5);
        assert_eq!(at(&f, 4), [Pt::new(3.0, -1.0)]);
        assert_eq!(at(&f, 5), [Pt::new(3.0, 1.0)]);
        let f = package(&format!("package P\n{SIZES}  left 1 2 3\n  tab 2 2 3\n")).unwrap();
        assert_eq!(at(&f, 2), [Pt::new(-3.0, 0.0), Pt::new(3.0, 0.0)]);
        let f = package(&format!("package P\n{SIZES}  pins 8\n  middle 9 2 3\n")).unwrap();
        assert_eq!(at(&f, 9), [Pt::new(0.0, 0.0)]);
    }

    #[test]
    fn a_package_that_makes_no_sense_is_refused() {
        for wrong in ["  pins 7\n", "  left 1 2\n", "", "  pins 8\n  tab 2 1 1\n"] {
            assert!(package(&format!("package P\n{SIZES}{wrong}")).is_err());
        }
    }
}
