//! Changing a placed part for another from the library, in its place: Change
//! Part. It keeps its reference, where it is and which way it faces, its swap
//! sets, its marks for pins left open and its place on the board; the symbol,
//! name, footprint and datasheet facts are the new part's.
//!
//! Each pin goes to the new part's pin it matches ([`matches`]): the one of
//! the same name, or sharing part of it (`D4/SDA` and `D4`), or of the same
//! number where there are no names to go by. Swap sets follow the pins.
//!
//! The new symbol goes where the fewest wired pins move. The wires of those
//! that do follow them, as when a part is dragged ([`Follow`]). Then the nets
//! are checked against what they were: if any pin is joined to anything else,
//! the pins that moved are joined by net labels instead, and if that doesn't
//! do it either nothing changes ([`Refused`]).
//!
//! The part is chosen in the app's `sheet_view/part_picker.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use crate::follow::Follow;
use crate::geometry::Pt;
use crate::model::{
    Drawing, LabelField, LibraryLink, NetStyle, Page, Part, PartInfo, PinType, Primitive,
    PrimitiveKind, Unit, RGBA,
};
use crate::net_trade::{self, Cut, Joined, Place};
use crate::netlist::{ItemRef, Netlist};
use crate::pin_net::label_style;
use crate::primitive::Transform;
use crate::units::{group_id, group_of};

/// What changing a part did, for saying so before it's done.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changed {
    /// How many pins the part had, and how many have one in the new part.
    pub pins: usize,
    pub matched: usize,
    /// Pins matched by number alone though both have names: what each was
    /// and is.
    pub by_number: Vec<(String, String)>,
    /// Pins the new part has none for that were wired or could swap.
    pub lost: Vec<Lost>,
    /// How many wired pins are somewhere else, their wires following.
    pub moved: usize,
    /// Those were joined by net labels, as wires had no way.
    pub labelled: bool,
    /// The part's own extra fields (an order number, say) the new one hasn't.
    pub fields: Vec<String>,
    /// The new reference, when it's another kind of part (R1 to C1).
    pub renamed: Option<String>,
}

/// A pin the new part has none for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lost {
    /// Its number, and name if it has one: `27 SAMD11_RST`.
    pub pin: String,
    pub wired: bool,
    pub swaps: bool,
}

/// Why a part can't be changed for another. Nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// There's no such part, or it has no details.
    NoPart,
    /// The new part has fewer units than are placed.
    Units { has: usize },
    /// Its pins would be joined to other nets than they are.
    Nets,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NoPart => write!(f, "The part isn't in the drawing any more."),
            Refused::Units { has: 1 } => write!(f, "It has one unit, and more are placed."),
            Refused::Units { has } => write!(f, "It has only {has} units, and more are placed."),
            Refused::Nets => write!(
                f,
                "There isn't room: its pins would join other nets here. Move the part clear first."
            ),
        }
    }
}

/// One placed unit and what it becomes.
struct Swap {
    page: usize,
    part: Uuid,
    link: LibraryLink,
    was: Vec<Primitive>,
    items: Vec<Primitive>,
    /// Each old pin's item, and the new item it matches.
    pins: Vec<(usize, Option<usize>)>,
}

/// How the wires of pins that moved get to them.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Follow,
    Labels,
}

