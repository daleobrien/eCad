//! Which copper touches which: every pad, track and via held against the
//! others, before anything is asked about nets. A run asks it of one board
//! many times, with a route or two laid or taken up in between, so a thread
//! keeps its last answer ([`Last`]) and asks only of the copper that's new.

use std::cell::RefCell;

use uuid::Uuid;

use super::{
    joined_inside, pad_box, pads_overlap, track_box, tracks_overlap, via_box, BoardCopper, Bounds,
    PadSite, ALL, RING_SLACK,
};
use crate::board::{Track, Via};
use crate::fast_hash::FastMap;
use crate::geometry::Geometry;
use crate::netlist::Netlist;

/// How two pieces of copper meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum How {
    /// A corner or middle of one is on the other.
    Joined,
    /// They overlap without; and whether they join though only one has a
    /// net (`over` in [`super::join`]).
    Over(bool),
}

/// Those a piece of copper meets, by their places in order.
type Met = Vec<(usize, How)>;

/// What meets what on a board.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Touches {
    /// For each track, the pads, the tracks after it and the vias it meets.
    pub track_pads: Vec<Met>,
    pub track_tracks: Vec<Met>,
    pub track_vias: Vec<Met>,
    /// For each via, the pads it meets.
    pub via_pads: Vec<Met>,
    /// For each pad, the pads after it that it meets.
    pub pad_pads: Vec<Met>,
}

/// A board's copper, and what meets what in it.
#[derive(Default)]
struct Last {
    pads: Vec<PadSite>,
    tracks: Vec<Track>,
    vias: Vec<Via>,
    boxes: Boxes,
    touches: Touches,
}

/// The box round each piece of copper.
#[derive(Default)]
struct Boxes {
    pads: Vec<Bounds>,
    /// The pads' as vias ask of them.
    wide: Vec<Bounds>,
    tracks: Vec<Bounds>,
    vias: Vec<Bounds>,
}

thread_local! {
    static LAST: RefCell<Last> = RefCell::default();
}

/// `with` told what meets what in `copper`.
pub(super) fn with_touches<R>(copper: &BoardCopper, with: impl FnOnce(&Touches) -> R) -> R {
    // Taken, so what's left by a panic halfway is nothing.
    let mut last = LAST.take();
    last.follow(copper);
    let out = with(&last.touches);
    LAST.set(last);
    out
}

impl Last {
    /// Bring it up to date with `copper`.
    fn follow(&mut self, copper: &BoardCopper) {
        let same = self.pads.len() == copper.pads.len()
            && self
                .pads
                .iter()
                .zip(&copper.pads)
                .all(|(a, b)| same_copper(a, b));
        if !same {
            *self = Self::of_pads(&copper.pads);
        }
        let of_tracks = kept(&self.tracks, &copper.tracks, |t| t.id, same_track);
        let of_vias = kept(&self.vias, &copper.vias, |v| v.id, same_via);
        if of_tracks.all && of_vias.all {
            return;
        }
        self.boxes.tracks =
            of_tracks.carried(&mut self.boxes.tracks, |t| track_box(&copper.tracks[t]));
        self.boxes.vias = of_vias.carried(&mut self.boxes.vias, |v| via_box(&copper.vias[v]));
        let (pads, tracks, vias) = (&copper.pads, &copper.tracks, &copper.vias);
        let (boxes, touches) = (&self.boxes, &mut self.touches);

        touches.track_pads = of_tracks.carried(&mut touches.track_pads, |t| {
            let near = meeting(&boxes.pads, boxes.tracks[t]);
            near.filter_map(|p| Some((p, track_pad(&tracks[t], &pads[p])?)))
                .collect()
        });
        touches.via_pads = of_vias.carried(&mut touches.via_pads, |v| {
            let near = meeting(&boxes.wide, boxes.vias[v]);
            near.filter_map(|p| {
                let boxed = boxes.pads[p].intersects(&boxes.vias[v]);
                Some((p, via_pad(&vias[v], &pads[p], boxed)?))
            })
            .collect()
        });

        let mut with_tracks = of_tracks.carried(&mut touches.track_tracks, |_| Met::new());
        of_tracks.renumber(&mut with_tracks);
        for &new in &of_tracks.new {
            for other in meeting(&boxes.tracks, boxes.tracks[new]) {
                // Two new ones are asked once, by the first.
                if other == new || (other < new && of_tracks.is_new(other)) {
                    continue;
                }
                let (a, b) = (new.min(other), new.max(other));
                if let Some(how) = track_track(&tracks[a], &tracks[b]) {
                    insert(&mut with_tracks[a], b, how);
                }
            }
        }
        touches.track_tracks = with_tracks;

        let mut with_vias = of_tracks.carried(&mut touches.track_vias, |_| Met::new());
        of_vias.renumber(&mut with_vias);
        for &t in &of_tracks.new {
            let near = meeting(&boxes.vias, boxes.tracks[t]);
            with_vias[t] = near
                .filter_map(|v| Some((v, track_via(&tracks[t], &vias[v])?)))
                .collect();
        }
        for &v in &of_vias.new {
            for t in meeting(&boxes.tracks, boxes.vias[v]).filter(|t| !of_tracks.is_new(*t)) {
                if let Some(how) = track_via(&tracks[t], &vias[v]) {
                    insert(&mut with_vias[t], v, how);
                }
            }
        }
        touches.track_vias = with_vias;
        self.tracks.clone_from(tracks);
        self.vias.clone_from(vias);
    }

