//! The lines, arcs, circles, polylines, ellipses and splines of a DXF, those
//! in blocks where the blocks are placed, as pieces of an edge by layer.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{PI, TAU};

use anyhow::{bail, Result};

use super::tags::Tag;
use crate::board_edge::{Bow, Corner, WITHIN};
use crate::edge_edit::circle;
use crate::edge_join::Piece;
use crate::geometry::Pt;

/// More pieces than this is no board's edge, and would take long to join.
const MOST_PIECES: usize = 30_000;
/// How many blocks deep a block may be.
const MOST_DEEP: usize = 16;

/// How many of each sort of thing were passed over, by what one and more of
/// it are called.
pub(super) type Skipped = BTreeMap<(String, String), usize>;

/// What was drawn, and what was passed over.
#[derive(Default)]
pub(super) struct Drawn {
    pub pieces: BTreeMap<String, Vec<Piece>>,
    /// How many of each sort of thing that isn't an edge there were.
    pub skipped: Skipped,
}

/// One thing in the file: its kind, its values, and what follows as its
/// part (a polyline's corners).
struct Entity<'a> {
    kind: &'a str,
    tags: &'a [Tag],
    vertices: Vec<&'a [Tag]>,
}

impl Entity<'_> {
    fn text(&self, code: i32) -> Option<&str> {
        let tag = self.tags.iter().find(|t| t.code == code)?;
        Some(tag.text.as_str())
    }

    fn number(&self, code: i32) -> Option<f64> {
        number(self.tags, code)
    }

    fn whole(&self, code: i32) -> i64 {
        self.number(code).map_or(0, |v| v as i64)
    }

    /// The point at `code` and the one ten on.
    fn point(&self, code: i32) -> Option<Pt> {
        point(self.tags, code)
    }

    /// Every number given for `code`.
    fn all(&self, code: i32) -> Vec<f64> {
        let given = self.tags.iter().filter(|t| t.code == code);
        given.filter_map(Tag::number).collect()
    }
}

fn number(tags: &[Tag], code: i32) -> Option<f64> {
    tags.iter().find(|t| t.code == code)?.number()
}

fn point(tags: &[Tag], code: i32) -> Option<Pt> {
    Some(Pt::new(number(tags, code)?, number(tags, code + 10)?))
}

/// A block: where its own middle is, and what's in it.
struct Block<'a> {
    base: Pt,
    entities: Vec<Entity<'a>>,
}

/// Where a block's insides go: `x` and `y` are where its axes go.
#[derive(Copy, Clone)]
struct Place {
    x: Pt,
    y: Pt,
    at: Pt,
}

impl Place {
    const HERE: Self = Self {
        x: Pt { x: 1.0, y: 0.0 },
        y: Pt { x: 0.0, y: 1.0 },
        at: Pt { x: 0.0, y: 0.0 },
    };
    /// Seen from behind, as what's drawn on the far side of its plane is.
    const MIRRORED: Self = Self {
        x: Pt { x: -1.0, y: 0.0 },
        ..Self::HERE
    };

    fn turn(&self, v: Pt) -> Pt {
        self.x * v.x + self.y * v.y
    }

    fn put(&self, p: Pt) -> Pt {
        self.turn(p) + self.at
    }

    /// `inner`, then this.
    fn of(&self, inner: &Self) -> Self {
        Self {
            x: self.turn(inner.x),
            y: self.turn(inner.y),
            at: self.put(inner.at),
        }
    }

    /// The most it stretches anything, near enough.
    fn scale(&self) -> f64 {
        self.x.length().max(self.y.length())
    }

    /// Whether arcs stay arcs: it stretches both ways alike.
    fn keeps_arcs(&self) -> bool {
        let size = self.scale();
        (self.x.length() - self.y.length()).abs() <= 1e-9 * size
            && self.x.dot(self.y).abs() <= 1e-9 * size * size
    }

    fn mirrors(&self) -> bool {
        self.x.x * self.y.y - self.x.y * self.y.x < 0.0
    }
}

struct Reader<'a> {
    blocks: HashMap<&'a str, Block<'a>>,
    /// Layers turned off or frozen.
    hidden: HashSet<&'a str>,
    /// Millimetres for each of the drawing's units.
    mm: f64,
    drawn: Drawn,
    count: usize,
}