/// Change physical part `part` (any unit of it) for library part `path`,
/// whose file holds `definition`. New wires are drawn in `ink`, a width and
/// colour. When refused, the drawing is as it was.
pub fn change(
    drawing: &mut Drawing,
    part: Uuid,
    path: &str,
    definition: &Part,
    ink: (f64, RGBA),
) -> Result<Changed, Refused> {
    let group = group_of(drawing, part).ok_or(Refused::NoPart)?;
    let info = crate::units::members(drawing, group)
        .iter()
        .find_map(|p| p.info.clone())
        .ok_or(Refused::NoPart)?;
    let netlist = Netlist::new(drawing);
    let swaps = swaps_of(drawing, group, path, definition, &netlist)?;
    let nets = joined(drawing, &netlist, &swaps);
    let before = links(&netlist, |r| {
        match swaps.iter().find(|s| s.part == r.part) {
            Some(swap) => swap.new_item(r.item).map(|item| ItemRef { item, ..r }),
            None => Some(r),
        }
    });
    let own: Vec<ItemRef> = swaps.iter().flat_map(Swap::old_pins).collect();
    let poured = net_trade::pours_on_unnamed(drawing, &netlist, &own);

    let mut done = None;
    for way in [Way::Follow, Way::Labels] {
        let mut trial = drawing.clone();
        let laid = swaps.iter().all(|swap| match way {
            Way::Follow => follow(&mut trial, swap, &nets, ink),
            Way::Labels => {
                label(&mut trial, swap, &nets);
                true
            }
        });
        if laid && same_nets(&trial, &before, &swaps) {
            done = Some((trial, way));
            break;
        }
    }
    let (mut now, way) = done.ok_or(Refused::Nets)?;
    let mut said = report(&swaps, &info, definition, &netlist);
    said.labelled = way == Way::Labels && said.moved > 0;

    let numbers = numbers(&swaps);
    let new_info = details(drawing, &info, definition, &numbers);
    if new_info.prefix != info.prefix {
        said.renamed = Some(new_info.reference());
    }
    finish(&mut now, &swaps, group, &new_info, definition);
    for swapped in &mut now.swapped {
        if swapped
            .parts
            .iter()
            .all(|p| swaps.iter().any(|s| s.part == *p))
        {
            let pins = swapped.pins.iter();
            swapped.pins = pins.filter_map(|n| numbers.get(n).copied()).collect();
        }
    }
    net_trade::follow_names(&mut now, poured);
    now.set_footprint(part, &new_info.footprint);
    *drawing = now;
    Ok(said)
}

impl Swap {
    fn new_item(&self, old: usize) -> Option<usize> {
        self.pins.iter().find(|(o, _)| *o == old)?.1
    }

    fn at(&self, item: usize) -> ItemRef {
        ItemRef {
            part: self.part,
            item,
        }
    }

    fn old_pins(&self) -> impl Iterator<Item = ItemRef> + '_ {
        self.pins.iter().map(|(old, _)| self.at(*old))
    }

    fn old_place(&self, item: usize) -> Option<Place> {
        Some(Place {
            page: self.page,
            at: self.at(item),
            end: *self.was[item].points.first()?,
        })
    }

    fn new_place(&self, item: usize) -> Option<Place> {
        Some(Place {
            page: self.page,
            at: self.at(item),
            end: *self.items[item].points.first()?,
        })
    }

    /// How far old pin `old` moves to be new pin `new`.
    fn move_of(&self, old: usize, new: usize) -> Pt {
        end(&self.items[new]) - end(&self.was[old])
    }

    /// The new pins no old one matches.
    fn extra(&self) -> impl Iterator<Item = usize> + '_ {
        let taken: HashSet<usize> = self.pins.iter().filter_map(|(_, new)| *new).collect();
        pin_items(&self.items).filter(move |i| !taken.contains(i))
    }
}

fn is_pin(item: &Primitive) -> bool {
    item.kind == PrimitiveKind::Pin && !item.points.is_empty()
}

fn pin_items(items: &[Primitive]) -> impl Iterator<Item = usize> + '_ {
    let pins = items.iter().enumerate().filter(|(_, item)| is_pin(item));
    pins.map(|(i, _)| i)
}

fn end(pin: &Primitive) -> Pt {
    pin.points.first().copied().unwrap_or(Pt::ORIGIN)
}

/// Which way a pin points, out of its part.
fn out(pin: &Primitive) -> Pt {
    let out = (end(pin) - pin.pin_end()).unit();
    out.unwrap_or(Pt::new(1.0, 0.0))
}

