//! Two pins of a part trading nets on the sheet, for a pin swap (see
//! [`crate::swaps`]): the part stays as it's drawn, and what each pin was
//! joined to goes to the other.
//!
//! - A pin with labels of its own (on it, or on wires that reach no other
//!   pin) keeps its wires; its labels take the other net's name and look.
//! - A pin wired to other pins is cut free of the wires, and joins its new
//!   net by a label ([`connect_pin_by`]). What it was cut from gets a label
//!   too, for the other pin to join it by; a net with no name is given one
//!   ([`Drawing::free_net_name`]).
//! - A pin joined to nothing gets a label, and the other is left open.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::geometry::{path_length, Pt};
use crate::model::{Drawing, NetStyle, Page, Part, Primitive, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist, TOLERANCE};
use crate::pin_net::{connect_pin_by, label_at, label_style, STUB};
use crate::primitive::Extent;
use crate::units::group_id;
use crate::GRID_PITCH;

/// Where a pin is: its page, placed part and item there.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub page: usize,
    pub at: ItemRef,
    pub end: Pt,
}

/// What a pin is joined to.
pub(crate) struct Joined {
    /// The net's name, one made up for it if it had none.
    pub name: String,
    pub style: NetStyle,
}

/// The pins of physical part `group` whose nets can be traded: each drawn
/// once, its end on no other pin (there'd be no wire between to cut), and
/// on it no two labels with different names.
pub(crate) fn free_pins(drawing: &Drawing, group: Uuid) -> HashSet<i32> {
    let mut out = HashSet::new();
    let mut twice = HashSet::new();
    for page in &drawing.pages {
        for part in page.parts.iter().filter(|p| group_id(p) == group) {
            for (item, pin) in part.items.iter().enumerate() {
                if pin.kind != PrimitiveKind::Pin {
                    continue;
                }
                let me = ItemRef {
                    part: part.id,
                    item,
                };
                let alone = pin.points.first().is_some_and(|&end| alone(page, me, end));
                if !alone || !out.insert(pin.number) {
                    twice.insert(pin.number);
                }
            }
        }
    }
    out.retain(|n| !twice.contains(n));
    out
}