    /// A board with `pads` alone.
    fn of_pads(pads: &[PadSite]) -> Self {
        let boxes: Vec<Bounds> = pads.iter().map(pad_box).collect();
        // A bare hole's slot may go past its box, so those are always asked.
        let wide = pads.iter().zip(&boxes).map(|(pad, b)| match pad.unplated {
            true => ALL,
            false => b.grown(RING_SLACK),
        });
        // Pads of one footprint with the same number are joined inside it;
        // other pads whose copper overlaps (two pads stacked on one spot)
        // join as KiCad joins them.
        let mut numbered: FastMap<(Uuid, i32), Vec<usize>> = FastMap::default();
        for (p, pad) in pads.iter().enumerate() {
            let same = numbered.entry((pad.placement, pad.number)).or_default();
            same.push(p);
        }
        let met = |a: usize| {
            let after = &boxes[a + 1..];
            let mut others: Vec<usize> = meeting(after, boxes[a]).map(|b| a + 1 + b).collect();
            let same = &numbered[&(pads[a].placement, pads[a].number)];
            if same.len() > 1 {
                others.extend(same.iter().filter(|b| **b > a));
                others.sort_unstable();
                others.dedup();
            }
            let how = |b: usize| {
                if joined_inside(&pads[a], &pads[b]) {
                    return Some(How::Joined);
                }
                let over = boxes[a].intersects(&boxes[b]) && pads_overlap(&pads[a], &pads[b]);
                over.then_some(How::Over(false))
            };
            others
                .into_iter()
                .filter_map(|b| Some((b, how(b)?)))
                .collect()
        };
        Self {
            touches: Touches {
                pad_pads: (0..pads.len()).map(met).collect(),
                ..Touches::default()
            },
            boxes: Boxes {
                wide: wide.collect(),
                pads: boxes,
                ..Boxes::default()
            },
            pads: pads.to_vec(),
            ..Self::default()
        }
    }
}

/// Which of `boxes` meet `near`, in order. Asked of the boxes alone, as
/// nearly all don't.
fn meeting(boxes: &[Bounds], near: Bounds) -> impl Iterator<Item = usize> + '_ {
    let meet = move |b: &Bounds| near.intersects(b);
    boxes
        .iter()
        .enumerate()
        .filter(move |(_, b)| meet(b))
        .map(|(i, _)| i)
}

fn insert(met: &mut Met, other: usize, how: How) {
    let at = met.partition_point(|(o, _)| *o < other);
    met.insert(at, (other, how));
}

fn track_pad(track: &Track, pad: &PadSite) -> Option<How> {
    if !pad.has_layer(track.layer) {
        return None;
    }
    if track.points.iter().any(|pt| pad.holds(*pt)) {
        return Some(How::Joined);
    }
    let half = track.width / 2.0;
    let mut pieces = track.points.windows(2);
    if pad.unplated || !pieces.any(|w| pad.exact_distance_to_segment(w[0], w[1]) <= half) {
        return None;
    }
    let mut pieces = track.points.windows(2);
    let over_centre = pieces.any(|w| Geometry::distance_to_segment(pad.center, w[0], w[1]) <= half);
    Some(How::Over(over_centre))
}