fn name(pin: &Primitive) -> String {
    pin.text.trim().to_lowercase()
}

/// A pin's name, or nothing if it only says its number.
fn own_name(pin: &Primitive) -> String {
    let name = name(pin);
    if name == pin.number.to_string() || name == "~" {
        return String::new();
    }
    name
}

/// Which of `new`'s items each pin of `old` goes to: those of one name first
/// (of several, that with its number, then in order), then one sharing
/// part of its name, between slashes: that with its number, or the only one. By number are only pins with
/// no name in one of the parts, or every pin when the two parts have no name
/// in common; never a supply pin for one that isn't.
fn matches(old: &[Primitive], new: &[Primitive]) -> Vec<(usize, Option<usize>)> {
    let mut olds: Vec<usize> = pin_items(old).collect();
    let mut news: Vec<usize> = pin_items(new).collect();
    olds.sort_by_key(|&i| old[i].number);
    news.sort_by_key(|&i| new[i].number);
    let mut to: BTreeMap<usize, usize> = BTreeMap::new();
    let pair = |to: &mut BTreeMap<usize, usize>, fits: &dyn Fn(&Primitive, &Primitive) -> bool| {
        for &o in &olds {
            if to.contains_key(&o) {
                continue;
            }
            let free = |n: &&usize| !to.values().any(|taken| taken == *n);
            let found = news.iter().filter(free).find(|n| fits(&old[o], &new[**n]));
            if let Some(&n) = found {
                to.insert(o, n);
            }
        }
    };
    let same = |a: &Primitive, b: &Primitive| !own_name(a).is_empty() && own_name(a) == own_name(b);
    pair(&mut to, &|a, b| same(a, b) && a.number == b.number);
    pair(&mut to, &same);

    let words = |pin: &Primitive| -> Vec<String> {
        let name = own_name(pin);
        let words = name.split('/').map(|w| w.trim().to_string());
        words.filter(|w| !w.is_empty()).collect()
    };
    let share = |a: &Primitive, b: &Primitive| {
        let b = words(b);
        words(a).iter().any(|w| b.contains(w))
    };
    pair(&mut to, &|a, b| a.number == b.number && share(a, b));
    let left_old: Vec<usize> = olds
        .iter()
        .copied()
        .filter(|o| !to.contains_key(o))
        .collect();
    let taken: HashSet<usize> = to.values().copied().collect();
    let left_new: Vec<usize> = news
        .iter()
        .copied()
        .filter(|n| !taken.contains(n))
        .collect();
    for &o in &left_old {
        let mut found = left_new.iter().filter(|n| share(&old[o], &new[**n]));
        let (Some(&n), None) = (found.next(), found.next()) else {
            continue;
        };
        if left_old
            .iter()
            .filter(|o| share(&old[**o], &new[n]))
            .count()
            == 1
        {
            to.insert(o, n);
        }
    }

    let strangers = to.is_empty();
    pair(&mut to, &|a, b| {
        let unnamed = own_name(a).is_empty() || own_name(b).is_empty();
        a.number == b.number && (unnamed || strangers) && !clash(a, b)
    });
    olds.sort_unstable();
    olds.into_iter().map(|o| (o, to.get(&o).copied())).collect()
}

/// Whether one of the pins is a supply or ground and the other known not to be.
fn clash(a: &Primitive, b: &Primitive) -> bool {
    let kind = |pin: &Primitive| match pin.pin_type {
        None | Some(PinType::Passive) => None,
        Some(PinType::Power) => Some(1),
        Some(PinType::Ground) => Some(2),
        Some(_) => Some(0),
    };
    matches!((kind(a), kind(b)), (Some(a), Some(b)) if a != b)
}

