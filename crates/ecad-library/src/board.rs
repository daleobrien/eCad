//! Footprints for whole boards and modules (a XIAO, a Pico, an ESP32-WROOM):
//! rows of holes and pads where the maker's drawing has them, with the
//! board's outline, USB connector and antenna drawn. A `board` block in
//! `lists/packages.txt` measures from the outline's top left corner, right
//! and down, as makers' drawings do. The outline's middle is at (0, 0).

use anyhow::{bail, Context, Result};
use ecad_core::footprint::{
    Footprint, FootprintAttributes, FootprintGraphic, FootprintLayer, FootprintText,
    FootprintTextKind, Pad, PadShape,
};
use ecad_core::geometry::Pt;
use ecad_core::model::{PrimitiveKind, Size};

use crate::list::Block;
use crate::package::{graphic, silk, tidy, COURTYARD, SILK, SILK_GAP};

/// How far the dot by pin 1 of a surface-mount board is from its pad.
const DOT_GAP: f64 = 0.5;
const DOT_RADIUS: f64 = 0.15;

/// The footprint of the board `block` describes.
pub fn footprint(block: &Block) -> Result<Footprint> {
    let once = ["description", "from", "size", "outline", "pitch"];
    let many = [
        "holes", "pads", "dots", "hole", "mark", "usb", "antenna", "box",
    ];
    block.allow(&once, &many)?;
    block.need("from")?;
    let size = block.numbers("size", 2)?;
    let place = |x: f64, y: f64| Pt::new(tidy(x - size[0] / 2.0), tidy(size[1] / 2.0 - y));
    let mut footprint = Footprint {
        name: block.name.clone(),
        description: block.need("description")?.to_string(),
        ..Default::default()
    };
    let pitch = block.numbers("pitch", 1)?[0];
    for line in &block.lines {
        let made = match line.key.as_str() {
            "holes" => run(&line.value, 2).map(|r| r.pads(pitch, Copper::Hole)),
            "pads" => run(&line.value, 2).map(|r| r.pads(pitch, Copper::Flat)),
            "dots" => run(&line.value, 1).map(|r| r.pads(pitch, Copper::Dot)),
            "hole" => measures(&line.value, 3).map(|n| vec![bare_hole(&n)]),
            _ => continue,
        };
        let pads = made.with_context(|| format!("{}: {} {}", block.name, line.key, line.value))?;
        footprint.pads.extend(pads.into_iter().map(|mut pad| {
            pad.center = place(pad.center.x, pad.center.y);
            pad
        }));
    }
    let first = footprint.pads.iter().find(|p| p.number == 1);
    let first = first
        .with_context(|| format!("{} has no pin 1", block.name))?
        .clone();
    footprint.attributes = FootprintAttributes {
        through_hole: footprint
            .pads
            .iter()
            .any(|p| p.drill.is_some() && !p.unplated),
        ..Default::default()
    };

    let mut shapes: Vec<Vec<Pt>> = vec![match block.get("outline") {
        Some(text) => {
            let n = measures(text, 0)?;
            if n.len() < 6 || n.len() % 2 != 0 {
                bail!("{}: an outline is three corners or more", block.name);
            }
            n.chunks(2).map(|c| place(c[0], c[1])).collect()
        }
        None => corners(&[0.0, 0.0, size[0], size[1]], place),
    }];
    for key in ["usb", "antenna", "box"] {
        for text in block.all(key) {
            let n = measures(text, 4)?;
            shapes.push(corners(&n, place));
            if key == "antenna" {
                footprint.texts.push(FootprintText {
                    kind: FootprintTextKind::User,
                    text: "Antenna".to_string(),
                    at: place(n[0] + n[2] / 2.0, n[1] + n[3] / 2.0),
                    rotation: 0.0,
                    size: 1.0,
                    layer: FootprintLayer::Silk,
                    back: false,
                    hidden: false,
                });
            }
        }
    }
    for shape in &shapes {
        for (i, a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            let fab = graphic(FootprintLayer::Fab, PrimitiveKind::Line, vec![*a, b], 0.1);
            footprint.graphics.push(fab);
            let seen = clear_of(*a, b, &footprint.pads);
            let seen = seen
                .into_iter()
                .map(|(a, b)| silk(PrimitiveKind::Line, vec![a, b]));
            footprint.graphics.extend(seen);
        }
    }
    for text in block.all("mark") {
        let n = measures(text, 3)?;
        footprint
            .graphics
            .push(circle(place(n[0], n[1]), n[2] / 2.0));
    }
    if first.drill.is_none() {
        let left = first.center.x - first.size.0 / 2.0 - DOT_GAP;
        footprint
            .graphics
            .push(circle(Pt::new(tidy(left), first.center.y), DOT_RADIUS));
    }
    let courtyard = courtyard(&footprint);
    footprint.graphics.push(courtyard);
    Ok(footprint)
}

