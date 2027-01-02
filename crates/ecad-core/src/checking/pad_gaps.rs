//! Design Check's rules for what's too near a pad to be made or soldered
//! well, warnings both:
//!
//! - **Pad by a bare hole:** a pad's copper nearer a hole with no copper of
//!   its own than the fab asks. A part's own pegs count, where nothing else
//!   looks: moving the part changes nothing, so it's for its footprint.
//! - **Thin mask:** the strip of solder mask between two pads' openings
//!   thinner than the fab can print. It's left out or comes off, and solder can
//!   run from one pad to the other. Pads of one net are left out, and a part's
//!   pads of one number, as nothing is shorted.
//!
//! Each is one problem for two parts, or for a footprint where it's within one
//! part: every part with that footprint has it.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::board::Board;
use crate::board_copper::{BoardCopper, PadSite, Problem};
use crate::checks::Rule;
use crate::geometry::{segment_distance, Pt};

/// How far under a minimum is let by, for numbers that don't come out even.
const SPARE: f64 = 0.001;

/// What a problem is about: a footprint, by name, or two parts.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum About<'a> {
    Footprint(&'a str),
    Parts(Uuid, Uuid),
}

/// The closest pair found for two parts (or one footprint), how many there are
/// and the parts they're in.
struct Worst<'a> {
    gap: f64,
    a: &'a PadSite,
    b: &'a PadSite,
    count: usize,
    parts: BTreeSet<Uuid>,
}

/// What's found of one rule.
struct Found<'a> {
    board: &'a Board,
    worst: BTreeMap<About<'a>, Worst<'a>>,
}

impl<'a> Found<'a> {
    fn new(board: &'a Board) -> Self {
        Self {
            board,
            worst: BTreeMap::new(),
        }
    }

    fn add(&mut self, gap: f64, a: &'a PadSite, b: &'a PadSite) {
        let placed = self.board.placements.iter();
        let footprint = (a.placement == b.placement)
            .then(|| placed.clone().find(|p| p.id == a.placement))
            .flatten();
        let about = match footprint {
            Some(placement) => About::Footprint(&placement.footprint),
            None => About::Parts(a.placement.min(b.placement), a.placement.max(b.placement)),
        };
        let worst = self.worst.entry(about).or_insert_with(|| Worst {
            gap,
            a,
            b,
            count: 0,
            parts: BTreeSet::new(),
        });
        worst.count += 1;
        worst.parts.insert(a.placement);
        if gap < worst.gap - 1e-9 {
            (worst.gap, worst.a, worst.b) = (gap, a, b);
        }
    }
}

impl About<'_> {
    fn key(&self, rule: Rule) -> String {
        match self {
            About::Footprint(name) => rule.key(format!("footprint:{name}")),
            About::Parts(a, b) => rule.key(format!("{a}:{b}")),
        }
    }
}

impl Worst<'_> {
    /// Whether it's within one part.
    fn own(&self) -> bool {
        self.a.placement == self.b.placement
    }

    /// ", and 3 more pairs", or how many parts have it with their footprint.
    fn more(&self, one: &str, many: &str) -> String {
        match (self.count, self.parts.len()) {
            (_, 2..) if self.own() => match self.parts.len() - 1 {
                1 => ", and 1 more part has the same footprint".to_string(),
                n => format!(", and {n} more parts have the same footprint"),
            },
            (0 | 1, _) => String::new(),
            (2, _) => format!(", and 1 more {one}"),
            (n, _) => format!(", and {} more {many}", n - 1),
        }
    }
}

/// A circle round `pad`'s copper, or its hole if it has none.
fn reach(pad: &PadSite) -> (Pt, f64) {
    let hole = || {
        let end = pad.slot.map_or(0.0, |(a, b)| a.distance(b) / 2.0);
        (pad.hole, end + pad.drill.unwrap_or(0.0) / 2.0)
    };
    if pad.unplated {
        return hole();
    }
    let corners = pad.edges().unwrap_or_default().iter();
    let far = corners.map(|c| c.distance(pad.center));
    (pad.center, far.fold(pad.radius, f64::max))
}