/// What each placed unit of `group` becomes.
fn swaps_of(
    drawing: &Drawing,
    group: Uuid,
    path: &str,
    definition: &Part,
    netlist: &Netlist,
) -> Result<Vec<Swap>, Refused> {
    // A plain resistor's ends may have been swapped on the sheet.
    let ends = crate::swaps::same_ends(drawing, group);
    let mut swaps = Vec::new();
    for (index, page) in drawing.pages.iter().enumerate() {
        for part in page.parts.iter().filter(|p| group_id(p) == group) {
            let number = crate::units::number(part);
            if number > definition.unit_count() {
                let has = definition.unit_count();
                return Err(Refused::Units { has });
            }
            let turned = match &part.link {
                Some(link) => LibraryLink {
                    path: path.to_string(),
                    revision: None,
                    ..link.clone()
                },
                None => LibraryLink::new(path, part.reference_point()),
            };
            let source = definition.unit_items(number);
            let mut items: Vec<_> = source.iter().map(|item| turned.apply(item)).collect();
            if ends {
                crate::swaps::keep_swaps(&part.items, &mut items);
            }
            let mut swap = Swap {
                page: index,
                part: part.id,
                link: turned,
                pins: matches(&part.items, &items),
                was: part.items.clone(),
                items,
            };
            let by = best_place(&swap, netlist);
            swap.link.move_by(by);
            for item in &mut swap.items {
                item.move_by(by);
            }
            swaps.push(swap);
        }
    }
    if swaps.is_empty() {
        return Err(Refused::NoPart);
    }
    Ok(swaps)
}

/// How far to move the new symbol so the fewest wired pins move: not at all
/// if that's as good.
fn best_place(swap: &Swap, netlist: &Netlist) -> Pt {
    let wired = |old: usize| netlist.net_of.contains_key(&swap.at(old));
    let moves: Vec<Pt> = swap
        .pins
        .iter()
        .filter(|(old, _)| wired(*old))
        .filter_map(|&(old, new)| Some(swap.move_of(old, new?)))
        .collect();
    let still = |by: Pt| moves.iter().filter(|m| net_trade::near(**m, -by)).count();
    let mut best = (still(Pt::ORIGIN), Pt::ORIGIN);
    for &m in &moves {
        let by = -m;
        let count = still(by);
        let nearer = by.distance(Pt::ORIGIN) < best.1.distance(Pt::ORIGIN) - 1e-6;
        if count > best.0 || (count == best.0 && nearer) {
            best = (count, by);
        }
    }
    best.1
}

/// The name and look of the net each wired pin of `swaps` is on, by its old
/// item, with a name made up for a net without one. Not a pin on a wire that
/// runs to nothing.
fn joined(drawing: &Drawing, netlist: &Netlist, swaps: &[Swap]) -> HashMap<ItemRef, Joined> {
    let mut made: HashMap<usize, String> = HashMap::new();
    let mut count = 0;
    let mut out = HashMap::new();
    for r in swaps.iter().flat_map(Swap::old_pins) {
        let Some(&index) = netlist.net_of.get(&r) else {
            continue;
        };
        let net = &netlist.nets[index];
        if !net.is_named && net.pins.len() < 2 {
            continue;
        }
        let name = if net.is_named {
            net.name.clone()
        } else if let Some(name) = made.get(&index) {
            name.clone()
        } else {
            let name = loop {
                count += 1;
                let name = format!("NET{count}");
                if !drawing.has_net_label(&name) && !drawing.nets.contains_key(&name) {
                    break name;
                }
            };
            made.insert(index, name.clone());
            name
        };
        let style = label_style(drawing, &name);
        out.insert(r, Joined { name, style });
    }
    out
}

/// What a pin is joined to.
struct Link {
    /// The pins on its net, with itself.
    pins: Vec<ItemRef>,
    name: Option<String>,
    /// Whether the net joined pins, counting those left out: cut in two, it
    /// may get a name.
    joins: bool,
}

type Links = HashMap<ItemRef, std::rc::Rc<Link>>;

