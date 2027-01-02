//! Design Check, live: the schematic's rules ([`crate::design_check`]) and
//! the board's ([`crate::board_copper::BoardCopper::problems`], missing
//! footprints, overlapping courtyards) as one report, run as you work.
//!
//! Each problem says which [`Rule`] it breaks and why that matters, has a
//! key that names it, and may have an obvious [`Fix`]. A problem accepted
//! on purpose is waived with a reason (see [`crate::model::Waiver`]): it
//! moves to the report's waived list rather than disappearing. Connections
//! still to route are counted, not listed; the board's Connections card
//! lists them.

mod cutout;
pub(crate) mod keepout;
mod shoved;
#[cfg(test)]
mod tests;

pub use crate::findings::{Fix, Rule};
pub use shoved::check_shove;

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board_copper::{BoardCopper, Problem};
use crate::design_check::{DesignCheck, DesignIssue, Severity};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::Fill;
use crate::rules::NetLimits;

/// Where a problem is.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// On sheet `page` at `point` (sheet millimetres), about part `part`.
    Sheet {
        page: usize,
        point: Pt,
        part: Option<Uuid>,
    },
    /// On the board, which is on sheet `page`, at `at` (board millimetres).
    Board { page: usize, at: Pt },
}

impl Place {
    pub fn page(&self) -> usize {
        match self {
            Self::Sheet { page, .. } | Self::Board { page, .. } => *page,
        }
    }
}

/// A problem found.
#[derive(Clone, Debug)]
pub struct Issue {
    pub severity: Severity,
    pub rule: Rule,
    pub message: String,
    pub place: Place,
    pub fix: Option<Fix>,
    /// Names the problem, for waiving it: its rule and what it's about.
    pub key: String,
    /// The board tracks it's about, when laying them again could put it
    /// right (see [`Problem::tracks`]).
    pub tracks: Vec<Uuid>,
}

impl Issue {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Names its fix, if it has one: the problem's key, then what the fix
    /// would do ([`Fix::hash`]). A problem's key alone can come to name
    /// another pin (its part renumbered), whose fix is another.
    pub fn fix_key(&self) -> Option<String> {
        let fix = self.fix.as_ref()?;
        Some(format!("{}#{:016x}", self.key, fix.hash()))
    }
}

impl From<DesignIssue> for Issue {
    fn from(issue: DesignIssue) -> Self {
        Self {
            severity: issue.severity,
            rule: issue.rule,
            message: issue.message,
            place: Place::Sheet {
                page: issue.page,
                point: issue.point,
                part: issue.part,
            },
            fix: issue.fix,
            key: issue.key,
            tracks: Vec::new(),
        }
    }
}

impl Issue {
    fn on_board(problem: Problem, page: usize) -> Self {
        Self {
            severity: if problem.error {
                Severity::Error
            } else {
                Severity::Warning
            },
            rule: problem.rule,
            message: problem.message,
            place: Place::Board {
                page,
                at: problem.at,
            },
            fix: problem.fix,
            key: problem.key,
            tracks: problem.tracks,
        }
    }
}

/// What Design Check found.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Problems not waived, worst first.
    pub open: Vec<Issue>,
    /// Problems waived, with the reason given.
    pub waived: Vec<(Issue, String)>,
    /// Connections still to route on the board.
    pub unrouted: usize,
}

