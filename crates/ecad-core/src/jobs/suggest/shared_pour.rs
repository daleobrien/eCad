//! Pads that share a way into their pour: joined to each other by a track,
//! with one via (say) between them, where each could have its own. The
//! board's score charges `tuning.cost.shared_pour` vias for each pad over
//! ([`sharing`]), and [`super::pour_link`] weighs a track between two pads by
//! the same, so a pad goes straight to its pour where there's room.
//!
//! Off the ground nets a capacitor and the pins it serves may share
//! ([`Parts::may_share`]): there a short track from pin to capacitor is what's
//! wanted. So may a chip's pins and the pad under it, on any net
//! ([`under_chip`]): a way of its own beside that pad would be in the way of
//! the chip's other pins.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::Board;
use crate::board_copper::{BoardCopper, PadSite};
use crate::geometry::polygon_contains;
use crate::knowledge::is_ground;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::{outline_of, Fill};

/// Which parts are capacitors.
pub(super) struct Parts {
    capacitors: HashSet<Uuid>,
}

impl Parts {
    pub fn new(drawing: &Drawing) -> Self {
        let parts = drawing.pages.iter().flat_map(|page| &page.parts);
        let capacitors = parts
            .filter(|part| {
                let info = part.info.as_ref();
                info.is_some_and(|i| i.prefix.trim().eq_ignore_ascii_case("C"))
            })
            .map(|part| part.id)
            .collect();
        Self { capacitors }
    }

    fn capacitor(&self, pad: &PadSite) -> bool {
        self.capacitors.contains(&pad.part)
    }

    /// Whether pads `a` and `b`, of one net, may share a way into its pour
    /// for nothing: a capacitor and a pin, and the net isn't a ground.
    pub fn may_share(
        &self,
        drawing: &Drawing,
        netlist: &Netlist,
        a: &PadSite,
        b: &PadSite,
    ) -> bool {
        self.capacitor(a) != self.capacitor(b)
            && a.net.is_some_and(|net| !is_ground(drawing, netlist, net))
    }
}

/// How many times a pin's size the pad under its chip is, at least.
const UNDER: f64 = 4.0;

/// Whether `pad` is the large one under the chip `pin` is a pin of: much
/// larger, with the chip's other pads round it. (A tab beside the pins isn't.)
pub(super) fn under_chip(copper: &BoardCopper, pad: &PadSite, pin: &PadSite) -> bool {
    let area = |p: &PadSite| p.size.0 * p.size.1;
    if pad.placement != pin.placement || area(pad) < UNDER * area(pin) {
        return false;
    }
    let of_chip = copper.pads.iter().filter(|p| p.placement == pad.placement);
    // Which sides of its middle, along its own axes, have a pad past its edge.
    let (sin, cos) = pad.rotation.sin_cos();
    let mut sides = [false; 4];
    for other in of_chip.filter(|p| p.index != pad.index) {
        let by = other.center - pad.center;
        let (x, y) = (by.x * cos + by.y * sin, by.y * cos - by.x * sin);
        let (w, h) = (pad.size.0 / 2.0, pad.size.1 / 2.0);
        for (side, past) in [x > w, x < -w, y > h, y < -h].into_iter().enumerate() {
            sides[side] |= past;
        }
    }
    (sides[0] && sides[1]) || (sides[2] && sides[3])
}

/// Whether a pour of `pad`'s net on `board` lies over it, on any layer.
pub(super) fn under_pour(board: &Board, copper: &BoardCopper, pad: &PadSite) -> bool {
    pad.net.is_some_and(|net| {
        let mut zones = board.zones.iter().zip(&copper.zone_nets);
        zones.any(|(zone, n)| {
            *n == Some(net) && polygon_contains(outline_of(zone, board), pad.center)
        })
    })
}

/// Pads sharing ways into their pours ([`sharing`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sharing {
    /// How many pads have no way of their own.
    pub pads: usize,
    /// The tracks and vias that join them to those that do.
    pub copper: HashSet<Uuid>,
}