/// Each pin's net, the pins called what `rename` says (`None` leaves one out).
fn links(netlist: &Netlist, rename: impl Fn(ItemRef) -> Option<ItemRef>) -> Links {
    let mut out = Links::new();
    for net in &netlist.nets {
        let mut pins: Vec<ItemRef> = net.pins.iter().filter_map(|r| rename(*r)).collect();
        pins.sort_by_key(|r| (r.part, r.item));
        let link = std::rc::Rc::new(Link {
            pins,
            name: net.is_named.then(|| net.name.clone()),
            joins: net.pins.len() > 1,
        });
        for r in &link.pins {
            out.insert(*r, link.clone());
        }
    }
    out
}

/// Whether every pin of `now` is joined to just what it was `before`, and the
/// new part's extra pins to nothing. A net of several may
/// have got a name.
fn same_nets(now: &Drawing, before: &Links, swaps: &[Swap]) -> bool {
    let netlist = Netlist::new(now);
    let after = links(&netlist, Some);
    let extra: HashSet<ItemRef> = swaps
        .iter()
        .flat_map(|swap| swap.extra().map(|item| swap.at(item)))
        .collect();
    let bare = |r: &ItemRef| {
        netlist.net_of.get(r).is_none_or(|&index| {
            let net = &netlist.nets[index];
            net.wires.is_empty()
                && net.labels.is_empty()
                && net.pins.iter().all(|p| extra.contains(p))
        })
    };
    let same = |r: &ItemRef| match (before.get(r), after.get(r)) {
        (Some(was), Some(is)) => {
            was.pins == is.pins && (was.name == is.name || (was.name.is_none() && was.joins))
        }
        // On a wire only before or after: all right if it ran to nothing.
        (Some(one), None) | (None, Some(one)) => one.pins.len() < 2 && one.name.is_none(),
        (None, None) => true,
    };
    extra.iter().all(bare)
        && before.keys().all(same)
        && after.keys().filter(|r| !extra.contains(r)).all(same)
}

/// Whether everything drawn at the end of the pin at `place` is wires and
/// labels for it alone, each a part of its own, so they can go where it goes.
fn tail(page: &Page, place: &Place) -> Option<Vec<Uuid>> {
    net_trade::own_labels(page, place)?;
    let reached = net_trade::reach(page, place.end);
    let others = reached.into_iter().filter(|r| *r != place.at);
    others
        .map(|r| {
            let part = page.parts.iter().find(|p| p.id == r.part)?;
            (part.items.len() == 1).then_some(r.part)
        })
        .collect()
}

/// The look of the label the pin at `place` has of its own.
fn own_style(page: &Page, place: &Place) -> Option<NetStyle> {
    let labels = net_trade::own_labels(page, place)?;
    net_trade::item(page, *labels.first()?)?.net_style
}