impl Report {
    pub fn errors(&self) -> usize {
        self.open.iter().filter(|i| i.is_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.open.len() - self.errors()
    }

    /// The status in a few words: "All good", or what's left
    /// ("7 to route · 1 error · 2 warnings").
    pub fn status(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.unrouted > 0 {
            parts.push(format!("{} to route", self.unrouted));
        }
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        if self.errors() > 0 {
            parts.push(count(self.errors(), "error", "errors"));
        }
        if self.warnings() > 0 {
            parts.push(count(self.warnings(), "warning", "warnings"));
        }
        if parts.is_empty() {
            "All good".into()
        } else {
            parts.join(" · ")
        }
    }
}

/// Check `drawing`, with the board's footprints from `footprints` and its
/// pours as filled (`fills`; without them, pours join their net's pads).
pub fn run(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    fills: Option<&[Fill]>,
) -> Report {
    let mut issues: Vec<Issue> = DesignCheck::run(drawing)
        .into_iter()
        .map(Issue::from)
        .collect();
    let mut unrouted = 0;
    for (problem, page) in board_problems(drawing, footprints, fills) {
        if problem.rule == Rule::Unrouted {
            unrouted += 1;
        } else {
            issues.push(Issue::on_board(problem, page));
        }
    }
    issues.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then(a.place.page().cmp(&b.place.page()))
            .then(a.rule.cmp(&b.rule))
            .then(a.message.cmp(&b.message))
    });
    // A problem found more than once (two tracks too close along several
    // of their pieces) is listed once.
    let mut seen: HashSet<String> = HashSet::new();
    issues.retain(|issue| seen.insert(issue.key.clone()));

    let mut report = Report {
        unrouted,
        ..Report::default()
    };
    for issue in issues {
        match drawing.waiver(&issue.key) {
            Some(waiver) => {
                let reason = waiver.reason.clone();
                report.waived.push((issue, reason));
            }
            None => report.open.push(issue),
        }
    }
    report
}

/// The board's problems, each with the sheet the board is on.
fn board_problems(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    fills: Option<&[Fill]>,
) -> Vec<(Problem, usize)> {
    let Some(page) = drawing.board_page_index() else {
        return Vec::new();
    };
    let Some(board) = drawing.pages[page].board.as_ref() else {
        return Vec::new();
    };
    let copper = BoardCopper::with_fills(drawing, footprints, fills);
    let netlist = Netlist::new(drawing);
    let limits = NetLimits::new(drawing, &netlist, board);
    // As it's made: with its corners rounded, if they are.
    let copper = match crate::corners::for_board(board, &copper, &limits) {
        Some(finished) => finished.copper,
        None => copper,
    };
    let mut problems = copper.problems(board, &limits, |n| {
        netlist
            .nets
            .get(n)
            .map(|net| net.name.clone())
            .unwrap_or_default()
    });
    let reference = |part: Uuid| {
        drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .find(|p| p.id == part)
            .and_then(|p| p.info.as_ref())
            .map(|info| info.reference())
            .unwrap_or_default()
    };
    problems.extend(crate::footprint_check::missing_footprints(
        board, footprints, reference,
    ));
    problems.extend(crate::courtyard::overlaps(board, footprints, reference));
    problems.extend(board.via_problems());
    let drops = crate::teardrop::for_board(board, &copper, &limits);
    problems.extend(crate::dfm::problems(
        board, &copper, footprints, &drops, fills,
    ));
    problems.extend(keepout::problems(board, &copper, footprints));
    problems.extend(cutout::problems(board));
    problems.extend(crate::lengths::problems(&crate::lengths::lengths(
        drawing, &netlist, &copper,
    )));
    problems.extend(crate::sizes::problems(board, &copper));
    problems.extend(crate::pad_gaps::problems(board, &copper));
    if let Some(fills) = fills {
        let supply = |n: usize| {
            let net = netlist.nets.get(n)?;
            let guess = crate::rules::guessed_base(drawing, net);
            let base = crate::rules::class_of(drawing, &net.name, guess).1;
            let named = crate::rules::named_as_supply(&net.name);
            (base.is_supply() || named).then(|| net.name.clone())
        };
        problems.extend(crate::pour_joins::problems(
            board, &copper, &limits, fills, supply,
        ));
        problems.extend(crate::return_path::problems(
            drawing, &netlist, board, &copper, fills,
        ));
    }
    problems.into_iter().map(|p| (p, page)).collect()
}