fn track_track(track: &Track, other: &Track) -> Option<How> {
    if other.layer != track.layer {
        return None;
    }
    let on = |a: &Track, b: &Track| a.points.iter().any(|pt| Netlist::is_on(*pt, &b.points));
    if on(track, other) || on(other, track) {
        return Some(How::Joined);
    }
    tracks_overlap(track, other).then_some(How::Over(false))
}

fn track_via(track: &Track, via: &Via) -> Option<How> {
    if !via.on(track.layer) {
        return None;
    }
    let half = via.diameter / 2.0;
    if track.points.iter().any(|pt| pt.distance(via.at) <= half) {
        return Some(How::Joined);
    }
    let reach = (via.diameter + track.width) / 2.0;
    let mut pieces = track.points.windows(2);
    pieces
        .any(|w| Geometry::distance_to_segment(via.at, w[0], w[1]) <= reach)
        .then_some(How::Over(true))
}

/// `boxed` is whether the boxes round them meet.
fn via_pad(via: &Via, pad: &PadSite, boxed: bool) -> Option<How> {
    if pad.layers & via.layers() == 0 {
        return None;
    }
    if pad.holds(via.at) {
        return Some(How::Joined);
    }
    let over = !pad.unplated
        && boxed
        && pad.exact_distance_to_segment(via.at, via.at) <= via.diameter / 2.0;
    over.then_some(How::Over(false))
}

/// Whether two pads are the same copper in the same place, whatever their
/// nets.
fn same_copper(a: &PadSite, b: &PadSite) -> bool {
    // Named one by one, so a new field has to be thought of here.
    let PadSite {
        placement,
        part: _,
        index: _,
        reference: _,
        number,
        center,
        corners,
        polygon,
        radius,
        layers,
        net: _,
        shape,
        size,
        rotation: _,
        drill,
        bottom,
        unplated,
        clearance: _,
        hole,
        slot,
        corner_radius,
        mask_grow: _,
        paste_grow: _,
        cuts: _,
    } = a;
    *center == b.center
        && *placement == b.placement
        && *number == b.number
        && *corners == b.corners
        && *polygon == b.polygon
        && *radius == b.radius
        && *shape == b.shape
        && *corner_radius == b.corner_radius
        && *layers == b.layers
        && *size == b.size
        && *drill == b.drill
        && *bottom == b.bottom
        && *unplated == b.unplated
        && *hole == b.hole
        && *slot == b.slot
}

fn same_track(a: &Track, b: &Track) -> bool {
    a.layer == b.layer && a.width == b.width && a.points == b.points
}

fn same_via(a: &Via, b: &Via) -> bool {
    a.at == b.at && a.diameter == b.diameter && a.span == b.span
}

/// Which of a list are in the one before it, in the same order.
struct Kept {
    /// The place of each in the list before.
    from: Vec<Option<usize>>,
    /// The new place of each of the list before.
    to: Vec<Option<usize>>,
    /// Those that aren't, in order.
    new: Vec<usize>,
    /// Whether nothing has changed.
    all: bool,
}

/// Which of `now` are in `before`, by `id` and then `same`.
fn kept<T>(
    before: &[T],
    now: &[T],
    id: impl Fn(&T) -> Uuid,
    same: impl Fn(&T, &T) -> bool,
) -> Kept {
    let alike = |a: &T, b: &T| id(a) == id(b) && same(a, b);
    // Most often it's the start of one that's the same.
    let start = (before.iter().zip(now))
        .take_while(|(a, b)| alike(a, b))
        .count();
    let mut from: Vec<Option<usize>> = (0..start).map(Some).collect();
    let mut to = from.clone();
    to.resize(before.len(), None);
    let left = before.iter().enumerate().skip(start);
    let places: FastMap<Uuid, usize> = left.map(|(i, t)| (id(t), i)).collect();
    let mut next = start;
    for (i, t) in now.iter().enumerate().skip(start) {
        let place = places.get(&id(t)).copied();
        let place = place.filter(|&j| j >= next && same(&before[j], t));
        if let Some(j) = place {
            next = j + 1;
            to[j] = Some(i);
        }
        from.push(place);
    }
    let new: Vec<usize> = (0..now.len()).filter(|i| from[*i].is_none()).collect();
    Kept {
        all: new.is_empty() && before.len() == now.len(),
        from,
        to,
        new,
    }
}