/// Put the new symbol in, the wires of pins that move following them. A pin's
/// own labels go along, laid afresh if it points another way now. False if a
/// wire had no way.
fn follow(
    drawing: &mut Drawing,
    swap: &Swap,
    nets: &HashMap<ItemRef, Joined>,
    (width, color): (f64, RGBA),
) -> bool {
    let page = &mut drawing.pages[swap.page];
    let ends: Vec<Pt> = pin_items(&swap.items)
        .map(|i| end(&swap.items[i]))
        .collect();
    let mut cuts = Vec::new();
    let mut carried: Vec<Part> = Vec::new();
    let mut afresh: Vec<(usize, Joined)> = Vec::new();
    for &(old, new) in &swap.pins {
        let Some(place) = swap.old_place(old) else {
            continue;
        };
        let net = nets.get(&swap.at(old));
        let Some(new) = new else {
            // What a pin with no match leaves hangs loose, unless a new pin
            // would join it.
            if ends.iter().any(|e| net_trade::near(*e, place.end)) {
                cuts.extend(let_go(page, &place, net));
            }
            continue;
        };
        let d = swap.move_of(old, new);
        let Some(net) = net.filter(|_| !net_trade::near(d, Pt::ORIGIN)) else {
            continue;
        };
        let Some(tail) = tail(page, &place) else {
            continue;
        };
        let turned = out(&swap.was[old]).distance(out(&swap.items[new])) > 1e-6;
        let style = own_style(page, &place).unwrap_or(net.style);
        let (going, staying) = std::mem::take(&mut page.parts)
            .into_iter()
            .partition(|p: &Part| tail.contains(&p.id));
        page.parts = staying;
        if turned {
            let name = net.name.clone();
            afresh.push((new, Joined { name, style }));
        } else {
            carried.extend(going.into_iter().map(|mut part: Part| {
                part.move_by(d);
                part
            }));
        }
    }

    // Each pin a part of its own while they move, each its own way.
    let mut moves: HashMap<Uuid, Pt> = HashMap::new();
    let mut pins: Vec<(Uuid, usize)> = Vec::new();
    for &(old, new) in &swap.pins {
        let Some(new) = new else { continue };
        let pin = Part::new(vec![swap.was[old].clone()], None);
        let d = swap.move_of(old, new);
        if !net_trade::near(d, Pt::ORIGIN) {
            moves.insert(pin.id, d);
        }
        pins.push((pin.id, new));
        page.parts.push(pin);
    }
    let bodies = swap.items.iter().filter(|item| !is_pin(item)).cloned();
    set_items(page, swap.part, bodies.collect());
    let moving: HashSet<Uuid> = moves.keys().copied().collect();
    let mut follow = Follow::begin(page, &moving);
    // What else is there now, for the wires to keep off.
    let extra: Vec<Part> = swap
        .extra()
        .map(|i| Part::new(vec![swap.items[i].clone()], None))
        .collect();
    let mut stand_ins: HashSet<Uuid> = extra.iter().map(|p| p.id).collect();
    page.parts.extend(extra);
    page.parts.extend(carried);
    follow.move_each(page, &moves, width, color);
    follow.finish(page, &moving, 0.0, width, color);

    let arrived = pins.iter().all(|(id, new)| {
        let pin = page.parts.iter().find(|p| p.id == *id);
        pin.is_some_and(|p| net_trade::near(end(&p.items[0]), end(&swap.items[*new])))
    });
    stand_ins.extend(pins.iter().map(|(id, _)| *id));
    page.parts.retain(|p| !stand_ins.contains(&p.id));
    set_items(page, swap.part, swap.items.clone());
    if !arrived {
        return false;
    }
    for (new, net) in afresh {
        if let Some(place) = swap.new_place(new) {
            net_trade::join(page, &place, &net, &[]);
        }
    }
    label_cuts(page, cuts);
    true
}

/// Put the new symbol in, cutting the pins that move free of their wires and
/// joining them again by net labels.
fn label(drawing: &mut Drawing, swap: &Swap, nets: &HashMap<ItemRef, Joined>) {
    let page = &mut drawing.pages[swap.page];
    let mut cuts = Vec::new();
    let mut joins: Vec<(usize, Joined)> = Vec::new();
    for &(old, new) in &swap.pins {
        let Some(place) = swap.old_place(old) else {
            continue;
        };
        if new.is_some_and(|new| net_trade::near(swap.move_of(old, new), Pt::ORIGIN)) {
            continue;
        }
        let net = nets.get(&swap.at(old));
        let style = own_style(page, &place);
        cuts.extend(let_go(page, &place, net));
        if let (Some(new), Some(net)) = (new, net) {
            let style = style.unwrap_or(net.style);
            let name = net.name.clone();
            joins.push((new, Joined { name, style }));
        }
    }
    set_items(page, swap.part, swap.items.clone());
    for (new, net) in joins {
        if let Some(place) = swap.new_place(new) {
            net_trade::join(page, &place, &net, &[]);
        }
    }
    label_cuts(page, cuts);
}

