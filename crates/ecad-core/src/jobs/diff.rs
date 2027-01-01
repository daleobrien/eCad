//! Visual diff (S8): what changed between two versions of a drawing.
//!
//! Parts are matched by id (kept across saves), and each is added,
//! removed, or changed: its reference, value, name, footprint or fields,
//! moved on the sheet or to another sheet, or redrawn. Nets are matched by
//! name where both are named, else by the pins they share most; each is
//! added, removed, renamed, or has pins joining or leaving it (pins are
//! named by part reference and pin number, "R1.2"). A drawing at a git
//! commit is read with [`read_at_commit`], and [`versions`] lists the
//! commits that changed a file.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};
use uuid::Uuid;

use crate::model::{Drawing, Part, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist};
use crate::primitive::{Extent, Transform};

/// How something differs.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    Changed,
}

/// A part added, removed or changed.
#[derive(Clone, Debug, PartialEq)]
pub struct PartDiff {
    pub id: Uuid,
    pub kind: Kind,
    /// The page it's on: in the newer drawing, or the older if removed.
    pub page: usize,
    /// "R1", or "U2 B" for a unit of a multi-unit part.
    pub label: String,
    /// For a change: what changed ("value 10k → 4k7", "moved").
    pub what: Vec<String>,
}

/// A net added, removed or changed.
#[derive(Clone, Debug, PartialEq)]
pub struct NetDiff {
    pub kind: Kind,
    /// Its name in the newer drawing (the older if removed).
    pub name: String,
    /// Its name before, when renamed.
    pub was: Option<String>,
    /// Pins now on it that weren't, and pins that were and aren't.
    pub joined: Vec<String>,
    pub left: Vec<String>,
    /// For a net still there, its wires and labels, to mark.
    pub items: Vec<ItemRef>,
    /// The page it's mostly on (in the newer drawing, the older if
    /// removed).
    pub page: Option<usize>,
}

/// Everything that differs, parts by page then reference, nets by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub parts: Vec<PartDiff>,
    pub nets: Vec<NetDiff>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.nets.is_empty()
    }

    /// "3 parts and 2 nets changed", or "No changes".
    pub fn summary(&self) -> String {
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        match (self.parts.len(), self.nets.len()) {
            (0, 0) => "No changes".into(),
            (p, 0) => format!("{} changed", count(p, "part", "parts")),
            (0, n) => format!("{} changed", count(n, "net", "nets")),
            (p, n) => format!(
                "{} and {} changed",
                count(p, "part", "parts"),
                count(n, "net", "nets")
            ),
        }
    }
}

impl PartDiff {
    /// "R3 added", "R2 removed", "R1: value 10k → 4k7, moved".
    pub fn text(&self) -> String {
        match self.kind {
            Kind::Added => format!("{} added", self.label),
            Kind::Removed => format!("{} removed", self.label),
            Kind::Changed => format!("{}: {}", self.label, self.what.join(", ")),
        }
    }
}

impl NetDiff {
    /// "VCC added (R1.1, C1.1)", "N$3: R4.1 joined; C2.2 left",
    /// "GND renamed from AGND".
    pub fn text(&self) -> String {
        match self.kind {
            Kind::Added => format!("{} added ({})", self.name, self.joined.join(", ")),
            Kind::Removed => format!("{} removed ({})", self.name, self.left.join(", ")),
            Kind::Changed => {
                let mut parts = Vec::new();
                if let Some(was) = &self.was {
                    parts.push(format!("renamed from {was}"));
                }
                if !self.joined.is_empty() {
                    parts.push(format!("{} joined", self.joined.join(", ")));
                }
                if !self.left.is_empty() {
                    parts.push(format!("{} left", self.left.join(", ")));
                }
                format!("{}: {}", self.name, parts.join("; "))
            }
        }
    }
}

/// What differs from `old` to `new`.
pub fn compare(old: &Drawing, new: &Drawing) -> Diff {
    let mut diff = Diff {
        parts: compare_parts(old, new),
        nets: compare_nets(old, new),
    };
    diff.parts.sort_by(|a, b| {
        a.page
            .cmp(&b.page)
            .then_with(|| natural(&a.label).cmp(&natural(&b.label)))
    });
    diff.nets.sort_by_key(|n| natural(&n.name));
    diff
}

