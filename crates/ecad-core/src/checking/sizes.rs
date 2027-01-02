//! Design Check's rules for holes the fab can't drill and copper it can't
//! keep round them: vias and plated pads against the board's least hole, via
//! and ring ([`crate::rules::FabLimits`]). They're errors, as a track too
//! narrow is.
//!
//! Vias of one size are one problem, as are one part's pads. A plated hole
//! inside a bigger pad of its own number is a via the footprint brings (under
//! a chip, for its heat), and needs only a via's ring. A blind or
//! buried via isn't checked: a laser drills some of them, and the minimums are
//! for holes right through.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::board::{Board, Via};
use crate::board_copper::{BoardCopper, PadSite, Problem};
use crate::checks::Rule;

/// How far under a minimum is let by, for numbers that don't come out even.
const SPARE: f64 = 0.001;

/// The vias and plated pads smaller than the board's fab can make.
pub(crate) fn problems(board: &Board, copper: &BoardCopper) -> Vec<Problem> {
    let limits = board.limits();
    let mut out = Vec::new();

    // By size, in tenths of a micron.
    let mut sizes: BTreeMap<(i64, i64), Vec<&Via>> = BTreeMap::new();
    let tenths = |v: f64| (v * 1e4).round() as i64;
    for via in copper.vias.iter().filter(|via| via.span.is_none()) {
        let size = (tenths(via.diameter), tenths(via.drill));
        sizes.entry(size).or_default().push(via);
    }
    for (size, vias) in sizes {
        let first = vias[0];
        let (who, have, are) = match vias.len() {
            1 => ("A via".to_string(), "has", "is"),
            n => (format!("{n} vias"), "have", "are"),
        };
        let mut add = |rule: Rule, message: String| {
            out.push(problem(
                rule,
                message,
                first,
                format!("via:{}:{}", size.0, size.1),
            ));
        };
        if first.drill < limits.drill - SPARE {
            add(
                Rule::SmallHole,
                format!(
                    "{who} {have} a {} mm hole (the fab's smallest is {} mm)",
                    mm(first.drill),
                    mm(limits.drill)
                ),
            );
        }
        if first.diameter < limits.via_diameter - SPARE {
            add(
                Rule::SmallVia,
                format!(
                    "{who} {are} {} mm across (the fab's smallest is {} mm)",
                    mm(first.diameter),
                    mm(limits.via_diameter)
                ),
            );
        }
        let (ring, least) = (first.ring(), board.least_via_ring());
        if ring < least - SPARE {
            add(
                Rule::ThinRing,
                format!(
                    "{who} {have} {} mm of copper round the hole (the fab needs {} mm)",
                    mm(ring),
                    mm(least)
                ),
            );
        }
    }

    let mut parts: BTreeMap<Uuid, Vec<&PadSite>> = BTreeMap::new();
    for pad in copper.pads.iter().filter(|p| !p.unplated) {
        parts.entry(pad.placement).or_default().push(pad);
    }
    for (placement, pads) in parts {
        let plated: Vec<(&PadSite, f64, f64)> = pads
            .iter()
            .filter_map(|pad| Some((*pad, pad.drill?, pad.ring()?)))
            .collect();
        let via = |hole: &PadSite| {
            pads.iter().any(|pad| {
                pad.index != hole.index
                    && pad.number == hole.number
                    && pad.drill.is_none()
                    && pad.contains(hole.hole)
            })
        };
        let holes = plated
            .iter()
            .map(|&(pad, drill, _)| (pad, drill, limits.drill));
        let rings = plated.iter().map(|&(pad, _, ring)| {
            let enough = ring >= limits.ring - SPARE;
            let least = if !enough && via(pad) {
                board.least_via_ring().min(limits.ring)
            } else {
                limits.ring
            };
            (pad, ring, least)
        });
        out.extend(worst(Rule::SmallHole, placement, holes, |v| {
            format!("a {v} mm hole")
        }));
        out.extend(worst(Rule::ThinRing, placement, rings, |v| {
            format!("{v} mm of copper round its hole")
        }));
    }
    out
}

/// The pad of part `placement` furthest under its least, of those in `all`
/// with what they have and need; `what` says it.
fn worst<'a>(
    rule: Rule,
    placement: Uuid,
    all: impl Iterator<Item = (&'a PadSite, f64, f64)>,
    what: impl Fn(String) -> String,
) -> Option<Problem> {
    let under: Vec<_> = all.filter(|(_, has, least)| has + SPARE < *least).collect();
    let by = |(_, has, least): &(&PadSite, f64, f64)| has - least;
    let (pad, has, least) = *under.iter().min_by(|a, b| by(a).total_cmp(&by(b)))?;
    let more = match under.len() - 1 {
        0 => String::new(),
        1 => ", and 1 more of its pads is under".to_string(),
        n => format!(", and {n} more of its pads are under"),
    };
    Some(Problem {
        at: pad.center,
        ..problem_at(
            rule,
            format!(
                "{} pad {} has {} (the fab needs {} mm){more}",
                pad.reference,
                pad.number,
                what(mm(has)),
                mm(least)
            ),
            format!("pads:{placement}"),
        )
    })
}

fn problem(rule: Rule, message: String, via: &Via, about: String) -> Problem {
    Problem {
        at: via.at,
        ..problem_at(rule, message, about)
    }
}

fn problem_at(rule: Rule, message: String, about: String) -> Problem {
    Problem {
        tracks: Vec::new(),
        error: true,
        message,
        at: crate::geometry::Pt::ORIGIN,
        rule,
        fix: None,
        key: rule.key(about),
    }
}

fn mm(v: f64) -> String {
    format!("{v:.2}")
}
