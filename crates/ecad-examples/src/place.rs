//! Where a recipe's parts go on the board: those it says, there, and the
//! rest by simulated annealing, which moves them about at random, less and
//! less, to bring what's joined together with none overlapping. The same
//! recipe and seed always give the same board.

use std::collections::{BTreeMap, HashMap};

use anyhow::{ensure, Context, Result};
use ecad_core::board::{Board, BoardPlacement, Track, Via, Zone};
use ecad_core::edge_curve::with_all_rounded;
use ecad_core::edge_edit::{check, slot};
use ecad_core::footprint::Footprint;
use ecad_core::geometry::{Pt, Rect};
use ecad_core::keepout::Keepout;
use ecad_core::model::{Drawing, Page, PrimitiveKind};
use ecad_core::net_props::NetProps;
use ecad_core::random::Random;
use ecad_core::{document, footprints, CopperLayer, Cutout};
use ecad_library::library_folder;

use crate::recipe::{Along, At, Item, Recipe};
use crate::sheet::net_of;

/// Parts keep this far in from the board's edge.
const EDGE: f64 = 0.8;
const GRID: f64 = 0.25;
const MOVES: u64 = 400_000;

/// A part being placed.
struct Placing {
    reference: String,
    fixed: bool,
    placement: BoardPlacement,
    /// The room it takes, in its footprint's millimetres.
    room: Rect,
    /// Its room on the board as it's placed now.
    on: Rect,
    /// The middle of its pads that matter, by net.
    pads: Vec<(usize, Pt)>,
    /// Its closest pad to another part's: its own pad, that part, and that
    /// part's pad.
    near: Option<(Pt, usize, Pt)>,
}

/// Put the recipe's board in `drawing`, its parts placed.
pub fn place(recipe: &Recipe, drawing: &mut Drawing, seed: u64) -> Result<()> {
    let size = recipe.board;
    let edge = Rect::new(0.0, 0.0, size.width(), size.height());
    let mut board = Board {
        outline: Board::rectangle(size, Pt::ORIGIN),
        ..Board::default()
    };
    let mut keepouts = Vec::new();
    cut(recipe, &mut board, edge, &mut keepouts)?;
    for pour in &recipe.pours {
        let mut zone = Zone::new(&pour.net, pour.layer);
        zone.outline = pour.at.map_or(Vec::new(), corners);
        board.zones.push(zone);
    }
    for layer in [CopperLayer::Top, CopperLayer::Bottom] {
        let mut pours = recipe.pours.iter();
        if pours.any(|p| p.layer == layer && p.at.is_none()) {
            continue;
        }
        let mut zone = Zone::new("GND", layer);
        zone.gap = recipe.gnd_gap;
        zone.outline = recipe.ground.map_or(Vec::new(), corners);
        board.zones.push(zone);
    }
    for (net, at) in &recipe.vias {
        board.vias.push(Via {
            id: uuid::Uuid::new_v4(),
            at: *at,
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: Some(net.clone()),
        });
    }
    for (net, layer, points) in &recipe.tracks {
        let mut widths = recipe.widths.iter();
        let width = widths.find(|(n, _)| n == net).map(|(_, w)| *w);
        let width = width.unwrap_or(board.track_width);
        let track = Track::new(*layer, width, points.clone());
        board.tracks.push(track);
    }
    for keepout in &recipe.keepouts {
        let [x, y, w, h] = keepout.at;
        if !keepout.top {
            keepouts.push(Rect::new(x, y, w, h));
        }
        board.keepouts.push(Keepout {
            id: uuid::Uuid::new_v4(),
            name: keepout.name.clone(),
            outline: corners(keepout.at),
            layer: keepout.top.then_some(CopperLayer::Top),
            tracks: true,
            vias: true,
            pours: true,
            // The aerial's own module is over it.
            parts: false,
            hole: false,
            extra: Default::default(),
        });
    }
    // On a mains board, only what's put there goes on the other side.
    if let (Some([x, y, w, h]), Some(_)) = (recipe.ground, &recipe.apart) {
        let (right, top) = (x + w, y + h);
        keepouts.extend([
            Rect::new(0.0, 0.0, x, size.height()),
            Rect::new(right, 0.0, size.width() - right, size.height()),
            Rect::new(0.0, 0.0, size.width(), y),
            Rect::new(0.0, top, size.width(), size.height() - top),
        ]);
        keepouts.retain(|k| k.w > 0.0 && k.h > 0.0);
    }
    let mut props: BTreeMap<&str, NetProps> = BTreeMap::new();
    for (net, width) in &recipe.widths {
        props.entry(net).or_default().track_width = Some(*width);
    }
    for (net, amps) in &recipe.currents {
        props.entry(net).or_default().current = Some(*amps);
    }
    for (net, volts) in &recipe.voltages {
        props.entry(net).or_default().voltage = Some(*volts);
    }
    for (net, gap) in &recipe.clearances {
        props.entry(net).or_default().clearance = Some(*gap);
    }
    for (net, props) in props {
        drawing.set_net_props(net, props);
    }

    let mut parts = gathered(recipe, drawing, edge, &mut keepouts)?;
    let nets = 1 + parts
        .iter()
        .flat_map(|p| &p.pads)
        .map(|p| p.0)
        .max()
        .unwrap_or(0);
    let weights = weights(recipe, nets);
    let mut done = false;
    for again in 0..4 {
        let seed = (recipe.seed + seed) * 100 + again;
        anneal(&mut parts, &weights, edge, &keepouts, recipe.gap, seed);
        if clashes(&parts, edge, &keepouts).is_empty() {
            done = true;
            break;
        }
    }
    let clashing = clashes(&parts, edge, &keepouts);
    ensure!(done, "no room: {}", clashing.join(", "));

    board.placements = parts.into_iter().map(|p| p.placement).collect();
    let mut page = Page::new("Board");
    page.board = Some(board);
    drawing.pages.push(page);
    Ok(())
}