impl Kept {
    fn is_new(&self, i: usize) -> bool {
        self.from[i].is_none()
    }

    /// What was known of each, `known`, in its new place; `make` for those
    /// that are new.
    fn carried<K: Default>(&self, known: &mut [K], mut make: impl FnMut(usize) -> K) -> Vec<K> {
        let each = self.from.iter().enumerate();
        each.map(|(i, from)| match from {
            Some(j) => std::mem::take(&mut known[*j]),
            None => make(i),
        })
        .collect()
    }

    /// Those met, by their new places, without those gone.
    fn renumber(&self, met: &mut [Met]) {
        for met in met {
            met.retain_mut(|(other, _)| match self.to[*other] {
                Some(now) => {
                    *other = now;
                    true
                }
                None => false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::CopperLayer;
    use crate::geometry::Pt;
    use crate::random::Random;
    use crate::test_copper::{copper, hole, pad};

    /// A place on a board small enough for much to meet.
    fn place(random: &mut Random) -> Pt {
        Pt::new(random.unit() * 12.0, random.unit() * 12.0)
    }

    fn some_track(random: &mut Random) -> Track {
        let layer = *random
            .pick(&[CopperLayer::Top, CopperLayer::Bottom])
            .unwrap();
        let from = place(random);
        let by = Pt::new(random.unit() * 4.0 - 2.0, random.unit() * 4.0 - 2.0);
        Track::new(layer, 0.2, vec![from, from + by])
    }

    fn some_via(random: &mut Random) -> Via {
        Via {
            id: Uuid::from_u128(random.draw().into()),
            at: place(random),
            diameter: 0.6,
            drill: 0.3,
            span: None,
            net: None,
        }
    }

    /// Laid, taken up from the middle, put back where it was, moved and
    /// swapped about, what's kept is what a board never seen before gives.
    #[test]
    fn whats_kept_is_as_asked_afresh() {
        let mut random = Random(5);
        let mut met = 0;
        for _ in 0..20 {
            let pads: Vec<PadSite> = (0..24)
                .map(|i| {
                    let (name, at) = (format!("U{}", i / 2), place(&mut random));
                    match random.below(6) {
                        0 => hole(&name, at.x, at.y, 1.0),
                        _ => pad(&name, at.x, at.y, i),
                    }
                })
                .collect();
            let (mut tracks, mut vias) = (Vec::<Track>::new(), Vec::<Via>::new());
            let mut last = Last::default();
            let mut before = (tracks.clone(), vias.clone());
            for _ in 0..60 {
                let was = (tracks.clone(), vias.clone());
                match random.below(8) {
                    0 if !tracks.is_empty() => {
                        tracks.remove(random.below(tracks.len() as u64) as usize);
                    }
                    1 if !vias.is_empty() => {
                        vias.remove(random.below(vias.len() as u64) as usize);
                    }
                    2 => (tracks, vias) = before.clone(),
                    3 if !tracks.is_empty() => {
                        let moved = random.below(tracks.len() as u64) as usize;
                        tracks[moved].points[0] = place(&mut random);
                    }
                    4 => tracks.reverse(),
                    5 => {}
                    _ => {
                        tracks.extend((0..3).map(|_| some_track(&mut random)));
                        vias.push(some_via(&mut random));
                    }
                }
                before = was;
                let plain = tracks.iter().map(|t| (t.clone(), None)).collect();
                let board = copper(pads.clone(), plain, vias.clone());
                last.follow(&board);
                let mut afresh = Last::default();
                afresh.follow(&board);
                assert_eq!(last.touches, afresh.touches);
                met += afresh
                    .touches
                    .track_vias
                    .iter()
                    .map(Vec::len)
                    .sum::<usize>();
            }
        }
        assert!(met > 100);
    }
}
