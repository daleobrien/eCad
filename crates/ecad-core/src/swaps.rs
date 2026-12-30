//! Pin and gate swaps (P6, S6): pins that do the same job (a resistor's two
//! ends, an MCU's GPIOs, a connector's spare pins) and gates that are the
//! same (the four of a quad op amp) can trade places, so the board's
//! connections cross less. The board suggests each swap that helps; taking
//! one changes the schematic, as one undo, and the board follows it.
//!
//! A part's swappable pins are sets of its pin numbers
//! ([`PartInfo::swaps`]); a two-pin resistor, capacitor or inductor needs
//! none, its ends trade anyway. Two units of one part are swappable gates
//! when their pins have the same names.
//!
//! On the schematic a pin swap trades the two pins' nets, and the part
//! stays as it's drawn ([`crate::net_trade`]). Where the two ends look the
//! same (a resistor's; see [`same_ends`]) and in a gate swap, the wiring
//! stays instead: the ends trade numbers, names and types, the gates their
//! unit numbers and their pins' numbers. Each swap leaves a note ([`Drawing::swapped`]) so the pins show until they're reviewed.
//!
//! A suggestion may move a pad that's routed: the tracks and vias joining
//! it to pads that stay go with the swap ([`Suggestion::rip_tracks`],
//! [`take`]; see [`crate::swap_rip`]), and the swap is scored as though
//! those pads were unrouted, before it and after.
//!
//! Twins are two parts back to back, one on each face, their pads lying
//! on one another (two copies of a module, one flipped under the other):
//! see [`twins`]. A twin's pins swap only together with the pins of its
//! twin that lie under them ([`Swap::Linked`]), so the two stay lined up;
//! vias joining a twin's pad to the pad under it may already be there.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board_copper::BoardCopper;
use crate::connections::{Routability, Score};
use crate::fnv::Fnv;
use crate::geometry::Pt;
use crate::model::{Drawing, Part, PrimitiveKind};
use crate::net_trade;
use crate::swap_rip::{self, Held};
use crate::units::group_id;

/// One swap.
#[derive(Clone, Debug, PartialEq)]
pub enum Swap {
    /// Pins `a` and `b` of physical part `group` trade places.
    Pins { group: Uuid, a: i32, b: i32 },
    /// Placed units `a` and `b` (of one part) trade places.
    Gates { a: Uuid, b: Uuid },
    /// Pin swaps on several physical parts made together, each
    /// `(group, a, b)`: a part's and its twin's (see [`twins`]).
    Linked(Vec<(Uuid, i32, i32)>),
}

impl Swap {
    /// What trades places, whichever way round it's given.
    pub(crate) fn key(&self) -> String {
        let pins = |group: &Uuid, a: i32, b: i32| format!("{group}:{}-{}", a.min(b), a.max(b));
        match self {
            Swap::Pins { group, a, b } => format!("pins:{}", pins(group, *a, *b)),
            Swap::Gates { a, b } => format!("gates:{}:{}", a.min(b), a.max(b)),
            Swap::Linked(swaps) => {
                let mut each: Vec<String> = swaps.iter().map(|(g, a, b)| pins(g, *a, *b)).collect();
                each.sort();
                format!("linked:{}", each.join(","))
            }
        }
    }
}

/// A swap made, kept until reviewed: the placed parts it changed and the
/// pin numbers to show on them (all their pins when empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Swapped {
    pub parts: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<i32>,
    /// What was done, e.g. "R3: pins 1 and 2 swapped".
    pub text: String,
}

/// A swap the board suggests, with how routable the board is before and
/// after it.
#[derive(Clone, Debug)]
pub struct Suggestion {
    pub swap: Swap,
    /// e.g. "R3: swap pins 1 and 2".
    pub text: String,
    pub before: Routability,
    pub after: Routability,
    /// The pads it moves, board millimetres.
    pub pads: Vec<Pt>,
    /// The tracks and vias that go with it: copper joining a moved pad to
    /// a pad that stays, which would join two nets once it's made.
    pub rip_tracks: Vec<Uuid>,
    pub rip_vias: Vec<Uuid>,
}

impl Suggestion {
    /// e.g. "2 fewer crossings, 4.1 mm shorter".
    pub fn gain(&self) -> String {
        let crossings = self.before.crossings as i64 - self.after.crossings as i64;
        let length = self.before.length - self.after.length;
        let mut out = Vec::new();
        match crossings {
            1 => out.push("1 fewer crossing".to_string()),
            n if n > 1 => out.push(format!("{n} fewer crossings")),
            _ => {}
        }
        if length >= 0.05 {
            out.push(format!("{length:.1} mm shorter"));
        }
        out.join(", ")
    }

    /// Names it: what trades places, then the copper that goes with it, so
    /// the same swap deleting other copper has another key.
    pub fn key(&self) -> String {
        let mut hash = Fnv::new();
        for ids in [&self.rip_tracks, &self.rip_vias] {
            let mut ids = ids.clone();
            ids.sort();
            hash.eat(ids.len() as u64);
            ids.into_iter().for_each(|id| hash.eat_id(id));
        }
        format!("{}#{:016x}", self.swap.key(), hash.finish())
    }

    /// Whether making it deletes copper.
    pub fn rips(&self) -> bool {
        !self.rip_tracks.is_empty() || !self.rip_vias.is_empty()
    }