/// What's drawn in the file `tags`, its curves that aren't arcs in straight
/// sides near enough when a unit is `mm` millimetres.
pub(super) fn read(tags: &[Tag], mm: f64) -> Result<Drawn> {
    let mut reader = Reader {
        blocks: HashMap::new(),
        hidden: HashSet::new(),
        mm,
        drawn: Drawn::default(),
        count: 0,
    };
    for entity in entities(section(tags, "TABLES")) {
        let off = entity.number(62).is_some_and(|colour| colour < 0.0);
        if entity.kind == "LAYER" && (off || entity.whole(70) & 1 != 0) {
            let name = entity.tags.iter().find(|t| t.code == 2);
            reader.hidden.extend(name.map(|t| t.text.as_str()));
        }
    }
    let mut open: Option<(&str, Block)> = None;
    for entity in entities(section(tags, "BLOCKS")) {
        match entity.kind {
            "BLOCK" => {
                let name = entity.tags.iter().find(|t| t.code == 2);
                open = name.map(|name| {
                    let block = Block {
                        base: entity.point(10).unwrap_or(Pt::ORIGIN),
                        entities: Vec::new(),
                    };
                    (name.text.as_str(), block)
                });
            }
            "ENDBLK" => reader.blocks.extend(open.take()),
            _ => {
                if let Some((_, block)) = &mut open {
                    block.entities.push(entity);
                }
            }
        }
    }
    let blocks = std::mem::take(&mut reader.blocks);
    for entity in entities(section(tags, "ENTITIES")) {
        // What's on a printed sheet isn't the thing itself.
        if entity.whole(67) != 1 {
            reader.add(&blocks, &entity, Place::HERE, None, 0)?;
        }
    }
    Ok(reader.drawn)
}

/// The tags of the section `name`.
fn section<'a>(tags: &'a [Tag], name: &str) -> &'a [Tag] {
    let start = tags.windows(2).position(|w| {
        (w[0].code, w[0].text.as_str()) == (0, "SECTION")
            && (w[1].code, w[1].text.as_str()) == (2, name)
    });
    let Some(start) = start else {
        return &[];
    };
    let rest = &tags[start + 2..];
    let end = rest.iter().position(|t| t.code == 0 && t.text == "ENDSEC");
    &rest[..end.unwrap_or(rest.len())]
}

/// The things in `tags`, each starting with a code 0.
fn entities(tags: &[Tag]) -> Vec<Entity<'_>> {
    let starts: Vec<usize> = (0..tags.len()).filter(|&i| tags[i].code == 0).collect();
    let mut out: Vec<Entity> = Vec::new();
    let mut in_polyline = false;
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(tags.len());
        let (kind, tags) = (tags[start].text.as_str(), &tags[start + 1..end]);
        match kind {
            "VERTEX" if in_polyline => {
                if let Some(line) = out.last_mut() {
                    line.vertices.push(tags);
                }
            }
            "SEQEND" => in_polyline = false,
            _ => {
                in_polyline = kind == "POLYLINE";
                out.push(Entity {
                    kind,
                    tags,
                    vertices: Vec::new(),
                });
            }
        }
    }
    out
}

/// What one thing of `kind`, and more, are called when they're left out;
/// `None` for what isn't worth a word.
fn called(kind: &str) -> Option<(String, String)> {
    let (one, many) = match kind {
        "VIEWPORT" | "ATTDEF" | "ATTRIB" => return None,
        "TEXT" | "MTEXT" => ("text", "texts"),
        "DIMENSION" | "LEADER" | "MULTILEADER" | "MLEADER" | "TOLERANCE" => {
            ("dimension", "dimensions")
        }
        "HATCH" => ("hatched area", "hatched areas"),
        "POINT" => ("point", "points"),
        "XLINE" | "RAY" => ("construction line", "construction lines"),
        "IMAGE" | "WIPEOUT" | "OLE2FRAME" => ("picture", "pictures"),
        "3DFACE" | "3DSOLID" | "BODY" | "REGION" | "SOLID" | "SURFACE" | "MESH" => {
            ("solid", "solids")
        }
        other => {
            let name = other.to_lowercase();
            return Some((format!("{name} thing"), format!("{name} things")));
        }
    };
    Some((one.into(), many.into()))
}

impl<'a> Reader<'a> {
    /// Count one more thing left out: what `one` and `many` are called.
    fn skip(&mut self, one: &str, many: &str) {
        let name = (one.to_string(), many.to_string());
        *self.drawn.skipped.entry(name).or_default() += 1;
    }