/// The pads on `board` that share a way into their net's pour. `copper` is
/// `board`'s, with its pours filled as `fills`.
///
/// Copper joined without the pours is taken together: its pads, less its
/// ways in (at least one, as one is always needed). A way in is a pad that
/// touches the pour or has a via to it, or a track or via elsewhere that
/// does. Only pads a pour of their net lies over count: the rest have none to
/// go to.
pub fn sharing(
    drawing: &Drawing,
    netlist: &Netlist,
    board: &Board,
    copper: &BoardCopper,
    fills: &[Fill],
) -> Sharing {
    let mut out = Sharing::default();
    let poured: HashSet<usize> = copper.zone_nets.iter().flatten().copied().collect();
    if poured.is_empty() {
        return out;
    }
    let pads = copper.track_base();
    let items = copper.group.len();
    let (links, _) = copper.links(board, fills);

    // What's joined without the pours, and what meets one.
    let mut parent: Vec<usize> = (0..items).collect();
    let mut meets = vec![false; items];
    for &(a, b) in &links {
        match (a < items, b < items) {
            (true, true) => {
                let (a, b) = (root(&mut parent, a), root(&mut parent, b));
                parent[a.max(b)] = a.min(b);
            }
            (true, false) => meets[a] = true,
            (false, true) => meets[b] = true,
            (false, false) => {}
        }
    }
    // A via on a pad is that pad's way in, however many it has; and pads on
    // top of each other are one.
    let vias = pads + copper.tracks.len();
    let mut on_pad = vec![false; items];
    let mut doubled = vec![false; items];
    for &(a, b) in &links {
        let (a, b) = (a.min(b), a.max(b));
        if a < pads && (vias..items).contains(&b) && meets[b] {
            on_pad[b] = true;
        } else if b < pads {
            doubled[b] = true;
        }
    }
    for &(a, b) in &links {
        let (a, b) = (a.min(b), a.max(b));
        if a < pads && b < items && on_pad[b] {
            meets[a] = true;
        }
    }

    #[derive(Default)]
    struct Joined {
        net: Option<usize>,
        pins: usize,
        capacitors: usize,
        pads: Vec<usize>,
        ways: usize,
    }
    let parts = Parts::new(drawing);
    let mut joined: HashMap<usize, Joined> = HashMap::new();
    for i in 0..items {
        let own = joined.entry(root(&mut parent, i)).or_default();
        if i < pads {
            let pad = &copper.pads[i];
            if doubled[i] || pad.unplated || !under_pour(board, copper, pad) {
                continue;
            }
            own.net = pad.net;
            own.pads.push(i);
        }
        own.ways += usize::from(meets[i] && !on_pad[i]);
    }
    let mut grounds: HashMap<usize, bool> = HashMap::new();
    let mut sharers: HashSet<usize> = HashSet::new();
    for (&at, own) in &mut joined {
        for &i in &own.pads {
            let pad = &copper.pads[i];
            let mut others = own.pads.iter().map(|&o| &copper.pads[o]);
            if others.any(|other| under_chip(copper, other, pad)) {
                continue;
            }
            if parts.capacitor(pad) {
                own.capacitors += 1;
            } else {
                own.pins += 1;
            }
        }
        let Some(net) = own.net.filter(|_| own.pins + own.capacitors > 1) else {
            continue;
        };
        let ground = *grounds
            .entry(net)
            .or_insert_with(|| is_ground(drawing, netlist, net));
        let counted = if ground || own.pins == 0 {
            own.pins + own.capacitors
        } else {
            own.pins
        };
        let extra = counted.saturating_sub(own.ways.max(1));
        if extra > 0 {
            out.pads += extra;
            sharers.insert(at);
        }
    }
    for i in pads..items {
        if sharers.contains(&root(&mut parent, i)) {
            out.copper.insert(match i.checked_sub(vias) {
                Some(v) => copper.vias[v].id,
                None => copper.tracks[i - pads].id,
            });
        }
    }
    out
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}