/// Free what the pin at `place` is joined to of it: its own wires and labels
/// go, and others are cut back. What's cut, with the net's name for it: `net`
/// is none for wires that run to nothing.
fn let_go(page: &mut Page, place: &Place, net: Option<&Joined>) -> Vec<(Cut, String, NetStyle)> {
    let shared = net.filter(|_| net_trade::own_labels(page, place).is_none());
    let Some(net) = shared else {
        let reached = net_trade::reach(page, place.end).into_iter();
        let going: Vec<ItemRef> = reached.filter(|r| *r != place.at).collect();
        net_trade::remove(page, &going);
        return Vec::new();
    };
    let mut cuts = net_trade::cut_free(page, place, net, None);
    // Another pin right on it.
    let touching = net_trade::reach(page, place.end);
    if touching.iter().any(|r| r.part != place.at.part) {
        let back = net_trade::item(page, place.at).map(|pin| -out(pin));
        cuts.push(Cut {
            at: place.end,
            back: back.unwrap_or(Pt::new(1.0, 0.0)),
        });
    }
    let named = |cut| (cut, net.name.clone(), net.style);
    cuts.into_iter().map(named).collect()
}

/// Label what was cut, where there's still something there.
fn label_cuts(page: &mut Page, cuts: Vec<(Cut, String, NetStyle)>) {
    for (cut, name, style) in cuts {
        if !net_trade::reach(page, cut.at).is_empty() {
            net_trade::label_cut(page, cut, &Joined { name, style });
        }
    }
}

fn set_items(page: &mut Page, id: Uuid, items: Vec<Primitive>) {
    if let Some(part) = page.parts.iter_mut().find(|p| p.id == id) {
        part.items = items;
    }
}

/// Which new pin number each old one is.
fn numbers(swaps: &[Swap]) -> HashMap<i32, i32> {
    let mut out = HashMap::new();
    for swap in swaps {
        for &(old, new) in &swap.pins {
            if let Some(new) = new {
                let number = swap.items[new].number;
                out.entry(swap.was[old].number).or_insert(number);
            }
        }
    }
    out
}

/// `sets` of pins by their new numbers, without those that have none.
fn renumbered(sets: &[Vec<i32>], numbers: &HashMap<i32, i32>) -> Vec<Vec<i32>> {
    let sets = sets.iter().map(|set| {
        let mut set: Vec<i32> = set.iter().filter_map(|n| numbers.get(n).copied()).collect();
        set.sort_unstable();
        set.dedup();
        set
    });
    sets.filter(|set: &Vec<i32>| !set.is_empty()).collect()
}

/// The details of the part `was`, now `definition`.
fn details(
    drawing: &Drawing,
    was: &PartInfo,
    definition: &Part,
    numbers: &HashMap<i32, i32>,
) -> PartInfo {
    let mut info = definition.info.clone().unwrap_or_default();
    if info.prefix.is_empty() || info.prefix.eq_ignore_ascii_case(&was.prefix) {
        info.prefix = was.prefix.clone();
        info.index = was.index;
        // Another size of resistor is still 4.7 kΩ.
        let passive = ["R", "C", "L"]
            .iter()
            .any(|p| was.prefix.eq_ignore_ascii_case(p));
        if (passive && !was.value.trim().is_empty()) || info.value.trim().is_empty() {
            info.value = was.value.clone();
        }
    } else {
        let used = drawing.used_indices();
        let taken = used.get(&info.prefix.to_uppercase());
        info.index = was
            .index
            .and_then(|_| (1..).find(|n| taken.is_none_or(|taken| !taken.contains(n))));
    }
    let kept = renumbered(&was.swaps, numbers);
    if !kept.is_empty() {
        info.swaps = kept;
    }
    info
}

