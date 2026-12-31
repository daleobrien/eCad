//! A recipe's schematic: each part with its nets labelled on its pins, the
//! parts of a group together under its name, on the smallest sheet they
//! fit, or as many sheets of one size as it says. A part with two pins stands up when one is a supply or ground, with
//! the supply at the top.

use anyhow::{bail, ensure, Context, Result};
use ecad_core::geometry::{Pt, Rect};
use ecad_core::model::{Drawing, NetStyle, Page, Part, Primitive, PrimitiveKind, Size, TitleBlock};
use ecad_core::primitive::{Extent, Transform};
use ecad_core::{document, no_connect, pin_net};
use ecad_library::library_folder;

use crate::recipe::{Group, Item, Pin, Recipe};

/// A4 to A0, on their sides.
const SHEETS: [Size; 5] = [
    Size::new(297.0, 210.0),
    Size::new(420.0, 297.0),
    Size::new(594.0, 420.0),
    Size::new(841.0, 594.0),
    Size::new(1189.0, 841.0),
];
/// How wide a group is for its height, the best looking first.
const SHAPES: [f64; 5] = [1.5, 2.2, 1.0, 3.5, 5.0];
const GRID: f64 = 10.0;
const EDGE: f64 = 15.0;
/// The title block's room, in the bottom right corner.
const TITLE: (f64, f64) = (140.0, 45.0);
const LINE: f64 = 8.0;

/// A part with its labels, or a whole group: what to move together.
struct Cluster {
    parts: Vec<Part>,
    on: Rect,
}

/// The recipe's sheets, with no board yet.
pub fn draw(recipe: &Recipe) -> Result<Drawing> {
    let mut drawing = Drawing::new_drawing();
    // Each sheet's groups, each in every shape.
    let mut sheets: Vec<Vec<Vec<Cluster>>> = Vec::new();
    sheets.resize_with(recipe.sheets.len() + 1, Vec::new);
    for group in &recipe.groups {
        let shaped = SHAPES.map(|shape| gathered(recipe, group, shape));
        let shaped: Vec<Cluster> = shaped
            .into_iter()
            .collect::<Result<_>>()
            .with_context(|| group.title.clone())?;
        sheets[group.sheet].push(shaped);
    }
    // They're all one size: the smallest that takes the fullest.
    for size in SHEETS {
        let places: Option<Vec<_>> = sheets.iter_mut().map(|g| arranged(g, size)).collect();
        let Some(places) = places else {
            continue;
        };
        drawing.sheet_size = size;
        let names = recipe.sheets.iter();
        drawing.pages.extend(names.map(Page::new));
        for (page, (groups, places)) in drawing.pages.iter_mut().zip(sheets.into_iter().zip(places))
        {
            for (mut shaped, (shape, by)) in groups.into_iter().zip(places) {
                for mut part in shaped.swap_remove(shape).parts {
                    part.move_by(by);
                    page.parts.push(part);
                }
            }
        }
        drawing.title_block = Some(TitleBlock {
            title: recipe.title.clone(),
            ..TitleBlock::default()
        });
        return Ok(drawing);
    }
    bail!("too much for an A0 sheet")
}

/// Where each group goes on a sheet of this size, in whichever order fits:
/// they're left in it.
fn arranged(groups: &mut [Vec<Cluster>], sheet: Size) -> Option<Vec<(usize, Pt)>> {
    let sizes: [fn(&Cluster) -> f64; 3] = [area, |c| c.on.h, |c| c.on.w];
    sizes.into_iter().find_map(|size| {
        groups.sort_by(|a, b| size(&b[0]).total_cmp(&size(&a[0])));
        packed(groups, sheet)
    })
}