/// A key sorting "R2" before "R10".
fn natural(text: &str) -> (String, u64, String) {
    let split = text
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(text.len());
    let digits: String = text[split..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    (
        text[..split].to_string(),
        digits.parse().unwrap_or(0),
        text[split + digits.len()..].to_string(),
    )
}

/// Every part with its page, by id.
fn parts_by_id(drawing: &Drawing) -> HashMap<Uuid, (usize, &Part)> {
    let mut out = HashMap::new();
    for (index, page) in drawing.pages.iter().enumerate() {
        for part in &page.parts {
            out.insert(part.id, (index, part));
        }
    }
    out
}

/// "R1", "U2 B", or the part's name for a drawing with no reference.
fn label(part: &Part) -> String {
    let Some(info) = part.info.as_ref() else {
        return "Drawing".into();
    };
    match part.unit.as_ref().filter(|u| u.count > 1) {
        Some(unit) => format!("{} {}", info.reference(), unit.label()),
        None => info.reference(),
    }
}

fn compare_parts(old: &Drawing, new: &Drawing) -> Vec<PartDiff> {
    let before = parts_by_id(old);
    let after = parts_by_id(new);
    let mut out = Vec::new();
    for (id, &(page, part)) in &after {
        // Bare drawing (lines, text) isn't listed.
        if part.info.is_none() {
            continue;
        }
        match before.get(id) {
            None => out.push(PartDiff {
                id: *id,
                kind: Kind::Added,
                page,
                label: label(part),
                what: Vec::new(),
            }),
            Some(&(was_page, was)) => {
                let what = part_changes(was, part, was_page, page, old, new);
                if !what.is_empty() {
                    out.push(PartDiff {
                        id: *id,
                        kind: Kind::Changed,
                        page,
                        label: label(part),
                        what,
                    });
                }
            }
        }
    }
    for (id, &(page, part)) in &before {
        if part.info.is_some() && !after.contains_key(id) {
            out.push(PartDiff {
                id: *id,
                kind: Kind::Removed,
                page,
                label: label(part),
                what: Vec::new(),
            });
        }
    }
    out
}

/// What changed in a part, in words.
fn part_changes(
    was: &Part,
    now: &Part,
    was_page: usize,
    page: usize,
    old: &Drawing,
    new: &Drawing,
) -> Vec<String> {
    let mut what = Vec::new();
    if let (Some(a), Some(b)) = (was.info.as_ref(), now.info.as_ref()) {
        let mut field = |name: &str, a: &str, b: &str| {
            if a != b {
                let shown = |s: &str| {
                    if s.is_empty() {
                        "none".to_string()
                    } else {
                        s.to_string()
                    }
                };
                what.push(format!("{name} {} → {}", shown(a), shown(b)));
            }
        };
        field("reference", &a.reference(), &b.reference());
        field("value", &a.value, &b.value);
        field("part", &a.name, &b.name);
        field("footprint", &a.footprint, &b.footprint);
        if a.fields != b.fields
            || a.manufacturer != b.manufacturer
            || a.description != b.description
            || a.datasheet != b.datasheet
        {
            what.push("details".into());
        }
    }
    if was_page != page {
        let name = |d: &Drawing, i: usize| {
            d.pages
                .get(i)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| format!("sheet {}", i + 1))
        };
        what.push(format!(
            "sheet {} → {}",
            name(old, was_page),
            name(new, page)
        ));
    }
    // Moved: the same drawing shifted. Else redrawn (turned, flipped, a
    // pin changed).
    let (a, b) = (was.bounds(), now.bounds());
    let by = crate::geometry::Pt::new(b.x - a.x, b.y - a.y);
    let mut shifted = was.items.clone();
    for item in &mut shifted {
        item.move_by(by);
    }
    let same = |x: &crate::model::Primitive, y: &crate::model::Primitive| {
        x.kind == y.kind
            && x.number == y.number
            && x.points.len() == y.points.len()
            && x.points
                .iter()
                .zip(&y.points)
                .all(|(p, q)| (p.x - q.x).abs() < 1e-6 && (p.y - q.y).abs() < 1e-6)
    };
    let drawn_same =
        shifted.len() == now.items.len() && shifted.iter().zip(&now.items).all(|(x, y)| same(x, y));
    if !drawn_same {
        what.push("redrawn".into());
    } else if by.x.abs() > 1e-6 || by.y.abs() > 1e-6 {
        what.push("moved".into());
    }
    what
}

/// One drawing's nets with pins: name, whether named, pins as "R1.2",
/// wires and labels, and the page most of them are on.
struct NetPins {
    name: String,
    named: bool,
    pins: BTreeSet<String>,
    items: Vec<ItemRef>,
    page: Option<usize>,
}