/// Round the board's corners and cut its slots. Parts keep to where it's
/// still a board by `keepouts`.
fn cut(recipe: &Recipe, board: &mut Board, edge: Rect, keepouts: &mut Vec<Rect>) -> Result<()> {
    if recipe.round > 0.0 {
        let corners = with_all_rounded(&board.corners(), recipe.round)?;
        board.set_corners(corners);
        // As far in as a part's corner goes before it's too near the arc.
        let side = recipe.round - (recipe.round - EDGE).max(0.0) / 2f64.sqrt();
        for x in [edge.x, edge.max_x() - side] {
            for y in [edge.y, edge.max_y() - side] {
                keepouts.push(Rect::new(x, y, side, side));
            }
        }
    }
    for &(width, a, b) in &recipe.slots {
        let corners = slot(a, b, width);
        check(&corners)?;
        board.cutouts.push(Cutout::of(corners));
        keepouts.push(Rect::from_corners(a, b).inset(width / 2.0 + EDGE));
    }
    Ok(())
}

fn corners([x, y, w, h]: [f64; 4]) -> Vec<Pt> {
    let all = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    all.map(|(x, y)| Pt::new(x, y)).to_vec()
}

/// The nets' names, in the order they're numbered.
fn names(recipe: &Recipe) -> Vec<&str> {
    let mut names: Vec<&str> = recipe
        .groups
        .iter()
        .flat_map(|g| &g.items)
        .flat_map(|i| &i.nets)
        .map(|j| j.net.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// How much each net's length matters: ground is poured, and a supply goes
/// everywhere.
fn weights(recipe: &Recipe, nets: usize) -> Vec<f64> {
    let names = names(recipe);
    let weight = |n: usize| match names.get(n) {
        Some(&"GND") | None => 0.0,
        Some(name) if recipe.power.iter().any(|p| p == name) => 0.3,
        Some(_) => 1.0,
    };
    (0..nets).map(weight).collect()
}

fn gathered(
    recipe: &Recipe,
    drawing: &mut Drawing,
    edge: Rect,
    keepouts: &mut Vec<Rect>,
) -> Result<Vec<Placing>> {
    let library = library_folder();
    let names = names(recipe);
    let items: Vec<&Item> = recipe.groups.iter().flat_map(|g| &g.items).collect();
    let mut parts = Vec::new();
    let mut prints: Vec<Footprint> = Vec::new();
    let mut numbers: Vec<HashMap<String, i32>> = Vec::new();
    for item in &items {
        let mut sheets = drawing.pages.iter().flat_map(|page| &page.parts);
        let found = sheets.find(|p| {
            let info = p.info.as_ref();
            info.is_some_and(|i| i.reference() == item.reference)
        });
        let part = found.context("on the sheet")?;
        let info = part.info.as_ref().context("details")?;
        let footprint = footprints::find(&library, &info.footprint)
            .with_context(|| format!("{}: no footprint {}", item.reference, info.footprint))?;
        let mut nets = HashMap::new();
        let mut pins = HashMap::new();
        for pin in part.items.iter().filter(|i| i.kind == PrimitiveKind::Pin) {
            pins.insert(pin.text.clone(), pin.number);
            if let Some(net) = net_of(item, pin) {
                let net = names.binary_search(&net).ok().context("a net")?;
                nets.insert(pin.number, net);
            }
        }
        let pads = footprint.pads.iter();
        let pads = pads.filter_map(|pad| Some((*nets.get(&pad.number)?, pad.center)));
        let mut placing = Placing {
            reference: item.reference.clone(),
            fixed: item.at.is_some(),
            placement: BoardPlacement {
                part: part.id,
                footprint: info.footprint.clone(),
                offset: edge.center(),
                ..BoardPlacement::default()
            },
            room: footprint.keep_out(),
            on: edge,
            pads: pads.collect(),
            near: None,
        };
        if let Some(at) = item.at {
            put(&mut placing, at, &footprint, edge);
        }
        placing.on = placing.placement.world_rect(placing.room);
        parts.push(placing);
        prints.push(footprint);
        numbers.push(pins);
    }
    for (n, item) in items.iter().enumerate() {
        let Some((other, pin)) = &item.near else {
            continue;
        };
        let to = items.iter().position(|i| i.reference == *other);
        let to = to.with_context(|| format!("{}: no {other}", item.reference))?;
        let number = match pin.strip_prefix('#') {
            Some(number) => Some(number.parse()?),
            None => numbers[to].get(pin).copied(),
        };
        let pad = prints[to].pads.iter().find(|p| Some(p.number) == number);
        let there = pad.with_context(|| format!("{other} has no {pin}"))?;
        // The pad on the same net, or its first.
        let net = parts[to].pads.iter().find(|p| p.1 == there.center);
        let mine = parts[n].pads.iter().find(|p| Some(p.0) == net.map(|n| n.0));
        let mine = mine.or(parts[n].pads.first()).context("no pads")?.1;
        parts[n].near = Some((mine, to, there.center));
    }
    for (n, item) in items.iter().enumerate() {
        if item.at.is_some_and(|at| at.open) {
            for pad in &prints[n].pads {
                let across = pad.size.width().max(pad.size.height()) / 2.0 + 0.8;
                let at = parts[n].placement.world(pad.center);
                keepouts.push(Rect::new(at.x, at.y, 0.0, 0.0).inset(across));
            }
            // Its own room is nowhere.
            parts[n].on = Rect::new(-1e6, -1e6, 0.0, 0.0);
        }
    }
    if let Some((hole, inset)) = &recipe.holes {
        holes(drawing, &mut parts, hole, *inset, edge)?;
    }
    Ok(parts)
}

/// A mounting hole in each corner, with its part on the sheet.
fn holes(
    drawing: &mut Drawing,
    parts: &mut Vec<Placing>,
    hole: &str,
    inset: f64,
    edge: Rect,
) -> Result<()> {
    let file = library_folder().join(format!("Mechanical/Mounting Hole {hole}.ecadpart"));
    let inside = edge.inset(-inset);
    let corners = [
        (inside.x, inside.y),
        (inside.max_x(), inside.y),
        (inside.x, inside.max_y()),
        (inside.max_x(), inside.max_y()),
    ];
    // Along the bottom of the sheet, left of the title block.
    for (n, (x, y)) in (1..).zip(corners) {
        let mut part = document::load_part(&file).context("the hole")?;
        part.id = uuid::Uuid::new_v4();
        ecad_core::primitive::Transform::move_by(
            &mut part,
            Pt::new(
                drawing.sheet_size.width() - 240.0 + f64::from(n) * 20.0,
                20.0,
            ),
        );
        let info = part.info.as_mut().context("details")?;
        info.index = Some(n);
        let info = info.clone();
        for shown in &mut part.items {
            if let Some(field) = shown.field {
                shown.text = info.text_for(field);
            }
        }
        let footprint = footprints::find(&library_folder(), &info.footprint).context("a hole")?;
        let placement = BoardPlacement {
            part: part.id,
            footprint: info.footprint.clone(),
            offset: Pt::new(x, y),
            ..BoardPlacement::default()
        };
        parts.push(Placing {
            reference: info.reference(),
            fixed: true,
            room: footprint.keep_out(),
            on: placement.world_rect(footprint.keep_out()),
            placement,
            pads: Vec::new(),
            near: None,
        });
        drawing.pages[0].parts.push(part);
    }
    Ok(())
}

/// Put a part where its recipe says.
fn put(placing: &mut Placing, at: At, footprint: &Footprint, edge: Rect) {
    let placement = &mut placing.placement;
    placement.rotation = f64::from(at.turns) * std::f64::consts::FRAC_PI_2;
    placement.offset = Pt::ORIGIN;
    if at.back {
        placement.side = Some(CopperLayer::Bottom);
    }
    let on = placement.world_rect(footprint.bounds());
    let along = |at: Along, low: f64, high: f64, edge: f64| match at {
        Along::Middle(at) => at - (low + high) / 2.0,
        Along::Low(out) => -out - low,
        Along::High(out) => edge + out - high,
    };
    let x = along(at.x, on.x, on.max_x(), edge.max_x());
    let y = along(at.y, on.y, on.max_y(), edge.max_y());
    placement.offset = Pt::new(x, y);
}

/// How far two rooms run into each other: nothing when they're apart.
fn into(a: Rect, b: Rect, gap: f64) -> f64 {
    let x = a.max_x().min(b.max_x()) - a.x.max(b.x) + gap;
    let y = a.max_y().min(b.max_y()) - a.y.max(b.y) + gap;
    if x > 1e-6 && y > 1e-6 {
        x.min(y)
    } else {
        0.0
    }
}

/// How far a room sticks out of the board, less the gap wanted.
fn outside(on: Rect, edge: Rect) -> f64 {
    let out = [
        edge.x - on.x,
        edge.y - on.y,
        on.max_x() - edge.max_x(),
        on.max_y() - edge.max_y(),
    ];
    out.into_iter().map(|out| (out + EDGE).max(0.0)).sum()
}

fn clashes(parts: &[Placing], edge: Rect, keepouts: &[Rect]) -> Vec<String> {
    let mut found = Vec::new();
    for (n, a) in parts.iter().enumerate() {
        for b in &parts[n + 1..] {
            if into(a.on, b.on, -1e-6) > 0.0 {
                found.push(format!("{} on {}", a.reference, b.reference));
            }
        }
        let off =
            outside(a.on, edge) > 1e-6 || keepouts.iter().any(|k| into(a.on, *k, -1e-6) > 0.0);
        if !a.fixed && off {
            found.push(format!("{} off", a.reference));
        }
    }
    found
}

struct Costs<'a> {
    weights: &'a [f64],
    edge: Rect,
    keepouts: &'a [Rect],
    gap: f64,
    /// The parts on each net.
    on_net: Vec<Vec<usize>>,
    /// The parts that want to be near each part.
    fans: Vec<Vec<usize>>,
}

impl Costs<'_> {
    /// What the board costs that part `n` has a hand in.
    fn of(&self, parts: &[Placing], n: usize, clash: f64) -> f64 {
        let part = &parts[n];
        let mut cost = 0.0;
        let mut seen = Vec::new();
        for &(net, _) in &part.pads {
            if self.weights[net] == 0.0 || seen.contains(&net) {
                continue;
            }
            seen.push(net);
            let mut on: Option<Rect> = None;
            for &m in &self.on_net[net] {
                for &(_, pad) in parts[m].pads.iter().filter(|p| p.0 == net) {
                    let at = parts[m].placement.world(pad);
                    let at = Rect::new(at.x, at.y, 0.0, 0.0);
                    on = Some(on.map_or(at, |on| on.union(at)));
                }
            }
            cost += on.map_or(0.0, |on| self.weights[net] * (on.w + on.h));
        }
        let near = |n: usize| match parts[n].near {
            Some((mine, to, there)) => {
                let mine = parts[n].placement.world(mine);
                3.0 * mine.distance(parts[to].placement.world(there))
            }
            None => 0.0,
        };
        cost += near(n) + self.fans[n].iter().map(|&n| near(n)).sum::<f64>();
        for (m, other) in parts.iter().enumerate() {
            if m != n {
                let into = into(part.on, other.on, self.gap);
                if into > 0.0 {
                    cost += clash * (into + 0.5);
                }
            }
        }
        for keepout in self.keepouts {
            let into = into(part.on, *keepout, self.gap);
            if into > 0.0 {
                cost += clash * (into + 0.5);
            }
        }
        cost + clash * 2.0 * outside(part.on, self.edge)
    }
}