    /// The copper it deletes, short: "deletes 2 tracks · 1 via", or "".
    pub fn rip_short(&self) -> String {
        let count = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let parts: Vec<String> = [
            count(self.rip_tracks.len(), "track"),
            count(self.rip_vias.len(), "via"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            String::new()
        } else {
            format!("deletes {}", parts.join(" · "))
        }
    }

    /// The gain, short: "−2 crossings · −4.1 mm".
    pub fn gain_short(&self) -> String {
        let crossings = self.before.crossings as i64 - self.after.crossings as i64;
        let length = self.before.length - self.after.length;
        let mut out = Vec::new();
        match crossings {
            1 => out.push("−1 crossing".to_string()),
            n if n > 1 => out.push(format!("−{n} crossings")),
            _ => {}
        }
        if length >= 0.05 {
            out.push(format!("−{length:.1} mm"));
        }
        out.join(" · ")
    }
}

/// The placed units of physical part `group`.
fn members(drawing: &Drawing, group: Uuid) -> Vec<&Part> {
    crate::units::members(drawing, group)
}

/// The reference of physical part `group` ("R3"), or "?".
fn reference(drawing: &Drawing, group: Uuid) -> String {
    members(drawing, group)
        .first()
        .and_then(|p| p.info.as_ref())
        .map(|i| i.reference())
        .unwrap_or_else(|| "?".into())
}

/// The pin numbers of physical part `group`, each with its name.
fn pins(drawing: &Drawing, group: Uuid) -> Vec<(i32, String)> {
    let mut out: Vec<(i32, String)> = Vec::new();
    for part in members(drawing, group) {
        for item in part.items.iter().filter(|i| i.kind == PrimitiveKind::Pin) {
            if !out.iter().any(|(n, _)| *n == item.number) {
                out.push((item.number, item.text.clone()));
            }
        }
    }
    out
}

/// Whether a two-pin part with prefix `prefix` and these pin names has
/// ends that trade anyway (a resistor, capacitor or inductor that isn't
/// marked + and −).
fn plain_two_pin(prefix: &str, names: &[String]) -> bool {
    let polar = ["+", "-", "−", "A", "K"];
    matches!(prefix.to_ascii_uppercase().as_str(), "R" | "C" | "L" | "FB")
        && names.len() == 2
        && !names.iter().any(|n| polar.contains(&n.trim()))
}

/// Whether physical part `group` has two ends nothing on the sheet tells
/// apart, so a swap can renumber them and leave the wiring alone: a plain
/// two-pin part's, or those of one that shows neither pin's number nor name
/// (a switch).
fn same_ends(drawing: &Drawing, group: Uuid) -> bool {
    let parts = members(drawing, group);
    let pins: Vec<_> = parts
        .iter()
        .flat_map(|p| p.items.iter())
        .filter(|i| i.kind == PrimitiveKind::Pin)
        .collect();
    let names: Vec<String> = pins.iter().map(|p| p.text.clone()).collect();
    let Some(info) = parts.iter().find_map(|p| p.info.as_ref()) else {
        return false;
    };
    let unmarked = |p: &&crate::model::Primitive| {
        !p.shows_pin_number() && (!p.shows_pin_name() || p.text.trim().is_empty())
    };
    plain_two_pin(&info.prefix, &names) || (plain_two_pin("R", &names) && pins.iter().all(unmarked))
}

/// The pins of physical part `group` a swap can move on the sheet.
fn movable(drawing: &Drawing, group: Uuid) -> HashSet<i32> {
    if same_ends(drawing, group) {
        return pins(drawing, group).into_iter().map(|(n, _)| n).collect();
    }
    net_trade::free_pins(drawing, group)
}

/// The sets of pins of physical part `group` that can trade places: those
/// it's given, or both ends of a plain two-pin part.
pub fn swap_sets(drawing: &Drawing, group: Uuid) -> Vec<Vec<i32>> {
    let parts = members(drawing, group);
    let Some(info) = parts.iter().find_map(|p| p.info.as_ref()) else {
        return Vec::new();
    };
    if let Some(sets) = parts
        .iter()
        .filter_map(|p| p.info.as_ref())
        .map(|i| &i.swaps)
        .find(|s| !s.is_empty())
    {
        return sets.clone();
    }
    let pins = pins(drawing, group);
    let names: Vec<String> = pins.iter().map(|(_, n)| n.clone()).collect();
    if plain_two_pin(&info.prefix, &names) {
        return vec![pins.iter().map(|(n, _)| *n).collect()];
    }
    Vec::new()
}

/// Whether physical part `group`'s swappable pins are the ones it's given
/// (rather than none, or a plain two-pin part's ends).
pub fn has_own_sets(drawing: &Drawing, group: Uuid) -> bool {
    members(drawing, group)
        .iter()
        .filter_map(|p| p.info.as_ref())
        .any(|i| !i.swaps.is_empty())
}

/// Which of `sets` pin `pin` is in.
pub fn set_of(sets: &[Vec<i32>], pin: i32) -> Option<usize> {
    sets.iter().position(|set| set.contains(&pin))
}

/// Move `pins` into set `to` of `sets`: one past the last starts a new set,
/// `None` takes them out of any. A set left empty goes; one of a single pin
/// stays, waiting for another to trade with.
pub fn put_in_set(sets: &mut Vec<Vec<i32>>, pins: &[i32], to: Option<usize>) {
    for set in sets.iter_mut() {
        set.retain(|n| !pins.contains(n));
    }
    if let Some(to) = to {
        if to >= sets.len() {
            sets.push(Vec::new());
        }
        if let Some(set) = sets.get_mut(to) {
            set.extend(pins);
            set.sort_unstable();
            set.dedup();
        }
    }
    sets.retain(|set| !set.is_empty());
}

/// Give physical part `group` these swappable pin sets (every unit).
/// Returns whether anything changed.
pub fn set_sets(drawing: &mut Drawing, group: Uuid, sets: Vec<Vec<i32>>) -> bool {
    let mut changed = false;
    for part in drawing.pages.iter_mut().flat_map(|p| p.parts.iter_mut()) {
        if group_id(part) != group {
            continue;
        }
        if let Some(info) = part.info.as_mut() {
            if info.swaps != sets {
                info.swaps = sets.clone();
                changed = true;
            }
        }
    }
    changed
}

/// The pin numbers of placed units `a` and `b` paired by name, if they're
/// swappable gates: two units of one part whose pins have the same names,
/// each name once.
pub fn gate_pairs(a: &Part, b: &Part) -> Option<Vec<(i32, i32)>> {
    let (ua, ub) = (a.unit.as_ref()?, b.unit.as_ref()?);
    if ua.group != ub.group || ua.number == ub.number || a.id == b.id {
        return None;
    }
    let named = |part: &Part| -> Option<HashMap<String, i32>> {
        let mut map = HashMap::new();
        for item in part.items.iter().filter(|i| i.kind == PrimitiveKind::Pin) {
            let name = item.text.trim();
            if name.is_empty() || map.insert(name.to_string(), item.number).is_some() {
                return None;
            }
        }
        (!map.is_empty()).then_some(map)
    };
    let (na, nb) = (named(a)?, named(b)?);
    if na.len() != nb.len() {
        return None;
    }
    let mut pairs: Vec<(i32, i32)> = na
        .iter()
        .map(|(name, &n)| Some((n, *nb.get(name)?)))
        .collect::<Option<_>>()?;
    pairs.sort();
    Some(pairs)
}

fn find_part(drawing: &Drawing, id: Uuid) -> Option<&Part> {
    drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .find(|p| p.id == id)
}

fn unit_label(part: &Part) -> String {
    let reference = part
        .info
        .as_ref()
        .map(|i| i.reference())
        .unwrap_or_else(|| "?".into());
    match &part.unit {
        Some(u) if !u.name.is_empty() => format!("{reference}{}", u.name),
        Some(u) => format!("{reference}{}", crate::model::unit_letter(u.number)),
        None => reference,
    }
}

/// What `swap` does, e.g. "R3: swap pins 1 and 2", "U1: swap gates A and B".
pub fn describe(drawing: &Drawing, swap: &Swap) -> String {
    match *swap {
        Swap::Pins { group, a, b } => {
            let pins = pins(drawing, group);
            let named = |n: i32| match pins.iter().find(|(p, _)| *p == n) {
                Some((_, name)) if !name.trim().is_empty() && name.trim() != n.to_string() => {
                    format!("{n} ({})", name.trim())
                }
                _ => n.to_string(),
            };
            format!(
                "{}: swap pins {} and {}",
                reference(drawing, group),
                named(a),
                named(b)
            )
        }
        Swap::Gates { a, b } => {
            let (Some(pa), Some(pb)) = (find_part(drawing, a), find_part(drawing, b)) else {
                return "Swap gates".into();
            };
            format!("Swap gates {} and {}", unit_label(pa), unit_label(pb))
        }
        Swap::Linked(ref swaps) => swaps
            .iter()
            .map(|&(group, a, b)| describe(drawing, &Swap::Pins { group, a, b }))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What `swap` does, short: "R3 1↔2", "U1 6↔23 · U2 9↔24", "U1A↔U1B".
pub fn short(drawing: &Drawing, swap: &Swap) -> String {
    match swap {
        Swap::Pins { group, a, b } => format!("{} {a}↔{b}", reference(drawing, *group)),
        Swap::Gates { a, b } => {
            let (Some(pa), Some(pb)) = (find_part(drawing, *a), find_part(drawing, *b)) else {
                return "Gates".into();
            };
            format!("{}↔{}", unit_label(pa), unit_label(pb))
        }
        Swap::Linked(swaps) => swaps
            .iter()
            .map(|&(group, a, b)| short(drawing, &Swap::Pins { group, a, b }))
            .collect::<Vec<_>>()
            .join(" · "),
    }
}

/// Make `swap` on the schematic and note it for review. Returns whether
/// anything changed.
pub fn apply(drawing: &mut Drawing, swap: &Swap) -> bool {
    let text = short(drawing, swap);
    if let Swap::Linked(swaps) = swap {
        // Each part's swap noted on its own, all with the whole swap's
        // words, so they're reviewed together (see [`review_groups`]).
        let mut any = false;
        for &(group, a, b) in swaps {
            any |= apply_noted(drawing, &Swap::Pins { group, a, b }, &text);
        }
        return any;
    }
    apply_noted(drawing, swap, &text)
}

/// Make `suggestion`'s swap on the schematic, as [`apply`], and delete
/// the tracks and vias that go with it from the board. Returns whether
/// anything changed.
pub fn take(drawing: &mut Drawing, suggestion: &Suggestion) -> bool {
    let mut changed = apply(drawing, &suggestion.swap);
    for board in drawing.pages.iter_mut().filter_map(|p| p.board.as_mut()) {
        let before = board.tracks.len() + board.vias.len();
        board
            .tracks
            .retain(|t| !suggestion.rip_tracks.contains(&t.id));
        board.vias.retain(|v| !suggestion.rip_vias.contains(&v.id));
        changed |= board.tracks.len() + board.vias.len() != before;
    }
    changed
}

/// [`apply`] one pin or gate swap, its note saying `text`.
fn apply_noted(drawing: &mut Drawing, swap: &Swap, text: &str) -> bool {
    let text = text.to_string();
    let note = match *swap {
        Swap::Pins { group, a, b } => {
            if a == b {
                return false;
            }
            if !same_ends(drawing, group) {
                if !net_trade::trade(drawing, group, a, b) {
                    return false;
                }
                let holds = |p: &&Part| {
                    let mut pins = p.items.iter().filter(|i| i.kind == PrimitiveKind::Pin);
                    pins.any(|i| i.number == a || i.number == b)
                };
                let parts = members(drawing, group).into_iter().filter(holds);
                let parts = parts.map(|p| p.id).collect();
                let pins = vec![a, b];
                drawing.swapped.push(Swapped { parts, pins, text });
                return true;
            }
            let pins = pins(drawing, group);
            let data = |n: i32| -> Option<(String, Option<crate::model::PinType>)> {
                let (_, name) = pins.iter().find(|(p, _)| *p == n)?;
                let item = members(drawing, group)
                    .into_iter()
                    .flat_map(|p| p.items.iter())
                    .find(|i| i.kind == PrimitiveKind::Pin && i.number == n)?;
                Some((name.clone(), item.pin_type))
            };
            let (Some(da), Some(db)) = (data(a), data(b)) else {
                return false;
            };
            let mut parts = Vec::new();
            for part in drawing.pages.iter_mut().flat_map(|p| p.parts.iter_mut()) {
                if group_id(part) != group {
                    continue;
                }
                let mut touched = false;
                for item in part.items.iter_mut() {
                    if item.kind != PrimitiveKind::Pin {
                        continue;
                    }
                    let (to, (name, kind)) = if item.number == a {
                        (b, &db)
                    } else if item.number == b {
                        (a, &da)
                    } else {
                        continue;
                    };
                    item.number = to;
                    item.text = name.clone();
                    item.pin_type = *kind;
                    touched = true;
                }
                if touched {
                    parts.push(part.id);
                }
            }
            Swapped {
                parts,
                pins: vec![a, b],
                text,
            }
        }
        Swap::Gates { a, b } => {
            let (Some(pa), Some(pb)) = (find_part(drawing, a), find_part(drawing, b)) else {
                return false;
            };
            let Some(pairs) = gate_pairs(pa, pb) else {
                return false;
            };
            let (na, nb) = (
                pa.unit.as_ref().map(|u| (u.number, u.name.clone())),
                pb.unit.as_ref().map(|u| (u.number, u.name.clone())),
            );
            let a_to_b: HashMap<i32, i32> = pairs.iter().copied().collect();
            let b_to_a: HashMap<i32, i32> = pairs.iter().map(|&(x, y)| (y, x)).collect();
            for part in drawing.pages.iter_mut().flat_map(|p| p.parts.iter_mut()) {
                let (map, unit) = if part.id == a {
                    (&a_to_b, &nb)
                } else if part.id == b {
                    (&b_to_a, &na)
                } else {
                    continue;
                };
                for item in part.items.iter_mut() {
                    if item.kind == PrimitiveKind::Pin {
                        if let Some(&n) = map.get(&item.number) {
                            item.number = n;
                        }
                    }
                }
                if let (Some(u), Some((number, name))) = (part.unit.as_mut(), unit) {
                    u.number = *number;
                    u.name = name.clone();
                }
            }
            Swapped {
                parts: vec![a, b],
                pins: Vec::new(),
                text,
            }
        }
        Swap::Linked(_) => return false,
    };
    drawing.swapped.push(note);
    true
}

/// Keep pins swapped on a part redrawn from its library part: when its
/// `old` pins and the `new` ones sit at the same places with the same
/// numbers between them, each place keeps its old number, taking the name
/// and type the new drawing gives that number.
pub fn keep_swaps(old: &[crate::model::Primitive], new: &mut [crate::model::Primitive]) {
    let pins = |items: &[crate::model::Primitive]| -> Vec<(Pt, i32)> {
        items
            .iter()
            .filter(|i| i.kind == PrimitiveKind::Pin)
            .filter_map(|i| Some((*i.points.first()?, i.number)))
            .collect()
    };
    let (was, now) = (pins(old), pins(new));
    if was.len() != now.len() || was.iter().all(|w| now.contains(w)) {
        return;
    }
    let same_place = |a: Pt, b: Pt| a.distance(b) < 1e-6;
    let numbers = |list: &[(Pt, i32)]| {
        let mut n: Vec<i32> = list.iter().map(|(_, n)| *n).collect();
        n.sort();
        n
    };
    if numbers(&was) != numbers(&now)
        || !now
            .iter()
            .all(|(at, _)| was.iter().filter(|(w, _)| same_place(*w, *at)).count() == 1)
    {
        return;
    }
    let drawn: HashMap<i32, (String, Option<crate::model::PinType>)> = new
        .iter()
        .filter(|i| i.kind == PrimitiveKind::Pin)
        .map(|i| (i.number, (i.text.clone(), i.pin_type)))
        .collect();
    for item in new.iter_mut().filter(|i| i.kind == PrimitiveKind::Pin) {
        let Some(&at) = item.points.first() else {
            continue;
        };
        let Some(&(_, number)) = was.iter().find(|(w, _)| same_place(*w, at)) else {
            continue;
        };
        if number != item.number {
            if let Some((name, kind)) = drawn.get(&number) {
                item.number = number;
                item.text = name.clone();
                item.pin_type = *kind;
            }
        }
    }
}

/// Mark swap note `index` reviewed (or every note, with `None`). Returns
/// whether any went.
pub fn reviewed(drawing: &mut Drawing, index: Option<usize>) -> bool {
    match index {
        Some(i) if i < drawing.swapped.len() => {
            drawing.swapped.remove(i);
            true
        }
        Some(_) => false,
        None => {
            let any = !drawing.swapped.is_empty();
            drawing.swapped.clear();
            any
        }
    }
}

/// The pins that can swap, by placed part, each with which of the part's
/// sets it's in, for marking on the sheet: the pins in a part's own sets (not a plain two-pin part's ends). A twin's
/// pin counts only when the pin under it can swap too, with the pin under
/// another of its set (see [`twins`]).
pub fn swappable(drawing: &Drawing, twins: &Twins) -> HashMap<Uuid, HashMap<i32, usize>> {
    let mut out: HashMap<Uuid, HashMap<i32, usize>> = HashMap::new();
    let mut by_group: HashMap<Uuid, HashMap<i32, usize>> = HashMap::new();
    for part in drawing.pages.iter().flat_map(|p| p.parts.iter()) {
        if part.info.is_none() {
            continue;
        }
        let group = group_id(part);
        let pins = by_group.entry(group).or_insert_with(|| {
            if !has_own_sets(drawing, group) {
                return HashMap::new();
            }
            let sets = swap_sets(drawing, group);
            let mut pins = HashMap::new();
            let Some((twin, map)) = twins.get(&group) else {
                for (i, set) in sets.iter().enumerate().filter(|(_, s)| s.len() >= 2) {
                    for &n in set {
                        pins.entry(n).or_insert(i);
                    }
                }
                return pins;
            };
            let twin_sets = swap_sets(drawing, *twin);
            let together =
                |x: i32, y: i32| twin_sets.iter().any(|s| s.contains(&x) && s.contains(&y));
            for (i, set) in sets.iter().enumerate() {
                for &n in set {
                    let Some(&tn) = map.get(&n) else { continue };
                    let partner = set
                        .iter()
                        .filter(|&&m| m != n)
                        .any(|m| map.get(m).is_some_and(|&tm| together(tn, tm)));
                    if partner {
                        pins.entry(n).or_insert(i);
                    }
                }
            }
            pins
        });
        if !pins.is_empty() {
            out.insert(part.id, pins.clone());
        }
    }
    out
}

/// Pin `pin` of placed part `part`, and for a twin the pin under it on the
/// twin (see [`twins`]): each as the placed unit that holds it and its
/// number, for lighting the pair on the sheet.
pub fn pin_pair(drawing: &Drawing, twins: &Twins, part: Uuid, pin: i32) -> Vec<(Uuid, i32)> {
    let holder = |group: Uuid, n: i32| {
        members(drawing, group)
            .into_iter()
            .find(|p| {
                p.items
                    .iter()
                    .any(|i| i.kind == PrimitiveKind::Pin && i.number == n)
            })
            .map(|p| (p.id, n))
    };
    let Some(group) = find_part(drawing, part).map(group_id) else {
        return Vec::new();
    };
    let mut out: Vec<(Uuid, i32)> = holder(group, pin).into_iter().collect();
    if let Some((twin, map)) = twins.get(&group) {
        if let Some(under) = map.get(&pin).and_then(|&n| holder(*twin, n)) {
            out.push(under);
        }
    }
    out
}

/// The swap notes to review, a linked swap's together: runs of notes in a
/// row with the same words, as their indices.
pub fn review_groups(drawing: &Drawing) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, note) in drawing.swapped.iter().enumerate() {
        match out.last_mut() {
            Some(group) if drawing.swapped[group[0]].text == note.text => group.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

/// The pins to show as swapped, by placed part: the pin numbers, or `None`
/// for all its pins.
pub fn shown(drawing: &Drawing) -> HashMap<Uuid, Option<HashSet<i32>>> {
    let mut out: HashMap<Uuid, Option<HashSet<i32>>> = HashMap::new();
    for note in &drawing.swapped {
        for &part in &note.parts {
            if note.pins.is_empty() {
                out.insert(part, None);
            } else if let Some(set) = out.entry(part).or_insert_with(|| Some(HashSet::new())) {
                set.extend(note.pins.iter().copied());
            }
        }
    }
    out
}

/// Each twin's twin and, by its pin number, the twin's pin under it.
pub type Twins = HashMap<Uuid, (Uuid, HashMap<i32, i32>)>;

/// Pads that can be twins' (surface copper with a pin number).
fn twin_pad(pad: &crate::board_copper::PadSite) -> bool {
    pad.number != 0 && pad.drill.is_none() && !pad.unplated
}

/// The parts back to back on the board in `copper` whose pins swap
/// together: those [`back_to_back`] but for the pairs told not to.
pub fn twins(drawing: &Drawing, copper: &BoardCopper) -> Twins {
    paired(drawing, &back_to_back(drawing, copper))
}

/// Those of `found` (from [`back_to_back`]) that swap together.
pub fn paired(drawing: &Drawing, found: &Twins) -> Twins {
    found
        .iter()
        .filter(|(&part, (twin, _))| is_paired(drawing, part, *twin))
        .map(|(part, twin)| (*part, twin.clone()))
        .collect()
}

/// Whether physical parts `a` and `b` swap together when back to back:
/// yes, unless told not to.
pub fn is_paired(drawing: &Drawing, a: Uuid, b: Uuid) -> bool {
    !drawing
        .unpaired
        .iter()
        .any(|pair| *pair == [a, b] || *pair == [b, a])
}

/// Have physical part `part` and `twin`, back to back with it (its pins
/// under `part`'s in `map`), swap together or each on its own. Paired, one
/// with no sets is given those matching the other's. Returns whether
/// anything changed.
pub fn set_paired(
    drawing: &mut Drawing,
    part: Uuid,
    (twin, map): &(Uuid, HashMap<i32, i32>),
    on: bool,
) -> bool {
    if is_paired(drawing, part, *twin) == on {
        return false;
    }
    if !on {
        drawing.unpaired.push([part, *twin]);
        return true;
    }
    drawing
        .unpaired
        .retain(|pair| *pair != [part, *twin] && *pair != [*twin, part]);
    match (has_own_sets(drawing, part), has_own_sets(drawing, *twin)) {
        (true, false) => {
            let sets = twin_sets(&swap_sets(drawing, part), map);
            set_sets(drawing, *twin, sets);
        }
        (false, true) => {
            let over = map.iter().map(|(&n, &under)| (under, n)).collect();
            let sets = twin_sets(&swap_sets(drawing, *twin), &over);
            set_sets(drawing, part, sets);
        }
        _ => {}
    }
    true
}

/// Parts back to back on the board in `copper`: physical parts on
/// opposite faces, two or more of their numbered surface pads lying on one
/// another, and no pin lying on two. Each part maps to its twin and, pin by
/// pin, the twin's pin under it (U1 on top, U2 flipped beneath it: U1's pin
/// 4 to U2's pin 11). A part lying on several keeps the one it shares the
/// most pads with.
pub fn back_to_back(drawing: &Drawing, copper: &BoardCopper) -> Twins {
    let mut group_of: HashMap<Uuid, Uuid> = HashMap::new();
    for part in drawing.pages.iter().flat_map(|p| p.parts.iter()) {
        group_of.insert(part.id, group_id(part));
    }
    let group =
        |pad: &crate::board_copper::PadSite| group_of.get(&pad.part).copied().unwrap_or(pad.part);
    // Pins lying on one another, by the pair of parts.
    let mut lying: HashMap<(Uuid, Uuid), Vec<(i32, i32)>> = HashMap::new();
    let pads: Vec<&crate::board_copper::PadSite> =
        copper.pads.iter().filter(|p| twin_pad(p)).collect();
    for (i, a) in pads.iter().enumerate() {
        for b in &pads[i + 1..] {
            if a.bottom == b.bottom
                || a.placement == b.placement
                || a.center.distance(b.center) > 10.0
                || !(a.contains(b.center) || b.contains(a.center))
            {
                continue;
            }
            let (ga, gb) = (group(a), group(b));
            if ga == gb {
                continue;
            }
            lying
                .entry((ga, gb))
                .or_default()
                .push((a.number, b.number));
            lying
                .entry((gb, ga))
                .or_default()
                .push((b.number, a.number));
        }
    }
    let mut out: HashMap<Uuid, (Uuid, HashMap<i32, i32>)> = HashMap::new();
    let mut pairs: Vec<_> = lying.into_iter().collect();
    // Most pads first; ties in a fixed order.
    pairs.sort_by(|x, y| y.1.len().cmp(&x.1.len()).then(x.0.cmp(&y.0)));
    for ((part, twin), list) in pairs {
        if out.contains_key(&part) {
            continue;
        }
        let mut map: HashMap<i32, i32> = HashMap::new();
        let mut back: HashMap<i32, i32> = HashMap::new();
        let one_to_one = list
            .iter()
            .all(|&(a, b)| *map.entry(a).or_insert(b) == b && *back.entry(b).or_insert(a) == a);
        if one_to_one && map.len() >= 2 {
            out.insert(part, (twin, map));
        }
    }
    out
}

/// Swappable pin sets for a twin of the same part: `sets` with each pin
/// the pin under it (`map`, from [`twins`]). A pin is left out when the pin
/// under it isn't in its set too (all of a module's GPIOs typed, but a
/// GPIO lying on a power pin), or has none; so are sets left with fewer
/// than two.
pub fn twin_sets(sets: &[Vec<i32>], map: &HashMap<i32, i32>) -> Vec<Vec<i32>> {
    sets.iter()
        .map(|set| {
            set.iter()
                .filter_map(|n| map.get(n).copied())
                .filter(|under| set.contains(under))
                .collect::<Vec<_>>()
        })
        .filter(|set| set.len() >= 2)
        .collect()
}

/// What a swap moves on the board (see [`moving`]).
pub(crate) struct Moving {
    /// The pads changing net: their placement and index in its footprint.
    pub pads: HashSet<(Uuid, usize)>,
    /// The tracks and vias that would join two nets once it's made.
    pub rip: HashSet<Uuid>,
}

/// What making `swap` moves on the board in `copper`, whether or not it
/// helps. `None` when it has no pads there, or they're held by too much
/// copper to look through (see [`swap_rip::held`]).
pub(crate) fn moving(drawing: &Drawing, copper: &BoardCopper, swap: &Swap) -> Option<Moving> {
    // Each unit: the pins (part and number) that move together.
    let units: Vec<Vec<(Uuid, i32)>> = match swap {
        Swap::Pins { group, a, b } => vec![vec![(*group, *a)], vec![(*group, *b)]],
        Swap::Linked(swaps) => vec![
            swaps.iter().map(|&(g, a, _)| (g, a)).collect(),
            swaps.iter().map(|&(g, _, b)| (g, b)).collect(),
        ],
        Swap::Gates { a, b } => {
            let (pa, pb) = (find_part(drawing, *a)?, find_part(drawing, *b)?);
            let group = group_id(pa);
            gate_pairs(pa, pb)?
                .into_iter()
                .flat_map(|(x, y)| [vec![(group, x)], vec![(group, y)]])
                .collect()
        }
    };
    let group_of: HashMap<Uuid, Uuid> = drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .map(|p| (p.id, group_id(p)))
        .collect();
    let mut islands: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, &g) in copper.group.iter().enumerate() {
        islands.entry(g).or_default().push(k);
    }
    let mut out = Moving {
        pads: HashSet::new(),
        rip: HashSet::new(),
    };
    let first_via = copper.track_base() + copper.tracks.len();
    for unit in units {
        let pads: Vec<usize> = (0..copper.pads.len())
            .filter(|&i| {
                let pad = &copper.pads[i];
                let group = group_of.get(&pad.part).copied().unwrap_or(pad.part);
                unit.contains(&(group, pad.number))
            })
            .collect();
        if pads.is_empty() {
            return None;
        }
        // A via lying in two of the unit's pads and no other (a twin's
        // pad joined to the pad under it) goes along with them.
        let joins = |k: usize| {
            let on = |i: &usize| copper.touch(k, *i);
            k >= first_via
                && pads.iter().filter(|i| on(i)).count() >= 2
                && !(0..copper.pads.len()).any(|i| !pads.contains(&i) && on(&i))
        };
        match swap_rip::held(copper, &islands, &pads) {
            Held::Free => {}
            Held::Big => return None,
            Held::Routed(items) => {
                let going = items.into_iter().filter(|&k| !joins(k));
                out.rip
                    .extend(going.map(|k| match k.checked_sub(first_via) {
                        Some(via) => copper.vias[via].id,
                        None => copper.tracks[k - copper.track_base()].id,
                    }));
            }
        }
        let ends = pads.iter().map(|&i| &copper.pads[i]);
        out.pads.extend(ends.map(|p| (p.placement, p.index)));
    }
    Some(out)
}

/// The swaps worth making on the board in `copper`: each that leaves fewer
/// connections crossing, or as few but shorter by half a millimetre or
/// more, best first.
pub fn suggest(drawing: &Drawing, copper: &BoardCopper) -> Vec<Suggestion> {
    // Each group's items: pads, tracks and vias.
    let mut island: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, &g) in copper.group.iter().enumerate() {
        island.entry(g).or_default().push(k);
    }
    let mut held: HashMap<Vec<usize>, Held> = HashMap::new();
    let mut held_of = |unit: &[usize]| {
        let mut key = unit.to_vec();
        key.sort_unstable();
        held.entry(key)
            .or_insert_with(|| swap_rip::held(copper, &island, unit))
            .clone()
    };
    // Each physical part's pads, by number.
    let mut pads: HashMap<(Uuid, i32), Vec<usize>> = HashMap::new();
    let mut group_of: HashMap<Uuid, Uuid> = HashMap::new();
    for part in drawing.pages.iter().flat_map(|p| p.parts.iter()) {
        group_of.insert(part.id, group_id(part));
    }
    for (i, pad) in copper.pads.iter().enumerate() {
        let group = group_of.get(&pad.part).copied().unwrap_or(pad.part);
        pads.entry((group, pad.number)).or_default().push(i);
    }

    let score = Score::new(copper);
    let before = score.before;
    let mut work = copper.clone();
    let mut out = Vec::new();
    // Try moving each pad in `moves` to the net of its partner; keep the
    // swap if it helps. `units`: the pads that move together, a pin's
    // (a twin's pin's with the pin under it).
    let mut try_swap =
        |swap: Swap, moves: Vec<(Vec<usize>, Vec<usize>)>, units: Vec<Vec<usize>>| {
            let mut changed = Vec::new();
            for (from, to) in &moves {
                if from.is_empty() || to.is_empty() {
                    return;
                }
                let (nf, nt) = (copper.pads[from[0]].net, copper.pads[to[0]].net);
                for &i in from {
                    changed.push((i, nt));
                }
                for &i in to {
                    changed.push((i, nf));
                }
            }
            if changed.iter().all(|&(i, net)| copper.pads[i].net == net) {
                return;
            }
            let mut routed: Vec<&[usize]> = Vec::new();
            let mut rip: Vec<usize> = Vec::new();
            for unit in &units {
                match held_of(unit) {
                    Held::Free => {}
                    Held::Big => return,
                    Held::Routed(items) => {
                        routed.push(unit);
                        rip.extend(items);
                    }
                }
            }
            // Only the nets it changes are drawn differently.
            let nets: HashSet<usize> = changed
                .iter()
                .flat_map(|&(i, net)| [net, copper.pads[i].net])
                .flatten()
                .collect();
            // A routed pin is scored as unrouted, before the swap and after.
            let saved = (!routed.is_empty()).then(|| work.group.clone());
            for unit in &routed {
                swap_rip::detach(&mut work.group, unit);
            }
            let before = if routed.is_empty() {
                before
            } else {
                score.after(&work, &nets).0
            };
            for &(i, net) in &changed {
                work.pads[i].net = net;
            }
            let (after, _) = score.after(&work, &nets);
            for &(i, _) in &changed {
                work.pads[i].net = copper.pads[i].net;
            }
            if let Some(saved) = saved {
                work.group = saved;
            }
            if Score::better_than(before, after, 0.5) {
                rip.sort_unstable();
                rip.dedup();
                let first_via = copper.pads.len() + copper.tracks.len();
                let track =
                    |k: &usize| (*k < first_via).then(|| copper.tracks[k - copper.pads.len()].id);
                let via = |k: &usize| (*k >= first_via).then(|| copper.vias[k - first_via].id);
                out.push(Suggestion {
                    text: describe(drawing, &swap),
                    swap,
                    before,
                    after,
                    pads: changed
                        .iter()
                        .map(|&(i, _)| copper.pads[i].center)
                        .collect(),
                    rip_tracks: rip.iter().filter_map(track).collect(),
                    rip_vias: rip.iter().filter_map(via).collect(),
                });
            }
        };

    let groups: Vec<Uuid> = {
        let mut seen = HashSet::new();
        drawing
            .pages
            .iter()
            .flat_map(|p| p.parts.iter())
            .filter(|p| p.info.is_some())
            .map(group_id)
            .filter(|g| seen.insert(*g))
            .collect()
    };
    let pads_of = |group: Uuid, n: i32| pads.get(&(group, n)).cloned().unwrap_or_default();
    let twins = twins(drawing, copper);
    let mut linked: HashSet<Uuid> = HashSet::new();
    for &group in &groups {
        let twin = twins.get(&group);
        if let Some((other, _)) = twin {
            // A pair of twins is tried once, from whichever comes first.
            if !linked.insert(group) || linked.contains(other) {
                continue;
            }
        }
        let other_sets = twin.map(|(other, _)| swap_sets(drawing, *other));
        let sets = swap_sets(drawing, group);
        let can = match sets.is_empty() {
            true => HashSet::new(),
            false => movable(drawing, group),
        };
        let other_can = twin.map(|(other, _)| movable(drawing, *other));
        for set in sets {
            for (x, &a) in set.iter().enumerate() {
                for &b in &set[x + 1..] {
                    if !can.contains(&a) || !can.contains(&b) {
                        continue;
                    }
                    let Some((other, map)) = twin else {
                        let (pa, pb) = (pads_of(group, a), pads_of(group, b));
                        let units = vec![pa.clone(), pb.clone()];
                        try_swap(Swap::Pins { group, a, b }, vec![(pa, pb)], units);
                        continue;
                    };
                    // The twin's pins under them swap too, or neither does.
                    let (Some(&ta), Some(&tb)) = (map.get(&a), map.get(&b)) else {
                        continue;
                    };
                    let swappable = other_sets
                        .iter()
                        .flatten()
                        .any(|s| s.contains(&ta) && s.contains(&tb));
                    let pin_a: Vec<usize> = pads_of(group, a)
                        .into_iter()
                        .chain(pads_of(*other, ta))
                        .collect();
                    let pin_b: Vec<usize> = pads_of(group, b)
                        .into_iter()
                        .chain(pads_of(*other, tb))
                        .collect();
                    let free = |n| other_can.as_ref().is_some_and(|can| can.contains(n));
                    if !swappable || !free(&ta) || !free(&tb) {
                        continue;
                    }
                    let moves = vec![
                        (pads_of(group, a), pads_of(group, b)),
                        (pads_of(*other, ta), pads_of(*other, tb)),
                    ];
                    try_swap(
                        Swap::Linked(vec![(group, a, b), (*other, ta, tb)]),
                        moves,
                        vec![pin_a, pin_b],
                    );
                }
            }
        }
        let units = members(drawing, group);
        for (x, ua) in units.iter().enumerate() {
            for ub in &units[x + 1..] {
                let Some(pairs) = gate_pairs(ua, ub) else {
                    continue;
                };
                let moves: Vec<(Vec<usize>, Vec<usize>)> = pairs
                    .iter()
                    .map(|&(a, b)| (pads_of(group, a), pads_of(group, b)))
                    .collect();
                let units = moves
                    .iter()
                    .flat_map(|(a, b)| [a.clone(), b.clone()])
                    .collect();
                try_swap(Swap::Gates { a: ua.id, b: ub.id }, moves, units);
            }
        }
    }
    // Most crossings undone first, then what deletes least, then the
    // most shortened. (A routed swap's before isn't the board's.)
    let crossed = |s: &Suggestion| s.before.crossings as i64 - s.after.crossings as i64;
    let shortened = |s: &Suggestion| s.before.length - s.after.length;
    let ripped = |s: &Suggestion| s.rip_tracks.len() + s.rip_vias.len();
    out.sort_by(|a, b| {
        crossed(b)
            .cmp(&crossed(a))
            .then(ripped(a).cmp(&ripped(b)))
            .then(shortened(b).total_cmp(&shortened(a)))
    });
    out
}