/// The pads too near a bare hole, and those with too little mask between.
pub(crate) fn problems(board: &Board, copper: &BoardCopper) -> Vec<Problem> {
    let by_hole = board.least_to_bare_hole();
    let bridge = board.fab_mask_bridge();
    let grown = |pad: &PadSite| pad.mask_grow.unwrap_or(0.0).max(0.0);
    let widest = copper.pads.iter().map(grown).fold(0.0, f64::max);
    let far = by_hole.max(bridge.unwrap_or(0.0) + 2.0 * widest);

    let (mut holes, mut masks) = (Found::new(board), Found::new(board));
    // From left to right, so each is held only against those it may be near.
    let mut pads: Vec<(&PadSite, Pt, f64)> = copper
        .pads
        .iter()
        .map(|p| {
            let (middle, radius) = reach(p);
            (p, middle, radius)
        })
        .collect();
    pads.sort_by(|a, b| (a.1.x - a.2).total_cmp(&(b.1.x - b.2)));
    for (i, &(a, middle, radius)) in pads.iter().enumerate() {
        for &(b, other, its) in &pads[i + 1..] {
            if other.x - its > middle.x + radius + far {
                break;
            }
            if middle.distance(other) > radius + its + far {
                continue;
            }
            match (a.unplated, b.unplated) {
                (true, true) => {}
                (true, false) => holes_gap(a, b, by_hole, &mut holes),
                (false, true) => holes_gap(b, a, by_hole, &mut holes),
                (false, false) => {
                    if let Some(least) = bridge {
                        mask_gap(a, b, least, &mut masks);
                    }
                }
            }
        }
    }

    let mm = |v: f64| format!("{:.2}", v.max(0.0));
    let mut out = Vec::new();
    let mut tell = |rule: Rule, about: &About, at: Pt, message: String| {
        out.push(Problem {
            tracks: Vec::new(),
            error: false,
            message,
            at,
            rule,
            fix: None,
            key: about.key(rule),
        });
    };
    for (about, w) in &holes.worst {
        let whose = if w.own() {
            "its own".to_string()
        } else {
            format!("{}'s", w.b.reference)
        };
        let near = if w.gap > 0.005 {
            format!("is {} mm from {whose} bare hole", mm(w.gap))
        } else {
            format!("is cut by {whose} bare hole")
        };
        let message = format!(
            "{} pad {} {near} (the fab needs {} mm){}",
            w.a.reference,
            w.a.number,
            mm(by_hole),
            w.more("pad as near", "pads as near"),
        );
        tell(Rule::PadByHole, about, w.a.center, message);
    }
    let least = bridge.unwrap_or(0.0);
    for (about, w) in &masks.worst {
        let (a, b) = (w.a, w.b);
        let between = if w.own() {
            format!("{} pads {} and {}", a.reference, a.number, b.number)
        } else {
            format!(
                "{} pad {} and {} pad {}",
                a.reference, a.number, b.reference, b.number
            )
        };
        let strip = if w.gap > 0.005 {
            format!("Only {} mm of solder mask", mm(w.gap))
        } else {
            "No solder mask".to_string()
        };
        let message = format!(
            "{strip} between {between} (the fab needs {} mm){}",
            mm(least),
            w.more("pair", "pairs"),
        );
        tell(Rule::ThinMask, about, (a.center + b.center) * 0.5, message);
    }
    out
}

/// `pad`'s copper against the bare hole `hole`. A hole in the pad itself is
/// how some footprints draw one with copper round it.
fn holes_gap<'a>(hole: &'a PadSite, pad: &'a PadSite, least: f64, found: &mut Found<'a>) {
    let Some(drill) = hole.drill else { return };
    let (a, b) = hole.slot.unwrap_or((hole.hole, hole.hole));
    if pad.contains(hole.hole) {
        return;
    }
    let gap = pad.exact_distance_to_segment(a, b) - drill / 2.0;
    if gap < least - SPARE {
        found.add(gap, pad, hole);
    }
}

fn mask_gap<'a>(a: &'a PadSite, b: &'a PadSite, least: f64, found: &mut Found<'a>) {
    let (Some(ga), Some(gb)) = (a.mask_grow, b.mask_grow) else {
        return;
    };
    let one_net = a.net.is_some() && a.net == b.net;
    let one_pad = a.placement == b.placement && a.number == b.number;
    if a.disjoint_faces(b) || one_net || one_pad {
        return;
    }
    let gap = copper_gap(a, b);
    // Touching, they're one piece of copper, or too close: not for the mask.
    if gap <= 1e-6 {
        return;
    }
    let strip = gap - ga - gb;
    if strip < least - SPARE {
        found.add(strip, a, b);
    }
}

/// How far apart two pads' copper is, their corners rounded as they are.
fn copper_gap(a: &PadSite, b: &PadSite) -> f64 {
    let ((pa, ra), (pb, rb)) = (a.core(), b.core());
    if a.holds(b.center) || b.holds(a.center) {
        return 0.0;
    }
    let sides = |p: &[Pt]| -> Vec<(Pt, Pt)> {
        (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect()
    };
    let others = sides(&pb);
    let apart = sides(&pa)
        .iter()
        .flat_map(|s| {
            others
                .iter()
                .map(move |o| segment_distance(s.0, s.1, o.0, o.1))
        })
        .fold(f64::MAX, f64::min);
    (apart - ra - rb).max(0.0)
}