#[derive(Copy, Clone, PartialEq)]
enum Copper {
    Hole,
    Flat,
    Dot,
}

/// Pins in a line, a pitch apart.
struct Run {
    x: f64,
    y: f64,
    /// A hole's pad and drill, a pad's width and height, or a dot's width.
    size: Vec<f64>,
    step: (f64, f64),
    pins: Vec<i32>,
}

/// `1.27 2.54 1.7 1 down 1 2 3`: where the first is, `sizes` sizes, which
/// way the rest go, and their pins.
fn run(text: &str, sizes: usize) -> Result<Run> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let numbers = 2 + sizes;
    if words.len() < numbers + 2 {
        bail!("give the place, size, direction and pins");
    }
    let n = measures(&words[..numbers].join(" "), numbers)?;
    if n[2..].iter().any(|s| *s <= 0.0) {
        bail!("a size is more than 0");
    }
    let step = match words[numbers] {
        "down" => (0.0, 1.0),
        "up" => (0.0, -1.0),
        "right" => (1.0, 0.0),
        "left" => (-1.0, 0.0),
        other => bail!("\"{other}\" isn't down, up, left or right"),
    };
    let mut pins = Vec::new();
    for word in &words[numbers + 1..] {
        match word.split_once("..") {
            Some((a, b)) => {
                let (a, b): (i32, i32) = (a.parse()?, b.parse()?);
                if a >= b {
                    bail!("{word}: from the lower to the higher");
                }
                pins.extend(a..=b);
            }
            None => pins.push(word.parse().with_context(|| format!("pin {word}"))?),
        }
    }
    Ok(Run {
        x: n[0],
        y: n[1],
        size: n[2..].to_vec(),
        step,
        pins,
    })
}

impl Run {
    fn pads(&self, pitch: f64, copper: Copper) -> Vec<Pad> {
        let pins = self.pins.iter().enumerate();
        pins.map(|(i, &number)| {
            let along = i as f64 * pitch;
            let wide = self.size[0];
            let (shape, size) = match copper {
                Copper::Hole if number == 1 => (PadShape::Rect, Size(wide, wide)),
                Copper::Hole | Copper::Dot => (PadShape::Circle, Size(wide, wide)),
                Copper::Flat => (PadShape::RoundRect, Size(wide, self.size[1])),
            };
            Pad {
                number,
                shape,
                center: Pt::new(self.x + self.step.0 * along, self.y + self.step.1 * along),
                size,
                drill: (copper == Copper::Hole).then(|| self.size[1]),
                ..Default::default()
            }
        })
        .collect()
    }
}

/// A mounting hole: `x y` and how wide.
fn bare_hole(n: &[f64]) -> Pad {
    Pad {
        number: 0,
        shape: PadShape::Circle,
        center: Pt::new(n[0], n[1]),
        size: Size(n[2], n[2]),
        drill: Some(n[2]),
        unplated: true,
        ..Default::default()
    }
}

/// The numbers in `text`, `count` of them unless that's 0. They may be less
/// than 0: a connector stands out past the board's edge.
fn measures(text: &str, count: usize) -> Result<Vec<f64>> {
    let numbers: Result<Vec<f64>, _> = text.split_whitespace().map(str::parse).collect();
    let numbers = numbers.with_context(|| format!("\"{text}\" isn't all numbers"))?;
    if (count > 0 && numbers.len() != count) || numbers.iter().any(|n| !n.is_finite()) {
        bail!("\"{text}\" isn't {count} numbers");
    }
    Ok(numbers)
}

/// The corners of the box `x y wide high`.
fn corners(n: &[f64], place: impl Fn(f64, f64) -> Pt) -> Vec<Pt> {
    let (x, y, right, bottom) = (n[0], n[1], n[0] + n[2], n[1] + n[3]);
    vec![
        place(x, y),
        place(right, y),
        place(right, bottom),
        place(x, bottom),
    ]
}

fn circle(middle: Pt, radius: f64) -> FootprintGraphic {
    let edge = Pt::new(tidy(middle.x + radius), middle.y);
    silk(PrimitiveKind::Circle2pt, vec![middle, edge])
}

/// The pieces of the line from `a` to `b` that keep off `pads`: silkscreen
/// over a pad spoils its solder.
fn clear_of(a: Pt, b: Pt, pads: &[Pad]) -> Vec<(Pt, Pt)> {
    // How much of the line, from 0 to 1, is still there.
    let mut left = vec![(0.0, 1.0)];
    for pad in pads {
        let half = |size: f64| size / 2.0 + SILK_GAP;
        let Some((from, to)) = inside(a, b, pad.center, half(pad.size.0), half(pad.size.1)) else {
            continue;
        };
        left = left
            .iter()
            .flat_map(|&(s, e): &(f64, f64)| [(s, e.min(from)), (s.max(to), e)])
            .filter(|(s, e)| e - s > 1e-9)
            .collect();
    }
    let long = a.distance(b);
    let at = |t: f64| Pt::new(tidy(a.x + (b.x - a.x) * t), tidy(a.y + (b.y - a.y) * t));
    // A speck of ink says nothing.
    let pieces = left
        .into_iter()
        .filter(|(s, e)| (e - s) * long > 2.0 * SILK);
    pieces.map(|(s, e)| (at(s), at(e))).collect()
}

