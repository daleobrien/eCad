//! Footprints that aren't two rows of pins: whole boards and modules (a XIAO,
//! a Pico, an ESP32-WROOM), connectors, and parts on wire leads. Holes and
//! pads go where the maker's drawing has them, with the outline, a board's
//! USB connector and antenna, and marks such as a `+` drawn. A `board` block
//! measures from the outline's top left corner, right and down, as makers'
//! drawings do. The outline's middle is at (0, 0).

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
    let once = [
        "description",
        "from",
        "size",
        "outline",
        "round",
        "pitch",
        "fitted",
        "courtyard",
    ];
    let many = [
        "holes", "ovals", "slots", "pads", "dots", "hole", "mark", "line", "text", "usb",
        "antenna", "box",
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
            "ovals" => run(&line.value, 3).map(|r| r.pads(pitch, Copper::Oval)),
            "slots" => run(&line.value, 4).map(|r| r.pads(pitch, Copper::Slot)),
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
    let first = first.cloned();
    let only_holes = !footprint.pads.is_empty() && footprint.pads.iter().all(|p| p.unplated);
    if first.is_none() && !only_holes {
        bail!("{} has no pin 1", block.name);
    }
    let fitted = match block.get("fitted") {
        None => true,
        Some("no") => false,
        Some(other) => bail!("{}: fitted is \"no\", not {other}", block.name),
    };
    footprint.attributes = FootprintAttributes {
        exclude_from_bom: !fitted,
        exclude_from_positions: !fitted,
        through_hole: footprint
            .pads
            .iter()
            .any(|p| p.drill.is_some() && !p.unplated),
        ..Default::default()
    };

    let mut shapes: Vec<Vec<Pt>> = vec![match block.get("outline") {
        _ if block.get("round").is_some() => Vec::new(),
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
    if let Some(text) = block.get("round") {
        let words: Vec<&str> = text.split_whitespace().collect();
        let (width, flat) = match words[..] {
            [width] => (width, None),
            [width, flat, "left"] => (width, Some((flat.parse()?, 0.0))),
            [width, flat, "down"] => (width, Some((flat.parse()?, 90.0))),
            _ => bail!(
                "{}: round is its width, its flat and left or down",
                block.name
            ),
        };
        let round = round(width.parse::<f64>()? / 2.0, flat, &footprint.pads);
        footprint.graphics.extend(round);
    }
    for text in block.all("line") {
        let n = measures(text, 4)?;
        let ends = clear_of(place(n[0], n[1]), place(n[2], n[3]), &footprint.pads);
        let lines = ends.into_iter();
        let lines = lines.map(|(a, b)| silk(PrimitiveKind::Line, vec![a, b]));
        footprint.graphics.extend(lines);
    }
    for text in block.all("text") {
        let (at, words) = words_at(text).with_context(|| format!("{}: text {text}", block.name))?;
        footprint.texts.push(FootprintText {
            kind: FootprintTextKind::User,
            text: words,
            at: place(at.x, at.y),
            rotation: 0.0,
            size: 1.0,
            layer: FootprintLayer::Silk,
            back: false,
            hidden: false,
        });
    }
    for text in block.all("mark") {
        let n = measures(text, 3)?;
        footprint
            .graphics
            .push(circle(place(n[0], n[1]), n[2] / 2.0));
    }
    if let Some(first) = first.filter(|p| p.drill.is_none()) {
        let dot = dot_place(&first, &footprint.pads);
        let dot = dot.map(|at| circle(at, DOT_RADIUS));
        footprint.graphics.extend(dot);
    }
    match block.get("courtyard") {
        None => {
            let area = courtyard(&footprint);
            footprint.graphics.push(area);
        }
        Some("no") => {}
        Some(other) => bail!("{}: courtyard is \"no\", not {other}", block.name),
    }
    Ok(footprint)
}

#[derive(Copy, Clone, PartialEq)]
enum Copper {
    Hole,
    /// A pad longer one way, with a round hole.
    Oval,
    Slot,
    Flat,
    Dot,
}

/// Pins in a line, a pitch apart.
struct Run {
    x: f64,
    y: f64,
    /// A hole's pad and drill, a pad's width and height (then the drill, or
    /// the slot's width and height), or a dot's width.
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
                Copper::Oval if number == 1 => (PadShape::Rect, Size(wide, self.size[1])),
                Copper::Oval | Copper::Slot => (PadShape::Oval, Size(wide, self.size[1])),
                Copper::Flat => (PadShape::RoundRect, Size(wide, self.size[1])),
            };
            let drill = match copper {
                Copper::Hole => Some(self.size[1]),
                Copper::Oval => Some(self.size[2]),
                Copper::Slot => Some(self.size[2].min(self.size[3])),
                Copper::Flat | Copper::Dot => None,
            };
            Pad {
                number,
                shape,
                center: Pt::new(self.x + self.step.0 * along, self.y + self.step.1 * along),
                size,
                drill,
                slot: (copper == Copper::Slot).then(|| Size(self.size[2], self.size[3])),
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

/// `2.5 1 +`: where words go, and the words.
fn words_at(text: &str) -> Result<(Pt, String)> {
    let mut words = text.splitn(3, ' ');
    let (Some(x), Some(y), Some(said)) = (words.next(), words.next(), words.next()) else {
        bail!("give the place, then the words");
    };
    Ok((Pt::new(x.parse()?, y.parse()?), said.to_string()))
}

/// A round part's outline: its body, and the ink of it that keeps off
/// `pads`. With `flat`, the side that far left of the middle is cut off, as
/// an LED's is at its cathode, then turned by so many degrees.
fn round(radius: f64, flat: Option<(f64, f64)>, pads: &[Pad]) -> Vec<FootprintGraphic> {
    let turn = flat.map_or(0.0, |(_, turn)| turn);
    let at = |degrees: f64| {
        let (sin, cos) = (degrees + turn).to_radians().sin_cos();
        Pt::new(tidy(radius * cos), tidy(radius * sin))
    };
    let arc = |layer, from: f64, to: f64, width| {
        let points = vec![at(from), at((from + to) / 2.0), at(to)];
        graphic(layer, PrimitiveKind::Arc3pt, points, width)
    };
    // The arc goes round from the flat's top end to its bottom one, or from
    // half way round to there again.
    let end = flat.map_or(180.0, |(flat, _)| {
        180.0 - (flat / radius).acos().to_degrees()
    });
    let mut out = vec![
        arc(FootprintLayer::Fab, -end, 0.0, 0.1),
        arc(FootprintLayer::Fab, 0.0, end, 0.1),
    ];
    if flat.is_some() {
        let ends = vec![at(-end), at(end)];
        let ink = clear_of(ends[0], ends[1], pads).into_iter();
        out.extend(ink.map(|(a, b)| silk(PrimitiveKind::Line, vec![a, b])));
        out.push(graphic(FootprintLayer::Fab, PrimitiveKind::Line, ends, 0.1));
    }
    let clear = |degrees: f64| {
        pads.iter().all(|pad| {
            let off = at(degrees) - pad.center;
            let far = |off: f64, size: f64| off.abs() >= size / 2.0 + SILK_GAP;
            far(off.x, pad.size.0) || far(off.y, pad.size.1)
        })
    };
    const STEPS: usize = 180;
    let step = |i: usize| -end + 2.0 * end * i as f64 / STEPS as f64;
    let mut from = None;
    for i in 0..=STEPS {
        match (clear(step(i)), from) {
            (true, None) => from = Some(i),
            (true, Some(start)) if i == STEPS || i - start == STEPS / 2 => {
                out.push(arc(FootprintLayer::Silk, step(start), step(i), SILK));
                from = Some(i);
            }
            (false, Some(start)) => {
                if i - start > 2 {
                    out.push(arc(FootprintLayer::Silk, step(start), step(i - 1), SILK));
                }
                from = None;
            }
            _ => {}
        }
    }
    out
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

/// Where a dot marks pad `first`: to its left, or where another of `pads` is
/// there, above, right or below. A lone pad needs none.
fn dot_place(first: &Pad, pads: &[Pad]) -> Option<Pt> {
    let across = first.size.0 / 2.0 + DOT_GAP;
    let along = first.size.1 / 2.0 + DOT_GAP;
    let sides = [(-across, 0.0), (0.0, along), (across, 0.0), (0.0, -along)];
    let free = |at: &Pt| {
        pads.iter().all(|pad| {
            let gap = |half: f64| half / 2.0 + DOT_RADIUS + SILK_GAP;
            let (x, y) = (at.x - pad.center.x, at.y - pad.center.y);
            x.abs() >= gap(pad.size.0) || y.abs() >= gap(pad.size.1)
        })
    };
    let mut places = sides
        .into_iter()
        .map(|(x, y)| Pt::new(tidy(first.center.x + x), tidy(first.center.y + y)));
    places.find(free).filter(|_| pads.len() > 1)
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
    fn a_slot_is_as_wide_as_its_narrow_way() {
        let f = made("  slots 5 5 4 2 3 1 down 1\n  ovals 5 9 1 2 0.7 right 2 3\n").unwrap();
        assert_eq!(f.pads[0].drill, Some(1.0));
        assert_eq!(f.pads[0].slot, Some(Size(3.0, 1.0)));
        assert_eq!(f.pads[1].drill, Some(0.7));
        assert_eq!((f.pads[2].slot, f.pads[2].size), (None, Size(1.0, 2.0)));
    }

    /// The ink goes all the way round but for where the pads are, and stops
    /// at the flat.
    #[test]
    fn a_round_part_is_drawn_round() {
        let silk = |f: &Footprint| -> Vec<Vec<Pt>> {
            let ink = f
                .graphics
                .iter()
                .filter(|g| g.layer == FootprintLayer::Silk);
            ink.map(|g| g.item.points.clone()).collect()
        };
        let inside = made("  round 10\n  holes 4 10 1 0.6 right 1 2\n").unwrap();
        assert_eq!(silk(&inside).len(), 2);
        let ends = silk(&inside);
        assert_eq!(
            (ends[0][0], ends[1][2]),
            (Pt::new(-5.0, 0.0), Pt::new(-5.0, 0.0))
        );
        let over = made("  round 10\n  holes 10 10 2 0.6 right 1\n").unwrap();
        for ink in silk(&over).iter().flatten() {
            assert!(ink.x < 4.0 || ink.y.abs() > 1.0, "{ink:?}");
        }
        let cut = made("  round 10 4 left\n  holes 4 10 1 0.6 right 1 2\n").unwrap();
        assert!(silk(&cut).iter().flatten().all(|p| p.x > -4.001));
        assert_eq!(silk(&cut).len(), 3);
        let down = made("  round 10 4 down\n  holes 4 10 1 0.6 right 1 2\n").unwrap();
        assert!(silk(&down).iter().flatten().all(|p| p.y > -4.001));
    }

    #[test]
    fn a_dot_by_pin_1_keeps_off_the_other_pads() {
        let dots = |lines: &str| {
            let f = made(lines).unwrap();
            let round = |g: &&FootprintGraphic| g.item.kind == PrimitiveKind::Circle2pt;
            let dots = f.graphics.iter().filter(round);
            dots.map(|g| g.item.points[0]).collect::<Vec<_>>()
        };
        let pin = Pt::new(5.0 - 5.0, 10.0 - 5.0);
        let left = dots("  pads 5 5 1 1 down 1 2\n");
        assert_eq!(left, [Pt::new(pin.x - 1.0, pin.y)]);
        let above = dots("  pads 5 5 2 1 left 1 2\n");
        assert_eq!(above, [Pt::new(pin.x, pin.y + 1.0)]);
        assert!(dots("  pads 5 5 1 1 left 1\n").is_empty());
    }

    #[test]
    fn a_board_may_be_only_a_hole() {
        let hole = made("  hole 5 5 3.2\n").unwrap();
        assert!(hole.pads.len() == 1 && hole.pads[0].unplated);
        assert!(!hole.attributes.through_hole && !hole.attributes.exclude_from_bom);
        let bare = made("  fitted no\n  hole 5 5 3.2\n").unwrap().attributes;
        assert!(bare.exclude_from_bom && bare.exclude_from_positions);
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
            "  slots 1 2 1.7 1 down 1\n",
            "  holes 1 2 1.7 1 down 1\n  round 1 2 up\n",
            "  holes 1 2 1.7 1 down 1\n  text 1 +\n",
            "  holes 1 2 1.7 1 down 1\n  fitted yes\n",
        ] {
            assert!(made(wrong).is_err(), "{wrong}");
        }
    }
}