/// The group's parts in rows under its name, about `shape` times as wide
/// as high.
fn gathered(recipe: &Recipe, group: &Group, shape: f64) -> Result<Cluster> {
    let mut clusters = Vec::new();
    let mut items = group.items.iter().peekable();
    while let Some(item) = items.next() {
        let next = items.peek().copied();
        if let Some(joined) = next.and_then(|next| joined(recipe, item, next)) {
            clusters.push(joined);
            items.next();
        } else {
            let drawn = labelled(recipe, item, None);
            clusters.push(drawn.with_context(|| item.reference.clone())?);
        }
    }
    // Rows of about one height: the big parts first.
    clusters.sort_by_key(|c| std::cmp::Reverse((c.on.h / 40.0) as i32));
    let widest = clusters.iter().map(|c| c.on.w).fold(60.0, f64::max);
    let area: f64 = clusters.iter().map(|c| c.on.w * c.on.h).sum();
    let across = widest.max((area * shape).sqrt()).min(700.0);

    let mut parts = Vec::new();
    let notes = group.notes.iter().flat_map(|note| wrapped(note));
    let lines: Vec<String> = std::iter::once(group.title.clone()).chain(notes).collect();
    let mut wide: f64 = 0.0;
    let mut words = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let mut text = Primitive::template(PrimitiveKind::Text);
        text.points = vec![Pt::new(0.0, -(n as f64) * LINE)];
        // Straight, not round an arc.
        text.radius = 0.0;
        text.text.clone_from(line);
        // A text's place is its middle, however wide its font makes it, so
        // they're all centred.
        wide = wide.max(text.bounds().w);
        words.push(text);
    }
    for mut text in words {
        text.points[0].x = wide / 2.0;
        parts.push(Part::new(vec![text], None));
    }
    let mut top = -(lines.len() as f64) * LINE - 4.0;
    let (mut x, mut row) = (0.0, 0.0_f64);
    for cluster in clusters {
        if x > 0.0 && x + cluster.on.w > across {
            top -= row + 6.0;
            (x, row) = (0.0, 0.0);
        }
        // On the grid, so that its pins are.
        let left = ((x - cluster.on.x) / GRID).ceil() * GRID;
        let up = ((top - cluster.on.max_y()) / GRID).floor() * GRID;
        for mut part in cluster.parts {
            part.move_by(Pt::new(left, up));
            parts.push(part);
        }
        x = left + cluster.on.max_x() + 6.0;
        wide = wide.max(x);
        row = row.max(top - (cluster.on.y + up));
    }
    let on = Rect::new(0.0, top - row, wide, row - top + LINE);
    Ok(Cluster { parts, on })
}

/// Put an upright part's reference and value to the right of it: turned
/// with the part, they're across it.
fn beside(part: &mut Part) {
    let pins = part.items.iter().filter(|i| i.kind == PrimitiveKind::Pin);
    let ends: Vec<Pt> = pins.map(|pin| pin.points[0]).collect();
    // Turned a quarter, the two are only nearly in line.
    let across = (ends[0].x - ends[1].x).abs() > 0.01;
    if across || ends[0].distance(ends[1]) < 1.5 * GRID {
        return;
    }
    let body = part.items.iter().filter(|i| i.field.is_none());
    let Some(body) = body.map(Extent::bounds).reduce(|a, b| a.union(b)) else {
        return;
    };
    let mut up = 3.0;
    for shown in part.items.iter_mut().filter(|i| i.field.is_some()) {
        let half = shown.bounds().w / 2.0;
        shown.points[0] = Pt::new(body.max_x() + 3.0 + half, body.center().y + up);
        up -= 7.0;
    }
}