fn alone(page: &Page, me: ItemRef, end: Pt) -> bool {
    let mut name: Option<&str> = None;
    for (r, item) in items(page) {
        let there = item.points.first().is_some_and(|p| near(*p, end));
        match item.kind {
            PrimitiveKind::Pin if there && r != me => return false,
            PrimitiveKind::NetLabel if there && !item.text.trim().is_empty() => {
                let text = item.text.trim();
                if name.replace(text).is_some_and(|before| before != text) {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// Trade the nets of pins `a` and `b` of physical part `group`. Returns
/// whether it did: not when they're on one net already, or either isn't
/// one of [`free_pins`].
pub(crate) fn trade(drawing: &mut Drawing, group: Uuid, a: i32, b: i32) -> bool {
    let free = free_pins(drawing, group);
    if a == b || !free.contains(&a) || !free.contains(&b) {
        return false;
    }
    let (Some(pa), Some(pb)) = (place(drawing, group, a), place(drawing, group, b)) else {
        return false;
    };
    let netlist = Netlist::new(drawing);
    let net = |p: &Place| {
        let index = *netlist.net_of.get(&p.at)?;
        let net = &netlist.nets[index];
        (net.is_named || net.pins.len() > 1).then_some(index)
    };
    let (na, nb) = (net(&pa), net(&pb));
    if na == nb {
        return false;
    }
    let poured = pours_on_unnamed(drawing, &netlist, &[pa.at, pb.at]);
    let mut taken = None;
    let mut joined = |drawing: &Drawing, p: &Place, net: Option<usize>| {
        let net = &netlist.nets[net?];
        let page = &drawing.pages[p.page];
        // The label on the pin itself first: the others may join it
        // through the pin alone.
        let reached = reach(page, p.end);
        let labels = reached.iter().filter_map(|r| item(page, *r));
        let mut labels: Vec<&Primitive> = labels.filter(|i| is_label(i)).collect();
        labels.sort_by(|x, y| {
            let far = |l: &Primitive| l.points[0].distance(p.end);
            far(x).total_cmp(&far(y))
        });
        let on_pin = labels.first().filter(|l| near(l.points[0], p.end));
        let name = match on_pin {
            Some(label) => label.text.trim().to_string(),
            None if net.is_named => net.name.clone(),
            None => {
                let name = free_name(drawing, taken.as_deref());
                taken = Some(name.clone());
                name
            }
        };
        let own = labels.iter().find(|l| l.text.trim() == name);
        let style = match own {
            Some(label) => label.net_style.unwrap_or(NetStyle::Label),
            None => label_style(drawing, &name),
        };
        Some(Joined { name, style })
    };
    let ja = joined(drawing, &pa, na);
    let jb = joined(drawing, &pb, nb);

    // Each pin freed of its net and joined to the other's; what it was cut
    // from labelled last, clear of the pins' new labels.
    let bare = [&pa, &pb].map(|p| !has_wire(&drawing.pages[p.page], p.end));
    let mut cut = Vec::new();
    for (p, was, now, other_bare) in [(&pa, &ja, &jb, bare[1]), (&pb, &jb, &ja, bare[0])] {
        let page = &mut drawing.pages[p.page];
        let free = match (own_labels(page, p), now) {
            (Some(labels), Some(now)) => {
                relabel(page, &labels, now);
                continue;
            }
            (Some(labels), None) => {
                // Its wires stay, for a pin that had some too.
                let mut going = labels;
                if other_bare {
                    let wires = reach(page, p.end).into_iter();
                    going.extend(wires.filter(|r| is_wire(page, *r)));
                }
                remove(page, &going);
                Vec::new()
            }
            (None, now) => match was {
                Some(was) => cut_free(page, p, was, now.as_ref()),
                None => Vec::new(),
            },
        };
        if let Some(now) = now {
            let labels = was.iter().flat_map(|was| {
                let label = |c: &Cut| label_at(c.at, &was.name, was.style, c.back);
                free.iter().map(label)
            });
            join(page, p, now, &labels.collect::<Vec<_>>());
        }
        if let Some(was) = was {
            cut.extend(free.into_iter().map(|end| (p.page, end, was)));
        }
    }
    for (page, end, was) in cut {
        label_cut(&mut drawing.pages[page], end, was);
    }

    // A mark that a pin's left open on purpose goes with being open.
    let mark = |p: &Place| item(&drawing.pages[p.page], p.at).and_then(|i| i.no_connect);
    let (ma, mb) = (mark(&pa), mark(&pb));
    for (p, mark) in [(&pa, mb), (&pb, ma)] {
        if let Some(pin) = item_mut(&mut drawing.pages[p.page], p.at) {
            pin.no_connect = mark;
        }
    }
    follow_names(drawing, poured);
    true
}

pub(crate) fn near(a: Pt, b: Pt) -> bool {
    a.distance(b) < TOLERANCE
}

pub(crate) fn is_label(item: &Primitive) -> bool {
    item.kind == PrimitiveKind::NetLabel && !item.points.is_empty() && !item.text.trim().is_empty()
}

fn items(page: &Page) -> impl Iterator<Item = (ItemRef, &Primitive)> {
    page.parts.iter().flat_map(|part| {
        let r = move |item| ItemRef {
            part: part.id,
            item,
        };
        part.items.iter().enumerate().map(move |(i, it)| (r(i), it))
    })
}

pub(crate) fn item(page: &Page, r: ItemRef) -> Option<&Primitive> {
    let part = page.parts.iter().find(|p| p.id == r.part)?;
    part.items.get(r.item)
}

fn item_mut(page: &mut Page, r: ItemRef) -> Option<&mut Primitive> {
    let part = page.parts.iter_mut().find(|p| p.id == r.part)?;
    part.items.get_mut(r.item)
}

fn is_wire(page: &Page, r: ItemRef) -> bool {
    item(page, r).is_some_and(|i| i.kind == PrimitiveKind::Wire)
}

fn place(drawing: &Drawing, group: Uuid, number: i32) -> Option<Place> {
    drawing.pages.iter().enumerate().find_map(|(page, on)| {
        let mut own = on.parts.iter().filter(|p| group_id(p) == group);
        own.find_map(|part| {
            let is = |i: &Primitive| i.kind == PrimitiveKind::Pin && i.number == number;
            let item = part.items.iter().position(is)?;
            let at = ItemRef {
                part: part.id,
                item,
            };
            let end = *part.items[item].points.first()?;
            Some(Place { page, at, end })
        })
    })
}

/// A name no label has, nor `taken`.
fn free_name(drawing: &Drawing, taken: Option<&str>) -> String {
    let name = drawing.free_net_name();
    if taken != Some(name.as_str()) {
        return name;
    }
    (1..)
        .map(|n| format!("NET{n}"))
        .find(|name| {
            taken != Some(name.as_str())
                && !drawing.has_net_label(name)
                && !drawing.nets.contains_key(name)
        })
        .unwrap_or_default()
}

/// The wires, labels and pins on `page` joined to the point `from` by what's
/// drawn (not by names), as [`Netlist`] joins them.
pub(crate) fn reach(page: &Page, from: Pt) -> Vec<ItemRef> {
    let all: Vec<(ItemRef, &Primitive)> = items(page)
        .filter(|(_, i)| match i.kind {
            PrimitiveKind::Wire => i.points.len() >= 2,
            PrimitiveKind::Pin | PrimitiveKind::NetLabel => !i.points.is_empty(),
            _ => false,
        })
        .collect();
    let ends = |i: &Primitive| match i.kind {
        PrimitiveKind::Wire => i.points.clone(),
        _ => vec![i.points[0]],
    };
    let on = |p: Pt, i: &Primitive| match i.kind {
        PrimitiveKind::Wire => Netlist::is_on(p, &i.points),
        _ => near(p, i.points[0]),
    };
    let mut left: Vec<usize> = (0..all.len()).collect();
    let mut out = Vec::new();
    let mut next = Vec::new();
    left.retain(|&i| {
        let touches = on(from, all[i].1);
        if touches {
            next.push(i);
        }
        !touches
    });
    while let Some(k) = next.pop() {
        let (r, one) = all[k];
        out.push(r);
        let points = ends(one);
        left.retain(|&i| {
            let two = all[i].1;
            let touches =
                points.iter().any(|p| on(*p, two)) || ends(two).iter().any(|p| on(*p, one));
            if touches {
                next.push(i);
            }
            !touches
        });
    }
    out
}

fn has_wire(page: &Page, at: Pt) -> bool {
    reach(page, at).into_iter().any(|r| is_wire(page, r))
}

/// The labels that name the net of the pin at `p` for it alone: all with
/// one name, and no other pin on the wires they're on.
pub(crate) fn own_labels(page: &Page, p: &Place) -> Option<Vec<ItemRef>> {
    let mut labels = Vec::new();
    let mut name: Option<&str> = None;
    for r in reach(page, p.end) {
        let it = item(page, r)?;
        if it.kind == PrimitiveKind::Pin && r != p.at {
            return None;
        }
        if is_label(it) {
            let text = it.text.trim();
            if name.replace(text).is_some_and(|before| before != text) {
                return None;
            }
            labels.push(r);
        }
    }
    (!labels.is_empty()).then_some(labels)
}

/// Give `labels` another net's name, and its look if it's drawn otherwise.
fn relabel(page: &mut Page, labels: &[ItemRef], to: &Joined) {
    for &r in labels {
        let Some(&at) = item(page, r).and_then(|l| l.points.first()) else {
            continue;
        };
        let out = way_out(page, at);
        let Some(label) = item_mut(page, r) else {
            continue;
        };
        label.text = to.name.clone();
        if label.net_style.unwrap_or(NetStyle::Label) != to.style {
            label.angle = label_at(at, &to.name, to.style, out).angle;
            label.net_style = Some(to.style);
        }
    }
}

/// The way on from the end at `at` of the wire or pin there.
fn way_out(page: &Page, at: Pt) -> Pt {
    let wire = items(page)
        .filter(|(_, i)| i.kind == PrimitiveKind::Wire)
        .find_map(|(_, i)| {
            let points = &i.points;
            let last = points.len().checked_sub(1)?;
            let from = |end: usize, mut rest: Box<dyn Iterator<Item = &Pt> + '_>| {
                near(points[end], at)
                    .then(|| rest.find(|p| !near(**p, at)))
                    .flatten()
                    .copied()
            };
            from(0, Box::new(points.iter())).or_else(|| from(last, Box::new(points.iter().rev())))
        });
    let pin = || {
        items(page)
            .filter(|(_, i)| i.kind == PrimitiveKind::Pin)
            .find(|(_, i)| i.points.first().is_some_and(|p| near(*p, at)))
            .map(|(_, i)| i.pin_end())
    };
    wire.or_else(pin)
        .and_then(|from| (at - from).unit())
        .unwrap_or(Pt::new(1.0, 0.0))
}

/// Take items off the page, and the parts left with nothing.
pub(crate) fn remove(page: &mut Page, going: &[ItemRef]) {
    for part in page.parts.iter_mut() {
        if !going.iter().any(|r| r.part == part.id) {
            continue;
        }
        let mut index = 0;
        let id = part.id;
        part.items.retain(|_| {
            let r = ItemRef {
                part: id,
                item: index,
            };
            index += 1;
            !going.contains(&r)
        });
    }
    page.parts
        .retain(|p| !p.items.is_empty() || !going.iter().any(|r| r.part == p.id));
}

/// Join the pin at `p`, joined to nothing but perhaps a wire that ends
/// nowhere, to `net`, its label clear of `labels` still to come if it can be.
pub(crate) fn join(page: &mut Page, p: &Place, net: &Joined, labels: &[Primitive]) {
    // At the loose end of its wire, if it has one.
    let reached = reach(page, p.end);
    let wires = reached.iter().filter(|r| is_wire(page, **r));
    let ends = wires.filter_map(|r| item(page, *r)).flat_map(|w| {
        [w.points.first(), w.points.last()]
            .into_iter()
            .flatten()
            .copied()
    });
    let far = ends.max_by(|a, b| a.distance(p.end).total_cmp(&b.distance(p.end)));
    if let Some(at) = far {
        let out = way_out(page, at);
        let label = label_at(at, &net.name, net.style, out);
        page.parts.push(Part::new(vec![label], None));
        return;
    }
    // Else a short wire out of it, if that touches nothing.
    let Some(pin) = item(page, p.at) else {
        return;
    };
    let out = (p.end - pin.pin_end()).unit().unwrap_or(Pt::new(1.0, 0.0));
    let steps = [STUB, 1.0].into_iter().find(|steps| {
        let stub = [p.end, p.end + out * (steps * GRID_PITCH)];
        let label = label_at(stub[1], &net.name, net.style, out);
        !labels.iter().any(|l| overlap(l, &label))
            && !items(page).any(|(r, i)| match i.kind {
                PrimitiveKind::Wire => {
                    Netlist::is_on(stub[1], &i.points)
                        || i.points.iter().any(|q| Netlist::is_on(*q, &stub))
                }
                PrimitiveKind::Pin | PrimitiveKind::NetLabel if r != p.at => {
                    i.points.first().is_some_and(|q| Netlist::is_on(*q, &stub))
                }
                _ => false,
            })
    });
    let steps = steps.unwrap_or(0.0);
    connect_pin_by(page, p.at.part, p.at.item, &net.name, net.style, steps);
}

/// Where a wire was cut: its new end (or the pin or wire it ran to), and
/// the way from there back to the pin it was cut from.
pub(crate) struct Cut {
    pub at: Pt,
    pub back: Pt,
}

/// Cut the pin at `p` free of the wires on it, back as far as leaves room
/// for a label on each side (`was` theirs, `now` the pin's), or to the first
/// thing they join. Returns where they end now.
pub(crate) fn cut_free(page: &mut Page, p: &Place, was: &Joined, now: Option<&Joined>) -> Vec<Cut> {
    let long = |net: &Joined| {
        let r = label_at(Pt::ORIGIN, &net.name, net.style, Pt::new(1.0, 0.0)).bounds();
        r.w
    };
    let room = STUB * GRID_PITCH + long(was) + now.map_or(0.0, long) + GRID_PITCH;
    let room = (room / GRID_PITCH).ceil() * GRID_PITCH;
    let reached = reach(page, p.end);
    let mut going = Vec::new();
    let mut new = Vec::new();
    let mut ends = Vec::new();
    for &r in &reached {
        let Some(it) = item(page, r) else { continue };
        let touches = match it.kind {
            PrimitiveKind::Wire => Netlist::is_on(p.end, &it.points),
            PrimitiveKind::NetLabel => near(it.points[0], p.end),
            _ => false,
        };
        if !touches {
            continue;
        }
        going.push(r);
        if it.kind != PrimitiveKind::Wire {
            continue;
        }
        for half in halves(&it.points, p.end) {
            // The first thing on it past the pin.
            let others = reached.iter().filter(|o| **o != r && **o != p.at);
            let first = others
                .filter_map(|o| item(page, *o))
                .flat_map(|o| meetings(&half, o))
                .filter(|t| *t > TOLERANCE)
                .min_by(f64::total_cmp);
            let Some(first) = first else {
                continue; // It ran to nothing.
            };
            let (gone, kept) = split(&half, first.min(room));
            let at = kept[0];
            let from = gone.iter().rev().find(|q| !near(**q, at));
            let back = from.and_then(|q| (*q - at).unit());
            let back = back.unwrap_or(Pt::new(1.0, 0.0));
            ends.push(Cut { at, back });
            if path_length(&kept) > TOLERANCE {
                let mut wire = it.clone();
                wire.points = kept;
                wire.laid = false;
                new.push(Part::new(vec![wire], None));
            }
        }
    }
    remove(page, &going);
    page.parts.extend(new);
    ends
}

/// `path` from `at`, a point on it, each way to its ends.
fn halves(path: &[Pt], at: Pt) -> Vec<Vec<Pt>> {
    let Some(k) = path.windows(2).position(|w| Netlist::is_on(at, w)) else {
        return Vec::new();
    };
    let on: Vec<Pt> = [at].into_iter().chain(path[k + 1..].to_vec()).collect();
    let back = path[..=k].iter().rev().copied();
    let back: Vec<Pt> = [at].into_iter().chain(back).collect();
    let long = |half: &Vec<Pt>| path_length(half) > TOLERANCE;
    [on, back].into_iter().filter(long).collect()
}

/// How far along `path` it meets `item`.
fn meetings(path: &[Pt], item: &Primitive) -> Vec<f64> {
    let along = |p: Pt| {
        let mut gone = 0.0;
        for w in path.windows(2) {
            if Netlist::is_on(p, w) {
                return Some(gone + w[0].distance(p));
            }
            gone += w[0].distance(w[1]);
        }
        None
    };
    match item.kind {
        PrimitiveKind::Wire => {
            let own = path.iter().filter(|p| Netlist::is_on(**p, &item.points));
            let own = own.copied().chain(item.points.iter().copied());
            own.filter_map(along).collect()
        }
        _ => item
            .points
            .first()
            .and_then(|p| along(*p))
            .into_iter()
            .collect(),
    }
}

/// `path` cut `by` along it.
fn split(path: &[Pt], by: f64) -> (Vec<Pt>, Vec<Pt>) {
    let mut gone = 0.0;
    for (k, w) in path.windows(2).enumerate() {
        let long = w[0].distance(w[1]);
        if gone + long + 1e-9 >= by {
            let on = ((by - gone) / long.max(1e-12)).clamp(0.0, 1.0);
            let at = if on > 1.0 - 1e-9 {
                w[1]
            } else {
                w[0] + (w[1] - w[0]) * on
            };
            let first = path[..=k].iter().copied().chain([at]).collect();
            let mut rest = vec![at];
            rest.extend(path[k + 1..].iter().copied().filter(|p| !near(*p, at)));
            return (first, rest);
        }
        gone += long;
    }
    (path.to_vec(), path.last().copied().into_iter().collect())
}

/// Whether two labels are drawn over one another.
fn overlap(a: &Primitive, b: &Primitive) -> bool {
    let (a, b) = (a.bounds(), b.bounds());
    a.x < b.max_x() && b.x < a.max_x() && a.y < b.max_y() && b.y < a.max_y()
}

/// Label what a pin was cut from, where it has no label with that name:
/// back the way the wire ran, or to a side of it if that's over another
/// label.
pub(crate) fn label_cut(page: &mut Page, cut: Cut, net: &Joined) {
    let reached = reach(page, cut.at);
    let named = |i: &Primitive| is_label(i) && i.text.trim() == net.name;
    if reached.iter().filter_map(|r| item(page, *r)).any(named) {
        return;
    }
    let ways = [
        cut.back,
        Pt::new(-cut.back.y, cut.back.x),
        Pt::new(cut.back.y, -cut.back.x),
    ];
    let clear = |label: &Primitive| !items(page).any(|(_, i)| is_label(i) && overlap(i, label));
    let labels = ways.map(|way| label_at(cut.at, &net.name, net.style, way));
    let label = labels.iter().find(|l| clear(l)).unwrap_or(&labels[0]);
    page.parts.push(Part::new(vec![label.clone()], None));
}

/// A pour or via on a net with no name of its own, which it has by the name
/// made up for it (N3): those are given out in order, so they change when a
/// net gets a name or is cut in two.
pub(crate) struct Poured {
    was: String,
    /// A pin on the net, which stays on it.
    pin: (Uuid, i32),
}

pub(crate) fn pours_on_unnamed(
    drawing: &Drawing,
    netlist: &Netlist,
    moving: &[ItemRef],
) -> Vec<Poured> {
    let mut names: HashSet<&str> = HashSet::new();
    for board in drawing.pages.iter().filter_map(|p| p.board.as_ref()) {
        names.extend(board.zones.iter().map(|z| z.net.as_str()));
        names.extend(board.vias.iter().filter_map(|v| v.net.as_deref()));
    }
    let on = netlist.nets.iter().filter(|n| !n.is_named);
    let on = on.filter(|n| names.contains(n.name.as_str()));
    on.filter_map(|net| {
        let r = net.pins.iter().find(|r| !moving.contains(r))?;
        let pin = drawing.pages.iter().find_map(|page| item(page, *r))?;
        Some(Poured {
            was: net.name.clone(),
            pin: (r.part, pin.number),
        })
    })
    .collect()
}

pub(crate) fn follow_names(drawing: &mut Drawing, poured: Vec<Poured>) {
    if poured.is_empty() {
        return;
    }
    let netlist = Netlist::new(drawing);
    let mut now: HashMap<(Uuid, i32), &str> = HashMap::new();
    for net in &netlist.nets {
        for r in &net.pins {
            if let Some(pin) = drawing.pages.iter().find_map(|page| item(page, *r)) {
                now.insert((r.part, pin.number), &net.name);
            }
        }
    }
    let to: HashMap<String, String> = poured
        .into_iter()
        .filter_map(|p| Some((p.was, now.get(&p.pin)?.to_string())))
        .collect();
    for board in drawing.pages.iter_mut().filter_map(|p| p.board.as_mut()) {
        let zones = board.zones.iter_mut().map(|z| &mut z.net);
        let vias = board.vias.iter_mut().filter_map(|v| v.net.as_mut());
        for name in zones.chain(vias) {
            if let Some(to) = to.get(name.as_str()) {
                name.clone_from(to);
            }
        }
    }
}
