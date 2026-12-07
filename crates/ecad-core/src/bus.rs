//! Buses: a thick line on the schematic carrying a set of nets, named by
//! its text. `D[0..7]` carries D0 to D7, `A[3..0]` A3 down to A0, and a
//! list (`SDA, SCL` or `MOSI MISO SCK`) carries those names; a group,
//! `I2C{SDA, SCL}`, carries the names in its braces, and they mix
//! (`D[0..3], WR, RD`).
//!
//! A bus joins nothing itself. Its members leave it on **entries**: wires
//! with an end on the bus, each named for its member by a net label, so
//! the member joins every other wire and pin of that name as usual. An
//! entry whose net isn't on the bus, or that has no name, is a mistake
//! Design Check points out.

use std::collections::HashMap;

use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist};
use crate::primitive::{approx_text_size, NET_LABEL_FONT_SIZE};

/// How thick a bus is drawn, millimetres.
pub const WIDTH: f64 = 1.5;
/// The most members a range gives, so a typo can't make millions.
const MOST: usize = 1024;

/// The nets bus `spec` carries, in order, each once.
pub fn members(spec: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: String| {
        if !name.is_empty() && !out.contains(&name) && out.len() < MOST {
            out.push(name);
        }
    };
    for word in words(spec) {
        match range(&word) {
            Some(names) => names.into_iter().for_each(&mut add),
            None => add(word),
        }
    }
    out
}

/// The words of `spec`: split at commas and spaces outside brackets, a
/// group's braces opened.
fn words(spec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut depth = 0usize;
    for c in spec.chars() {
        match c {
            '[' => {
                depth += 1;
                word.push(c);
            }
            ']' => {
                depth = depth.saturating_sub(1);
                word.push(c);
            }
            // A group: its name goes, its members are words of their own.
            '{' => word.clear(),
            '}' | ',' | ' ' | '\t' | ';' if depth == 0 => {
                words.push(std::mem::take(&mut word));
            }
            _ => word.push(c),
        }
    }
    words.push(word);
    words
        .into_iter()
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// `NAME[a..b]` (or `NAME[a:b]`) as its names, `None` if it isn't a range.
fn range(word: &str) -> Option<Vec<String>> {
    let open = word.find('[')?;
    let inside = word[open + 1..].strip_suffix(']')?;
    let (a, b) = inside.split_once("..").or_else(|| inside.split_once(':'))?;
    let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    let name = &word[..open];
    let count = (a - b).unsigned_abs() as usize + 1;
    let step = if b >= a { 1 } else { -1 };
    Some(
        (0..count.min(MOST))
            .map(|i| format!("{name}{}", a + step * i as i64))
            .collect(),
    )
}

/// Where a bus's name is written: the middle of its text, beside the start
/// of its first piece (above a level one, right of an upright one).
pub fn name_centre(points: &[Pt], name: &str) -> Pt {
    let start = points.first().copied().unwrap_or(Pt::ORIGIN);
    let next = points.get(1).copied().unwrap_or(start + Pt::new(1.0, 0.0));
    let size = approx_text_size(name, NET_LABEL_FONT_SIZE);
    let gap = WIDTH / 2.0 + 1.0;
    let upright = (next.x - start.x).abs() < (next.y - start.y).abs();
    let along = if upright {
        let down = if next.y < start.y { -1.0 } else { 1.0 };
        Pt::new(gap + size.0 / 2.0, down * (size.1 / 2.0 + gap))
    } else {
        let right = if next.x < start.x { -1.0 } else { 1.0 };
        Pt::new(right * (size.0 / 2.0 + gap), gap + size.1 / 2.0)
    };
    start + along
}

/// The box bus `name` is written in.
pub fn name_box(points: &[Pt], name: &str) -> Rect {
    let c = name_centre(points, name);
    let size = approx_text_size(name, NET_LABEL_FONT_SIZE);
    Rect::from_corners(
        c - Pt::new(size.0 / 2.0, size.1 / 2.0),
        c + Pt::new(size.0 / 2.0, size.1 / 2.0),
    )
}

/// A member leaving a bus.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The wire it leaves on, and where that meets the bus.
    pub wire: Uuid,
    pub at: Pt,
    /// The net it carries, if named.
    pub net: Option<String>,
}

/// A bus on a page and what leaves it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bus {
    /// The part it is.
    pub part: Uuid,
    pub page: usize,
    pub name: String,
    pub points: Vec<Pt>,
    pub members: Vec<String>,
    pub entries: Vec<Entry>,
}

impl Bus {
    /// Whether `net` is one of its members.
    pub fn carries(&self, net: &str) -> bool {
        self.members.iter().any(|m| m == net)
    }

    /// Its members that leave it somewhere on this sheet.
    pub fn used(&self) -> Vec<&str> {
        self.members
            .iter()
            .filter(|m| self.entries.iter().any(|e| e.net.as_deref() == Some(m)))
            .map(String::as_str)
            .collect()
    }
}