    /// Add `entity`, in a block put at `place` on `layer` if it's in one.
    fn add(
        &mut self,
        blocks: &HashMap<&'a str, Block<'a>>,
        entity: &Entity<'a>,
        place: Place,
        layer: Option<&str>,
        deep: usize,
    ) -> Result<()> {
        if entity.whole(60) == 1 {
            return Ok(());
        }
        // What's on layer 0 in a block is on the layer the block's put on.
        let own = entity.text(8).unwrap_or("0");
        let layer = layer.filter(|_| own == "0").unwrap_or(own).to_string();
        if self.hidden.contains(layer.as_str()) {
            self.skip("thing on a hidden layer", "things on hidden layers");
            return Ok(());
        }
        // These are drawn in a plane of their own; the rest in the drawing's.
        let flat = matches!(entity.kind, "LINE" | "ELLIPSE" | "SPLINE");
        let up = entity.number(230).unwrap_or(1.0);
        let place = match up {
            _ if flat => place,
            up if up > 0.9999 => place,
            up if up < -0.9999 => place.of(&Place::MIRRORED),
            _ => {
                self.skip("tilted thing", "tilted things");
                return Ok(());
            }
        };
        let within = WITHIN / (self.mm * place.scale()).max(1e-12);
        let piece = match entity.kind {
            "LINE" => entity
                .point(10)
                .zip(entity.point(11))
                .map(|(a, b)| Piece::Open(vec![Corner::sharp(a), Corner::sharp(b)])),
            "CIRCLE" => round(entity, 0.0, TAU),
            "ARC" => {
                let angle = |code| entity.number(code).unwrap_or(0.0).to_radians();
                round(entity, angle(50), angle(51))
            }
            "ELLIPSE" => ellipse(entity, up < 0.0, within),
            "LWPOLYLINE" => {
                let starts = (0..entity.tags.len()).filter(|&i| entity.tags[i].code == 10);
                let starts: Vec<usize> = starts.collect();
                let ends = starts.iter().skip(1).copied().chain([entity.tags.len()]);
                let corners = starts.iter().zip(ends).map(|(&a, b)| &entity.tags[a..b]);
                polyline(corners, entity.whole(70) & 1 != 0)
            }
            // A mesh of corners is a POLYLINE too.
            "POLYLINE" if entity.whole(70) & (16 | 64) == 0 => {
                // Not the corners that only steer a curve.
                let drawn = entity.vertices.iter().copied();
                let drawn = drawn.filter(|v| number(v, 70).is_none_or(|f| f as i64 & 16 == 0));
                polyline(drawn, entity.whole(70) & 1 != 0)
            }
            "SPLINE" => {
                let line = spline(entity, within);
                if line.is_none() {
                    self.skip(
                        "spline with no control points",
                        "splines with no control points",
                    );
                    return Ok(());
                }
                line
            }
            "INSERT" => return self.insert(blocks, entity, place, &layer, deep),
            other => {
                if let Some((one, many)) = called(other) {
                    self.skip(&one, &many);
                }
                return Ok(());
            }
        };
        if let Some(piece) = piece.and_then(|piece| put(piece, &place, within)) {
            self.count += 1;
            if self.count > MOST_PIECES {
                bail!("There's too much in it to be a board's edge: export only that");
            }
            self.drawn.pieces.entry(layer).or_default().push(piece);
        }
        Ok(())
    }

    /// Add what's in the block `entity` places, once for each row and column.
    fn insert(
        &mut self,
        blocks: &HashMap<&'a str, Block<'a>>,
        entity: &Entity<'a>,
        place: Place,
        layer: &str,
        deep: usize,
    ) -> Result<()> {
        let Some(block) = entity.text(2).and_then(|name| blocks.get(name)) else {
            self.skip(
                "block that isn't in the file",
                "blocks that aren't in the file",
            );
            return Ok(());
        };
        if deep >= MOST_DEEP {
            bail!("A block in it holds itself");
        }
        let angle = entity.number(50).unwrap_or(0.0).to_radians();
        let (wide, high) = (
            entity.number(41).unwrap_or(1.0),
            entity.number(42).unwrap_or(1.0),
        );
        let to = |v: Pt| v.rotated(angle, Pt::ORIGIN);
        let times = |code| entity.whole(code).clamp(1, MOST_PIECES as i64);
        let (columns, rows) = (times(70), times(71));
        if columns * rows > MOST_PIECES as i64 {
            bail!("There's too much in it to be a board's edge: export only that");
        }
        let apart = Pt::new(
            entity.number(44).unwrap_or(0.0),
            entity.number(45).unwrap_or(0.0),
        );
        for row in 0..rows {
            for column in 0..columns {
                let step = Pt::new(column as f64 * apart.x, row as f64 * apart.y);
                let base = Pt::new(block.base.x * wide, block.base.y * high);
                let at = entity.point(10).unwrap_or(Pt::ORIGIN) + to(step - base);
                let inner = Place {
                    x: to(Pt::new(wide, 0.0)),
                    y: to(Pt::new(0.0, high)),
                    at,
                };
                for part in &block.entities {
                    self.add(blocks, part, place.of(&inner), Some(layer), deep + 1)?;
                }
            }
        }
        Ok(())
    }
}