/// The part's details, unit and labels, and the drawing's records of it.
fn finish(drawing: &mut Drawing, swaps: &[Swap], group: Uuid, info: &PartInfo, definition: &Part) {
    let mut now_group = group;
    for swap in swaps {
        let page = &mut drawing.pages[swap.page];
        let Some(part) = page.parts.iter_mut().find(|p| p.id == swap.part) else {
            continue;
        };
        for &(old, new) in &swap.pins {
            if let Some(new) = new {
                if swap.was[old].no_connect == Some(true) {
                    part.items[new].no_connect = Some(true);
                }
            }
        }
        part.info = Some(info.clone());
        part.link = Some(swap.link.clone());
        part.grouped_from.clear();
        part.grouped_placements.clear();
        let number = crate::units::number(part);
        part.unit = definition.is_multi_unit().then(|| Unit {
            group,
            number: number as u8,
            count: definition.unit_count() as u8,
            name: definition.unit_name(number),
        });
        now_group = group_id(part);
        // The labels it showed, it shows.
        for field in LabelField::ALL {
            let shown = swap
                .was
                .iter()
                .any(|i| i.field == Some(field) && !i.is_hidden());
            part.set_label(field, shown);
        }
        part.sync_labels();
        crate::label_place::tidy(page, swap.part);
    }
    if now_group != group {
        rename_group(drawing, group, now_group);
    }
}

/// A part of one unit goes by its own id, one of several by its units'.
fn rename_group(drawing: &mut Drawing, was: Uuid, now: Uuid) {
    let boards = drawing.pages.iter_mut().filter_map(|p| p.board.as_mut());
    for placement in boards.flat_map(|b| b.placements.iter_mut()) {
        if placement.group == Some(was) {
            placement.group = Some(now);
        }
    }
    for id in drawing.unpaired.iter_mut().flatten() {
        if *id == was {
            *id = now;
        }
    }
    for variant in &mut drawing.variants {
        if let Some(part) = variant.parts.remove(&was) {
            variant.parts.insert(now, part);
        }
    }
}

fn report(swaps: &[Swap], info: &PartInfo, definition: &Part, netlist: &Netlist) -> Changed {
    let mut said = Changed::default();
    let called = |pin: &Primitive| match pin.text.trim() {
        "" => pin.number.to_string(),
        name => format!("{} {name}", pin.number),
    };
    for swap in swaps {
        // A net as drawn, by its number; not a pin on a wire to nothing.
        let net = |old: usize| {
            let index = *netlist.net_of.get(&swap.at(old))?;
            let net = &netlist.nets[index];
            (net.is_named || net.pins.len() > 1).then_some(index)
        };
        for &(old, new) in &swap.pins {
            said.pins += 1;
            let was = &swap.was[old];
            let Some(new) = new else {
                // One of several grounds is no loss when another's still there.
                let another = swap.pins.iter().any(|&(o, new)| {
                    new.is_some() && name(&swap.was[o]) == name(was) && net(o) == net(old)
                });
                let wired = net(old).is_some() && !another;
                let swaps = info.swaps.iter().flatten().any(|n| *n == was.number);
                if wired || swaps {
                    let pin = called(was);
                    said.lost.push(Lost { pin, wired, swaps });
                }
                continue;
            };
            said.matched += 1;
            let is = &swap.items[new];
            let (a, b) = (own_name(was), own_name(is));
            let share = a
                .split('/')
                .any(|w| b.split('/').any(|v| v.trim() == w.trim()));
            if !a.is_empty() && !b.is_empty() && !share {
                said.by_number.push((called(was), called(is)));
            }
            let moves = !net_trade::near(swap.move_of(old, new), Pt::ORIGIN);
            said.moved += usize::from(moves && net(old).is_some());
        }
    }
    let new = definition.info.clone().unwrap_or_default();
    let own = info.fields.iter().filter(|f| !f.value.trim().is_empty());
    let gone = own.filter(|f| new.field(&f.name).is_none());
    said.fields = gone.map(|f| f.name.clone()).collect();
    said
}

#[cfg(test)]
mod tests;