fn anneal(
    parts: &mut [Placing],
    weights: &[f64],
    edge: Rect,
    keepouts: &[Rect],
    gap: f64,
    seed: u64,
) {
    let mut random = Random(seed);
    let loose: Vec<usize> = (0..parts.len()).filter(|&n| !parts[n].fixed).collect();
    if loose.is_empty() {
        return;
    }
    let mut costs = Costs {
        weights,
        edge,
        keepouts,
        gap,
        on_net: vec![Vec::new(); weights.len()],
        fans: vec![Vec::new(); parts.len()],
    };
    for (n, part) in parts.iter().enumerate() {
        for &(net, _) in &part.pads {
            if !costs.on_net[net].contains(&n) {
                costs.on_net[net].push(n);
            }
        }
        if let Some((_, to, _)) = part.near {
            costs.fans[to].push(n);
        }
    }
    for &n in &loose {
        let at = Pt::new(random.unit() * edge.w, random.unit() * edge.h);
        shift(&mut parts[n], at, 0);
    }
    let span = edge.w.max(edge.h);
    for step in 0..MOVES {
        let left = 1.0 - step as f64 / MOVES as f64;
        let heat = 12.0 * left * left * left + 0.02;
        let reach = span * left * left + 1.0;
        // Parts may pass through each other to begin with.
        let clash = 3.0 + 60.0 * (1.0 - left);
        let n = loose[random.below(loose.len() as u64) as usize];
        let other = loose[random.below(loose.len() as u64) as usize];
        if random.one_in(12) && other != n {
            // Two trade places.
            let (a, b) = (parts[n].on.center(), parts[other].on.center());
            let was = [n, other].map(|n| (parts[n].placement.clone(), parts[n].on));
            let before = costs.of(parts, n, clash) + costs.of(parts, other, clash);
            shift(&mut parts[n], b, 0);
            shift(&mut parts[other], a, 0);
            let after = costs.of(parts, n, clash) + costs.of(parts, other, clash);
            if !takes(&mut random, after - before, heat) {
                for (n, (placement, on)) in [n, other].into_iter().zip(was) {
                    (parts[n].placement, parts[n].on) = (placement, on);
                }
            }
            continue;
        }
        let was = (parts[n].placement.clone(), parts[n].on);
        let before = costs.of(parts, n, clash);
        let turns = if random.one_in(4) {
            1 + random.below(3)
        } else {
            0
        };
        let by = Pt::new(random.unit() - 0.5, random.unit() - 0.5) * reach;
        let at = was.1.center() + by;
        shift(&mut parts[n], at, turns);
        if !takes(&mut random, costs.of(parts, n, clash) - before, heat) {
            (parts[n].placement, parts[n].on) = was;
        }
    }
}

fn takes(random: &mut Random, worse: f64, heat: f64) -> bool {
    worse <= 0.0 || random.unit() < (-worse / heat).exp()
}

/// Move a part's middle to `at`, on the grid, and turn it.
fn shift(part: &mut Placing, at: Pt, turns: u64) {
    if turns > 0 {
        let quarter = std::f64::consts::FRAC_PI_2;
        let now = (part.placement.rotation / quarter).round() as u64;
        part.placement.rotation = ((now + turns) % 4) as f64 * quarter;
        part.on = part.placement.world_rect(part.room);
    }
    let by = at - part.on.center();
    part.placement.offset = (part.placement.offset + by).snapped(GRID);
    part.on = part.placement.world_rect(part.room);
}