/// `piece` put at `place`; `None` if it's no length.
fn put(piece: Piece, place: &Place, within: f64) -> Option<Piece> {
    let (run, closed) = match piece {
        Piece::Open(run) => (run, false),
        Piece::Closed(ring) => (ring, true),
    };
    let sign = if place.mirrors() { -1.0 } else { 1.0 };
    let out: Vec<Corner> = if place.keeps_arcs() {
        let moved = run.iter().map(|c| Corner {
            at: place.put(c.at),
            bend: c.bend * sign,
        });
        moved.collect()
    } else {
        // An arc stretched one way is no arc.
        let mut points = Vec::new();
        for (i, corner) in run.iter().enumerate() {
            points.push(corner.at);
            let next = match run.get(i + 1) {
                Some(next) => next.at,
                None if closed => run[0].at,
                None => continue,
            };
            if let Some(arc) = Bow::of(*corner, next) {
                let steps = steps(arc.radius, arc.sweep, within);
                points.extend((1..steps).map(|k| arc.at(k as f64 / steps as f64)));
            }
        }
        let placed = points.into_iter().map(|p| Corner::sharp(place.put(p)));
        placed.collect()
    };
    let long = out.iter().any(|c| c.at.distance(out[0].at) > 1e-9);
    long.then_some(match closed {
        true => Piece::Closed(out),
        false => Piece::Open(out),
    })
}

/// How many straight sides keep an arc within `within`.
fn steps(radius: f64, sweep: f64, within: f64) -> usize {
    let step = 2.0 * (1.0 - (within / radius).min(1.0)).acos();
    (sweep.abs() / step).ceil().clamp(1.0, 5000.0) as usize
}

/// The arc of `entity`'s circle from the angle `from` round to `to`.
fn round(entity: &Entity, from: f64, to: f64) -> Option<Piece> {
    let (centre, radius) = (entity.point(10)?, entity.number(40)?);
    (radius > 0.0).then(|| arc(centre, radius, from, to))
}

fn arc(centre: Pt, radius: f64, from: f64, to: f64) -> Piece {
    let sweep = (to - from).rem_euclid(TAU);
    if sweep < 1e-9 || TAU - sweep < 1e-9 {
        return Piece::Closed(circle(centre, radius));
    }
    // More than half a turn is two, as a bend of nearly a whole one is
    // beyond measure.
    let parts = if sweep > PI { 2 } else { 1 };
    let bend = (sweep / parts as f64 / 4.0).tan();
    let corner = |k: usize| Corner {
        at: centre + Pt::polar(radius, from + sweep * k as f64 / parts as f64),
        bend: if k < parts { bend } else { 0.0 },
    };
    Piece::Open((0..=parts).map(corner).collect())
}

fn ellipse(entity: &Entity, from_behind: bool, within: f64) -> Option<Piece> {
    let (centre, major) = (entity.point(10)?, entity.point(11)?);
    let ratio = entity.number(40)?;
    let (from, to) = (
        entity.number(41).unwrap_or(0.0),
        entity.number(42).unwrap_or(TAU),
    );
    let long = major.length();
    if long <= 0.0 || ratio <= 0.0 {
        return None;
    }
    let side = if from_behind { -ratio } else { ratio };
    let minor = Pt::new(-major.y, major.x) * side;
    if (ratio - 1.0).abs() < 1e-6 && !from_behind {
        return Some(arc(centre, long, major.angle() + from, major.angle() + to));
    }
    let mut sweep = (to - from).rem_euclid(TAU);
    let whole = sweep < 1e-9 || TAU - sweep < 1e-9;
    if whole {
        sweep = TAU;
    }
    let steps = steps(long.max(minor.length()), sweep, within).max(8);
    let at = |k: usize| {
        let t = from + sweep * k as f64 / steps as f64;
        Corner::sharp(centre + major * t.cos() + minor * t.sin())
    };
    Some(match whole {
        true => Piece::Closed((0..steps).map(at).collect()),
        false => Piece::Open((0..=steps).map(at).collect()),
    })
}