fn net_pins(drawing: &Drawing) -> Vec<NetPins> {
    let netlist = Netlist::new(drawing);
    let parts = parts_by_id(drawing);
    netlist
        .nets
        .iter()
        .filter(|net| !net.pins.is_empty())
        .map(|net| {
            let pins: BTreeSet<String> = net
                .pins
                .iter()
                .filter_map(|r| {
                    let &(_, part) = parts.get(&r.part)?;
                    let pin = part.items.get(r.item)?;
                    (pin.kind == PrimitiveKind::Pin).then(|| {
                        let reference = part
                            .info
                            .as_ref()
                            .map(|i| i.reference())
                            .unwrap_or_default();
                        format!("{reference}.{}", pin.number)
                    })
                })
                .collect();
            let mut items = net.wires.clone();
            items.extend(net.labels.iter().copied());
            // The page most of its wires, labels and pins are on.
            let mut counts: HashMap<usize, usize> = HashMap::new();
            for r in items.iter().chain(&net.pins) {
                if let Some(&(page, _)) = parts.get(&r.part) {
                    *counts.entry(page).or_default() += 1;
                }
            }
            let page = counts
                .into_iter()
                .max_by_key(|&(page, n)| (n, std::cmp::Reverse(page)))
                .map(|(page, _)| page);
            NetPins {
                name: net.name.clone(),
                named: net.is_named,
                pins,
                items,
                page,
            }
        })
        .collect()
}

fn compare_nets(old: &Drawing, new: &Drawing) -> Vec<NetDiff> {
    let before = net_pins(old);
    let after = net_pins(new);
    let mut matched = vec![false; before.len()];
    let mut out = Vec::new();
    for net in &after {
        // The same name, else the most pins shared.
        let by_name = net
            .named
            .then(|| before.iter().position(|b| b.named && b.name == net.name))
            .flatten();
        let by_pins = || {
            before
                .iter()
                .enumerate()
                .map(|(i, b)| (i, b.pins.intersection(&net.pins).count()))
                .filter(|&(_, n)| n > 0)
                .max_by_key(|&(i, n)| (n, std::cmp::Reverse(i)))
                .map(|(i, _)| i)
        };
        let Some(index) = by_name.or_else(by_pins) else {
            out.push(NetDiff {
                kind: Kind::Added,
                name: net.name.clone(),
                was: None,
                joined: net.pins.iter().cloned().collect(),
                left: Vec::new(),
                items: net.items.clone(),
                page: net.page,
            });
            continue;
        };
        matched[index] = true;
        let was = &before[index];
        let joined: Vec<String> = net.pins.difference(&was.pins).cloned().collect();
        let left: Vec<String> = was.pins.difference(&net.pins).cloned().collect();
        // Made-up names may differ with nothing changed.
        let renamed = (net.named || was.named) && net.name != was.name;
        if joined.is_empty() && left.is_empty() && !renamed {
            continue;
        }
        out.push(NetDiff {
            kind: Kind::Changed,
            name: net.name.clone(),
            was: renamed.then(|| was.name.clone()),
            joined,
            left,
            items: net.items.clone(),
            page: net.page,
        });
    }
    for (index, was) in before.iter().enumerate() {
        if !matched[index] {
            out.push(NetDiff {
                kind: Kind::Removed,
                name: was.name.clone(),
                was: None,
                joined: Vec::new(),
                left: was.pins.iter().cloned().collect(),
                items: Vec::new(),
                page: was.page,
            });
        }
    }
    out
}

/// A commit that changed a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// Its short hash.
    pub rev: String,
    /// "3 days ago".
    pub when: String,
    /// Its message's first line.
    pub summary: String,
}

/// Run git in `path`'s folder.
fn git(path: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .context("couldn't run git")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .context("no file name")
}

/// The last `count` commits that changed the file at `path`, newest first;
/// empty when it isn't in a git repository.
pub fn versions(path: &Path, count: usize) -> Vec<Version> {
    let Ok(name) = file_name(path) else {
        return Vec::new();
    };
    let limit = format!("-n{count}");
    let Ok(out) = git(
        path,
        &["log", &limit, "--format=%h%x09%ar%x09%s", "--", &name],
    ) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            Some(Version {
                rev: parts.next()?.to_string(),
                when: parts.next()?.to_string(),
                summary: parts.next().unwrap_or("").to_string(),
            })
        })
        .collect()
}

/// The drawing at `path` as it was at commit `rev`.
pub fn read_at_commit(path: &Path, rev: &str) -> Result<Drawing> {
    let spec = format!("{rev}:./{}", file_name(path)?);
    let bytes = git(path, &["show", &spec])?;
    crate::document::read_drawing(&bytes)
}