/// A note in lines short enough to stand over its parts.
fn wrapped(note: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in note.split_whitespace() {
        let line = lines.last_mut().expect("one to begin with");
        if !line.is_empty() && line.chars().count() + word.chars().count() > 38 {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn area(cluster: &Cluster) -> f64 {
    cluster.on.w * cluster.on.h
}

/// Each group's shape and how far to move it on `sheet`, or `None` if they
/// don't fit: all of one shape, or each the one that ends highest.
fn packed(groups: &[Vec<Cluster>], sheet: Size) -> Option<Vec<(usize, Pt)>> {
    let alike = (0..SHAPES.len()).map(|n| laid(groups, sheet, |shape| shape == n));
    let mixed = std::iter::once_with(|| laid(groups, sheet, |_| true));
    alike.chain(mixed).flatten().next()
}

fn laid(
    groups: &[Vec<Cluster>],
    sheet: Size,
    allowed: impl Fn(usize) -> bool,
) -> Option<Vec<(usize, Pt)>> {
    let title = Rect::new(sheet.width() - TITLE.0, 0.0, TITLE.0, TITLE.1);
    let mut taken = vec![title];
    let mut places = Vec::new();
    for shaped in groups {
        let shapes = shaped.iter().enumerate().filter(|(n, _)| allowed(*n));
        let found = shapes.filter_map(|(n, g)| Some((n, highest(g, sheet, &taken)?)));
        let (shape, here) = found.max_by(|a, b| a.1.y.total_cmp(&b.1.y))?;
        taken.push(here);
        let on = shaped[shape].on;
        let by = Pt::new(here.x - on.x, here.max_y() - on.max_y());
        places.push((shape, by.snapped(GRID)));
    }
    Some(places)
}

/// The highest place a group fits, then the furthest left.
fn highest(group: &Cluster, sheet: Size, taken: &[Rect]) -> Option<Rect> {
    let (w, h) = (group.on.w + 12.0, group.on.h + 10.0);
    let mut top = sheet.height() - EDGE;
    while top - h >= EDGE - 5.0 {
        let mut x = EDGE;
        while x + w <= sheet.width() - EDGE + 12.0 {
            let here = Rect::new(x, top - h, w, h);
            match taken.iter().find(|t| t.intersects(&here)) {
                None => return Some(here),
                Some(other) => x = (other.max_x() / GRID).floor() * GRID + GRID,
            }
        }
        top -= GRID;
    }
    None
}

/// Two parts drawn end to end, when a net joins only them and they lie the
/// same way: a key and its diode, or a light and its resistor.
fn joined(recipe: &Recipe, a: &Item, b: &Item) -> Option<Cluster> {
    let uses = |net: &str| {
        let items = recipe.groups.iter().flat_map(|g| &g.items);
        items.flat_map(|i| &i.nets).filter(|j| j.net == net).count()
    };
    let shared = a.nets.iter().map(|j| j.net.as_str()).find(|net| {
        let special = |n: &String| n == net;
        b.nets.iter().any(|j| j.net == **net)
            && uses(net) == 2
            && !recipe.power.iter().any(special)
            && !recipe.widths.iter().any(|(n, _)| n == net)
            && !recipe.currents.iter().any(|(n, _)| n == net)
    })?;
    let first = labelled(recipe, a, Some(shared)).ok()?;
    let mut second = labelled(recipe, b, Some(shared)).ok()?;
    // The pin on the shared net, and which way the other one is from it.
    let ends = |cluster: &Cluster, item: &Item| {
        let items = &cluster.parts[0].items;
        let pins: Vec<&Primitive> = items
            .iter()
            .filter(|i| i.kind == PrimitiveKind::Pin)
            .collect();
        let [one, two] = pins[..] else { return None };
        let (here, there) = if net_of(item, one) == Some(shared) {
            (one.points[0], two.points[0])
        } else {
            (two.points[0], one.points[0])
        };
        Some((here, there - here))
    };
    let ((here, away), (there, back)) = (ends(&first, a)?, ends(&second, b)?);
    let opposite = away.x * back.x + away.y * back.y < 0.0;
    let along = (away.x * back.y - away.y * back.x).abs() < 1.0;
    if !(opposite && along) {
        return None;
    }
    // A wire one square long between them.
    let on_to = here - away * (GRID / away.x.hypot(away.y));
    let mut wire = Primitive::template(PrimitiveKind::Wire);
    wire.points = vec![here, on_to];
    let by = on_to - there;
    for part in &mut second.parts {
        part.move_by(by);
    }
    let moved = Rect::new(
        second.on.x + by.x,
        second.on.y + by.y,
        second.on.w,
        second.on.h,
    );
    let on = first.on.union(moved);
    let parts = first.parts.into_iter().chain(second.parts);
    let parts = parts.chain([Part::new(vec![wire], None)]).collect();
    Some(Cluster { parts, on })
}

/// The part, turned the way it reads best, with its nets on its pins.
/// (A pin on `bare` is left with none.)
fn labelled(recipe: &Recipe, item: &Item, bare: Option<&str>) -> Result<Cluster> {
    let file = library_folder().join(format!("{}.ecadpart", item.path));
    let mut part = document::load_part(&file).with_context(|| item.path.clone())?;
    part.id = uuid::Uuid::new_v4();
    let info = part.info.as_mut().context("no details")?;
    let digits = item
        .reference
        .trim_start_matches(|c: char| !c.is_ascii_digit());
    info.index = Some(digits.parse().context("no number")?);
    ensure!(
        info.reference() == item.reference,
        "it's a {}",
        info.reference()
    );
    if !item.value.is_empty() {
        info.value = item.value.clone();
    }
    let info = info.clone();
    for shown in &mut part.items {
        if let Some(field) = shown.field {
            shown.text = info.text_for(field);
        }
    }

    let is_pin = |i: &&Primitive| i.kind == PrimitiveKind::Pin;
    let pins = part.items.iter().filter(is_pin).count();
    let net_of = |pin: &Primitive| net_of(item, pin);
    for joined in &item.nets {
        let mut pins = part.items.iter().filter(is_pin);
        ensure!(
            pins.any(|pin| is(&joined.pin, pin)),
            "no pin {:?}",
            joined.pin
        );
    }
    let is_power = |net: &str| recipe.power.iter().any(|p| p == net);
    // A connector's pins are side by side, so it stays as it's drawn.
    let ends = pins == 2 && info.prefix != "J";
    if ends {
        let score = |part: &Part| -> f64 {
            let two: Vec<&Primitive> = part.items.iter().filter(is_pin).collect();
            let down = two[1].points[0] - two[0].points[0];
            let pull = |pin: &Primitive| match net_of(pin) {
                Some("GND") => -1.0_f64,
                Some(net) if is_power(net) => 1.0,
                _ => 0.0,
            };
            let up = pull(two[1]) - pull(two[0]);
            if up == 0.0 {
                down.x.signum() * f64::from(down.x.abs() > down.y.abs())
            } else {
                down.y.signum() * up.signum() * f64::from(down.y.abs() > down.x.abs())
            }
        };
        for _ in 0..3 {
            if score(&part) <= 0.0 {
                part.rotate(std::f64::consts::FRAC_PI_2, Pt::ORIGIN);
            }
        }
    }

    if ends {
        beside(&mut part);
    }

    let id = part.id;
    let ends: Vec<(usize, Pt)> = part
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.kind == PrimitiveKind::Pin)
        .map(|(n, pin)| (n, pin.points[0]))
        .collect();
    // A symbol on a pin to the side runs into the pin next to it.
    let crowded = |at: Pt| {
        let mut others = ends
            .iter()
            .filter(|e| e.1 != at && (e.1.x - at.x).abs() < 0.01);
        others.any(|e| (e.1.y - at.y).abs() < 1.5 * GRID)
    };
    let found: Vec<(usize, Pt, Option<String>)> = part
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.kind == PrimitiveKind::Pin)
        .map(|(n, pin)| (n, pin.points[0], net_of(pin).map(str::to_string)))
        .collect();
    let mut page = Page::new("");
    page.parts.push(part);
    for (n, at, net) in found {
        let Some(net) = net else {
            no_connect::toggle(&mut page, id, n);
            continue;
        };
        if bare == Some(net.as_str()) {
            continue;
        }
        // A chip's pins are too close together for the symbols.
        let style = match net.as_str() {
            _ if pins > 3 || crowded(at) => NetStyle::Label,
            "GND" => NetStyle::Ground,
            net if is_power(net) => NetStyle::PowerBar,
            _ => NetStyle::Label,
        };
        ensure!(pin_net::connect_pin(&mut page, id, n, &net, style), "{net}");
    }
    let bounds = page.parts.iter().flat_map(|p| &p.items).map(|i| i.bounds());
    let on = bounds.reduce(|a, b| a.union(b)).context("empty")?;
    let parts = page.parts;
    Ok(Cluster { parts, on })
}

fn is(pin: &Pin, on: &Primitive) -> bool {
    match pin {
        Pin::Named(name) => on.text == *name,
        Pin::Number(number) => on.number == *number,
    }
}

/// The net the recipe gives a pin: one given by number wins.
pub fn net_of<'a>(item: &'a Item, pin: &Primitive) -> Option<&'a str> {
    let number = |j: &&crate::recipe::Joined| matches!(j.pin, Pin::Number(_)) && is(&j.pin, pin);
    let by_number = item.nets.iter().find(number);
    let named = || item.nets.iter().find(|j| is(&j.pin, pin));
    by_number.or_else(named).map(|j| j.net.as_str())
}