/// A polyline through `corners`, each with its bend (code 42).
fn polyline<'a>(corners: impl Iterator<Item = &'a [Tag]>, closed: bool) -> Option<Piece> {
    let mut run: Vec<Corner> = Vec::new();
    for tags in corners {
        let corner = Corner {
            at: point(tags, 10)?,
            bend: number(tags, 42).unwrap_or(0.0),
        };
        match run.last_mut() {
            // The same place again: only its bend counts.
            Some(last) if last.at.distance(corner.at) < 1e-9 => *last = corner,
            _ => run.push(corner),
        }
    }
    if closed && run.len() > 1 && run[0].at.distance(run[run.len() - 1].at) < 1e-9 {
        run.pop();
    }
    (run.len() >= 2).then_some(match closed {
        true => Piece::Closed(run),
        false => Piece::Open(run),
    })
}

/// A spline by its control points, in straight sides within `within`.
fn spline(entity: &Entity, within: f64) -> Option<Piece> {
    let degree = usize::try_from(entity.whole(71)).ok()?.clamp(1, 10);
    let knots = entity.all(40);
    let (xs, ys) = (entity.all(10), entity.all(20));
    let n = xs.len().min(ys.len());
    if n <= degree || knots.len() < n + degree + 1 {
        return None;
    }
    let weights = entity.all(41);
    let weight = |i: usize| weights.get(i).copied().filter(|w| *w > 0.0).unwrap_or(1.0);
    let control: Vec<[f64; 3]> = (0..n)
        .map(|i| [xs[i] * weight(i), ys[i] * weight(i), weight(i)])
        .collect();
    let at = |t: f64, span: usize| -> Pt {
        // De Boor's: the control points of this span, narrowed to one.
        let mut d: Vec<[f64; 3]> = (0..=degree).map(|j| control[j + span - degree]).collect();
        for r in 1..=degree {
            for j in (r..=degree).rev() {
                let low = knots[j + span - degree];
                let wide = knots[j + 1 + span - r] - low;
                let a = if wide > 0.0 { (t - low) / wide } else { 0.0 };
                d[j] = std::array::from_fn(|i| d[j - 1][i] * (1.0 - a) + d[j][i] * a);
            }
        }
        let [x, y, w] = d[degree];
        Pt::new(x / w, y / w)
    };
    let mut out: Vec<Pt> = Vec::new();
    for span in degree..n {
        let (from, to) = (knots[span], knots[span + 1]);
        if to <= from {
            continue;
        }
        if out.is_empty() {
            out.push(at(from, span));
        }
        // A few to begin with, so a curve that swings back is seen to.
        let parts = degree * 2;
        for k in 0..parts {
            let t = |k: usize| from + (to - from) * k as f64 / parts as f64;
            let begin = (t(k), *out.last()?);
            let end = (t(k + 1), at(t(k + 1), span));
            halve(&|t| at(t, span), begin, end, within, 12, &mut out);
        }
    }
    let run: Vec<Corner> = out.into_iter().map(Corner::sharp).collect();
    (run.len() >= 2).then_some(Piece::Open(run))
}

/// Add the curve `at` from `a` to `b`, in sides within `within` of it.
fn halve(
    at: &dyn Fn(f64) -> Pt,
    a: (f64, Pt),
    b: (f64, Pt),
    within: f64,
    deep: usize,
    out: &mut Vec<Pt>,
) {
    let t = (a.0 + b.0) / 2.0;
    let middle = at(t);
    let off = crate::geometry::Geometry::distance_to_segment(middle, a.1, b.1);
    // The middle is where it's furthest out, or nearly: half leaves room.
    if deep == 0 || off <= within / 2.0 {
        out.push(b.1);
        return;
    }
    halve(at, a, (t, middle), within, deep - 1, out);
    halve(at, (t, middle), b, within, deep - 1, out);
}