/// Where the line from `a` to `b` is in the box round `middle`, as parts of
/// its length.
fn inside(a: Pt, b: Pt, middle: Pt, half_x: f64, half_y: f64) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (start, along, half) in [
        (a.x - middle.x, b.x - a.x, half_x),
        (a.y - middle.y, b.y - a.y, half_y),
    ] {
        if along == 0.0 {
            if start.abs() >= half {
                return None;
            }
            continue;
        }
        let (s, e) = ((-half - start) / along, (half - start) / along);
        from = from.max(s.min(e));
        to = to.min(s.max(e));
    }
    (from < to).then_some((from, to))
}

/// The box round everything `footprint` has.
fn courtyard(footprint: &Footprint) -> FootprintGraphic {
    let pads = footprint.pads.iter().flat_map(|p| {
        let half = Pt::new(p.size.0 / 2.0, p.size.1 / 2.0);
        [p.center - half, p.center + half]
    });
    let drawn = footprint.graphics.iter().flat_map(|g| {
        let points = &g.item.points;
        let reach = match g.item.kind {
            PrimitiveKind::Circle2pt => points[0].distance(points[1]),
            _ => 0.0,
        };
        let half = Pt::new(reach, reach);
        points.iter().flat_map(move |p| [*p - half, *p + half])
    });
    let points: Vec<Pt> = pads.chain(drawn).collect();
    let low = |of: fn(&Pt) -> f64| points.iter().map(of).fold(f64::INFINITY, f64::min);
    let high = |of: fn(&Pt) -> f64| points.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
    let (x0, x1) = (
        tidy(low(|p| p.x) - COURTYARD),
        tidy(high(|p| p.x) + COURTYARD),
    );
    let (y0, y1) = (
        tidy(low(|p| p.y) - COURTYARD),
        tidy(high(|p| p.y) + COURTYARD),
    );
    graphic(
        FootprintLayer::Courtyard,
        PrimitiveKind::Rectangle,
        vec![
            Pt::new(x0, y0),
            Pt::new(x0, y1),
            Pt::new(x1, y1),
            Pt::new(x1, y0),
        ],
        0.05,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list;

    const BOARD: &str = "board B\n  description d\n  from f\n  size 10 20\n  pitch 2\n";

    fn made(lines: &str) -> Result<Footprint> {
        footprint(&list::read(&format!("{BOARD}{lines}")).unwrap()[0])
    }

    #[test]
    fn places_are_from_the_top_left_corner() {
        let f = made("  holes 1 2 1.7 1 down 1..3\n  pads 9 6 3 1 up 4 5\n").unwrap();
        let at: Vec<_> = f.pads.iter().map(|p| (p.number, p.center)).collect();
        assert_eq!(at[0], (1, Pt::new(-4.0, 8.0)));
        assert_eq!(at[2], (3, Pt::new(-4.0, 4.0)));
        assert_eq!(at[4], (5, Pt::new(4.0, 6.0)));
        assert_eq!(f.pads[0].drill, Some(1.0));
        assert_eq!(f.pads[3].size, Size(3.0, 1.0));
        assert!(f.attributes.through_hole);
    }

    #[test]
    fn silk_keeps_off_the_pads() {
        // Pads over the left edge, as a soldered module's are.
        let f = made("  pads 0 4 2 1 down 1..4\n  usb 3 -1 4 6\n").unwrap();
        let lines = f
            .graphics
            .iter()
            .filter(|g| g.layer == FootprintLayer::Silk && g.item.kind == PrimitiveKind::Line);
        for line in lines {
            let ends = &line.item.points;
            for pad in &f.pads {
                let (x, y) = (pad.size.0 / 2.0, pad.size.1 / 2.0);
                assert_eq!(inside(ends[0], ends[1], pad.center, x, y), None);
            }
        }
        assert!(!f.attributes.through_hole);
    }

    #[test]
    fn a_board_that_makes_no_sense_is_refused() {
        for wrong in [
            "",
            "  holes 1 2 1.7 1 down 2\n",
            "  holes 1 2 1.7 1 along 1\n",
            "  holes 1 2 1.7 down 1\n",
            "  pads 1 2 0 1 down 1\n",
            "  dots 1 2 1 down 3..1\n",
            "  holes 1 2 1.7 1 down 1\n  usb 1 2 3\n",
            "  holes 1 2 1.7 1 down 1\n  outline 0 0 1 1\n",
        ] {
            assert!(made(wrong).is_err(), "{wrong}");
        }
    }
}