/// Every bus in `drawing`, with its entries (`netlist` is the drawing's).
pub fn buses(drawing: &Drawing, netlist: &Netlist) -> Vec<Bus> {
    let mut out = Vec::new();
    for (page_index, page) in drawing.pages.iter().enumerate() {
        let wires: Vec<(Uuid, usize, &[Pt])> = page
            .parts
            .iter()
            .flat_map(|part| {
                part.items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.kind == PrimitiveKind::Wire && item.points.len() >= 2)
                    .map(move |(i, item)| (part.id, i, item.points.as_slice()))
            })
            .collect();
        for part in &page.parts {
            for item in &part.items {
                if item.kind != PrimitiveKind::Bus || item.points.len() < 2 {
                    continue;
                }
                let mut entries = Vec::new();
                for &(wire, index, path) in &wires {
                    let ends = [path[0], path[path.len() - 1]];
                    for at in ends {
                        if Netlist::is_on(at, &item.points) {
                            let net = netlist
                                .net_of
                                .get(&ItemRef {
                                    part: wire,
                                    item: index,
                                })
                                .map(|&n| &netlist.nets[n])
                                .filter(|net| net.is_named)
                                .map(|net| net.name.clone());
                            entries.push(Entry { wire, at, net });
                        }
                    }
                }
                out.push(Bus {
                    part: part.id,
                    page: page_index,
                    name: item.text.trim().to_string(),
                    points: item.points.clone(),
                    members: members(&item.text),
                    entries,
                });
            }
        }
    }
    out
}

/// The buses on each page, as paths, for wiring to treat as somewhere a
/// wire can end.
pub fn paths_by_page(drawing: &Drawing) -> HashMap<usize, Vec<Vec<Pt>>> {
    let mut out: HashMap<usize, Vec<Vec<Pt>>> = HashMap::new();
    for (p, page) in drawing.pages.iter().enumerate() {
        for part in &page.parts {
            for item in &part.items {
                if item.kind == PrimitiveKind::Bus && item.points.len() >= 2 {
                    out.entry(p).or_default().push(item.points.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Part, Primitive};

    #[test]
    fn a_range_counts_either_way() {
        assert_eq!(members("D[0..3]"), ["D0", "D1", "D2", "D3"]);
        assert_eq!(members("A[2:0]"), ["A2", "A1", "A0"]);
    }

    #[test]
    fn lists_groups_and_ranges_mix() {
        assert_eq!(members("SDA, SCL"), ["SDA", "SCL"]);
        assert_eq!(members("MOSI MISO  SCK"), ["MOSI", "MISO", "SCK"]);
        assert_eq!(members("I2C{SDA, SCL}"), ["SDA", "SCL"]);
        assert_eq!(members("D[0..1], WR; RD, WR"), ["D0", "D1", "WR", "RD"]);
        assert!(members("  ").is_empty());
    }

    #[test]
    fn a_word_that_only_looks_like_a_range_is_a_name() {
        assert_eq!(members("X[a..b]"), ["X[a..b]"]);
        assert_eq!(members("BIG[0..99999999]").len(), MOST);
    }

    fn wire(points: &[(f64, f64)]) -> Part {
        let points = points.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        Part::new(vec![Primitive::new(PrimitiveKind::Wire, points)], None)
    }

    fn label(name: &str, x: f64, y: f64) -> Part {
        let mut item = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(x, y)]);
        item.text = name.into();
        Part::new(vec![item], None)
    }

    #[test]
    fn entries_are_the_wires_ending_on_the_bus_with_their_nets() {
        let mut bus = Primitive::new(
            PrimitiveKind::Bus,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)],
        );
        bus.text = "D[0..1]".into();
        let mut drawing = Drawing::new_drawing();
        drawing.pages[0].parts = vec![
            Part::new(vec![bus], None),
            wire(&[(10.0, 0.0), (10.0, 10.0)]),
            label("D0", 10.0, 10.0),
            wire(&[(20.0, 10.0), (20.0, 0.0)]),
            // Not on the bus.
            wire(&[(30.0, 5.0), (30.0, 10.0)]),
        ];
        let netlist = Netlist::new(&drawing);
        let found = buses(&drawing, &netlist);
        assert_eq!(found.len(), 1);
        let bus = &found[0];
        assert_eq!(bus.members, ["D0", "D1"]);
        assert_eq!(bus.entries.len(), 2);
        assert_eq!(bus.entries[0].net.as_deref(), Some("D0"));
        assert_eq!(bus.entries[1].net, None);
        assert_eq!(bus.used(), ["D0"]);
        assert!(bus.carries("D1") && !bus.carries("D2"));
    }

    #[test]
    fn the_name_sits_beside_the_start() {
        let level = [Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)];
        let c = name_centre(&level, "D[0..7]");
        assert!(c.x > 0.0 && c.y > 0.0, "{c:?}");
        let upright = [Pt::new(0.0, 0.0), Pt::new(0.0, -50.0)];
        let c = name_centre(&upright, "D[0..7]");
        assert!(c.x > 0.0 && c.y < 0.0, "{c:?}");
        assert!(!name_box(&level, "D[0..7]").contains(Pt::new(25.0, 0.0)));
    }
}
