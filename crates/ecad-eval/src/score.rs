//! Scoring (E2 of `docs/evals.md`): a board's verdict for one
//! router, its quality, a run's totals per router (and per split and
//! stackup), and the
//! ratios against a baseline (open, quality, time) as geometric means.

use std::collections::BTreeMap;

use ecad_core::tuning;
use serde::{Deserialize, Serialize};

use crate::result::ResultLine;

/// A board's verdict for one router, worst first: the first that applies
/// of failed (not `ok`), breaks rules (anything in the gate), clean
/// (nothing open), open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Failed,
    BreaksRules,
    Open,
    Clean,
}

impl Verdict {
    pub fn of(line: &ResultLine) -> Self {
        if line.status != "ok" {
            Self::Failed
        } else if line.gate > 0 {
            Self::BreaksRules
        } else if line.open == 0 {
            Self::Clean
        } else {
            Self::Open
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::BreaksRules => "breaks rules",
            Self::Open => "open",
            Self::Clean => "clean",
        }
    }
}

/// A clean board's quality: its length with each via weighed as
/// Candidates weighs it (`tuning`'s `cost.via_mm`). `None` on a board not clean.
pub fn quality(line: &ResultLine) -> Option<f64> {
    (Verdict::of(line) == Verdict::Clean)
        .then_some(line.length_mm + tuning::current().cost.via_mm * line.vias as f64)
}

/// The corpus's splits and the stackup groups, in the order a compare
/// shows them: each a name and its boards (`splits.json`, `groups.json`).
pub type Groups = Vec<(String, std::collections::HashSet<String>)>;

/// The splits (easy, medium, hard) and stackups (two-layer, four-layer)
/// of the corpus at `corpus`; none where a file is missing.
pub fn corpus_groups(corpus: &std::path::Path) -> Groups {
    let mut groups = Groups::new();
    for (file, names) in [
        ("splits.json", &["easy", "medium", "hard"][..]),
        ("groups.json", &["two-layer", "four-layer"][..]),
    ] {
        let Ok(text) = std::fs::read_to_string(corpus.join(file)) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        for name in names {
            if let Some(ids) = json[*name].as_array() {
                let ids = ids
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                groups.push((name.to_string(), ids));
            }
        }
    }
    groups
}

/// Median, 90th percentile and total of some times.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    pub median: f64,
    pub p90: f64,
    pub total: f64,
}

impl Spread {
    pub fn of(mut xs: Vec<f64>) -> Self {
        if xs.is_empty() {
            return Self::default();
        }
        xs.sort_by(f64::total_cmp);
        let at = |q: f64| xs[((xs.len() - 1) as f64 * q).round() as usize];
        Self {
            median: at(0.5),
            p90: at(0.9),
            total: xs.iter().sum(),
        }
    }
}

/// One router's totals over some lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub boards: usize,
    pub clean: usize,
    pub breaks_rules: usize,
    pub open: usize,
    pub failed: usize,
    /// Connections routed and wanted, on the lines that finished (`ok`).
    pub routed: usize,
    pub wanted: usize,
    pub route_s: Spread,
    pub cpu_s: Spread,
    pub peak_mb: Option<f64>,
}

impl Totals {
    pub fn of<'a>(lines: impl IntoIterator<Item = &'a ResultLine>) -> Self {
        let mut t = Self::default();
        let mut route = Vec::new();
        let mut cpu = Vec::new();
        for line in lines {
            t.boards += 1;
            match Verdict::of(line) {
                Verdict::Failed => t.failed += 1,
                Verdict::BreaksRules => t.breaks_rules += 1,
                Verdict::Open => t.open += 1,
                Verdict::Clean => t.clean += 1,
            }
            if line.status == "ok" {
                t.routed += line.wanted.saturating_sub(line.open);
                t.wanted += line.wanted;
                route.push(line.route_s);
                cpu.extend(line.cpu_s);
            }
            if let Some(mb) = line.peak_mb {
                t.peak_mb = Some(t.peak_mb.map_or(mb, |p: f64| p.max(mb)));
            }
        }
        t.route_s = Spread::of(route);
        t.cpu_s = Spread::of(cpu);
        t
    }

    /// Connections routed as a share of those wanted, 0 to 1.
    pub fn share(&self) -> f64 {
        if self.wanted == 0 {
            1.0
        } else {
            self.routed as f64 / self.wanted as f64
        }
    }
}

/// Lines by router, then board: the shape both sides of a compare take.
pub type ByRouter<'a> = BTreeMap<&'a str, BTreeMap<&'a str, &'a ResultLine>>;

/// `lines` by router, then board.
pub fn by_router(lines: &[ResultLine]) -> ByRouter<'_> {
    let mut map: ByRouter = BTreeMap::new();
    for line in lines {
        map.entry(line.router.as_str())
            .or_default()
            .insert(line.board.as_str(), line);
    }
    map
}

/// A geometric mean and how many it was over; `None` when over none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mean {
    pub value: f64,
    pub over: usize,
}

fn geometric_mean(ratios: &[f64]) -> Option<Mean> {
    (!ratios.is_empty()).then(|| Mean {
        value: (ratios.iter().map(|r| r.ln()).sum::<f64>() / ratios.len() as f64).exp(),
        over: ratios.len(),
    })
}

/// A run against a baseline, one router, on the boards in both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ratios {
    /// `(open_new + 1) / (open_base + 1)`, on boards finished in both.
    pub open: Option<Mean>,
    /// `q_new / q_base`, on boards clean in both.
    pub quality: Option<Mean>,
    /// How neat the tracks are (`neat.sum`), new over base, on boards with
    /// nothing open in either. Shown, but not part of better or worse.
    pub neat: Option<Mean>,
    /// Of those, the boards neater, and less neat.
    pub neater: (usize, usize),
    /// `cpu_new / cpu_base`, on boards taking 1 s or more in either.
    pub time: Option<Mean>,
}

impl Ratios {
    pub fn of(pairs: &[(&ResultLine, &ResultLine)]) -> Self {
        let mut open = Vec::new();
        let mut quality = Vec::new();
        let mut neat = Vec::new();
        let mut time = Vec::new();
        for (base, new) in pairs {
            if base.status == "ok" && new.status == "ok" {
                open.push((new.open as f64 + 1.0) / (base.open as f64 + 1.0));
            }
            if let (Some(b), Some(n)) = (self::quality(base), self::quality(new)) {
                if b > 0.0 && n > 0.0 {
                    quality.push(n / b);
                }
            }
            if let (Some(b), Some(n), 0) = (base.neat, new.neat, base.open + new.open) {
                neat.push((n.sum + NEAT_LEAST) / (b.sum + NEAT_LEAST));
            }
            if let (Some(b), Some(n)) = (base.cpu_s, new.cpu_s) {
                if b.max(n) >= 1.0 && b > 0.0 && n > 0.0 {
                    time.push(n / b);
                }
            }
        }
        Self {
            open: geometric_mean(&open),
            quality: geometric_mean(&quality),
            neater: (
                neat.iter().filter(|r| **r < 1.0).count(),
                neat.iter().filter(|r| **r > 1.0).count(),
            ),
            neat: geometric_mean(&neat),
            time: geometric_mean(&time),
        }
    }
}

/// Added to both sides of a neatness ratio, so that a board with next to no
/// marks doesn't count for everything.
const NEAT_LEAST: f64 = 0.05;

/// A time ratio over this is said at the top, whatever else changed.
pub const SLOWER: f64 = 1.25;

/// A clean board's quality ratio past this (either way) is worse or better.
pub const QUALITY_STEP: f64 = 1.02;

/// A board's CPU time is worse past this many times the base's…
pub const CPU_TIMES: f64 = 1.5;

/// …and this many seconds more.
pub const CPU_MORE_S: f64 = 2.0;

/// What changed on one board, base to new: reasons it is worse, and
/// reasons it is better. Worse if any reason is; better if none is and
/// one is better; else the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub worse: Vec<String>,
    pub better: Vec<String>,
}

impl Change {
    /// `times`: whether CPU times can be set side by side (the same
    /// machine and job count).
    pub fn of(base: &ResultLine, new: &ResultLine, times: bool) -> Self {
        let mut c = Self::default();
        let (vb, vn) = (Verdict::of(base), Verdict::of(new));
        let verdict = format!("{} → {}", vb.text(), vn.text());
        match vn.cmp(&vb) {
            std::cmp::Ordering::Less => c.worse.push(verdict),
            std::cmp::Ordering::Greater => c.better.push(verdict),
            std::cmp::Ordering::Equal => {}
        }
        if base.status == "ok" && new.status == "ok" {
            let open = format!("open {} → {}", base.open, new.open);
            match new.open.cmp(&base.open) {
                std::cmp::Ordering::Greater => c.worse.push(open),
                std::cmp::Ordering::Less => c.better.push(open),
                std::cmp::Ordering::Equal => {}
            }
            let risen: Vec<String> = new
                .gate_by_rule
                .iter()
                .filter_map(|(rule, &n)| {
                    let was = base.gate_by_rule.get(rule).copied().unwrap_or(0);
                    (n > was).then(|| format!("{rule} {was} → {n}"))
                })
                .collect();
            if !risen.is_empty() {
                c.worse
                    .push(format!("new gate problems: {}", risen.join(", ")));
            } else if new.gate < base.gate {
                c.better.push(format!("gate {} → {}", base.gate, new.gate));
            }
        }
        if let (Some(b), Some(n)) = (quality(base), quality(new)) {
            if b > 0.0 {
                let ratio = n / b;
                let text = format!("quality {b:.1} → {n:.1} mm ({ratio:.3})");
                if ratio > QUALITY_STEP {
                    c.worse.push(text);
                } else if ratio < 1.0 / QUALITY_STEP {
                    c.better.push(text);
                }
            }
        }
        if times {
            if let (Some(b), Some(n)) = (base.cpu_s, new.cpu_s) {
                if n > CPU_TIMES * b && n - b > CPU_MORE_S {
                    c.worse.push(format!("CPU {b:.1} → {n:.1} s"));
                }
            }
        }
        c
    }

    pub fn is_worse(&self) -> bool {
        !self.worse.is_empty()
    }

    pub fn is_better(&self) -> bool {
        self.worse.is_empty() && !self.better.is_empty()
    }
}

/// A router's one-line verdict, base to new: better or worse by the
/// first that differs of fewer boards failed (a board killed that now
/// finishes and breaks a rule is better), fewer breaking rules, more
/// clean, a lower
/// open ratio, a lower quality ratio; everything that differs is said.
pub fn run_verdict(base: &Totals, new: &Totals, ratios: &Ratios) -> String {
    let mut direction: Option<bool> = None;
    let mut said = Vec::new();
    let mut decide = |better: bool, text: String| {
        direction.get_or_insert(better);
        said.push(text);
    };
    let failed = new.failed as i64 - base.failed as i64;
    if failed != 0 {
        decide(
            failed < 0,
            format!(
                "{} {} failed",
                failed.abs(),
                if failed < 0 { "fewer" } else { "more" }
            ),
        );
    }
    let breaks = new.breaks_rules as i64 - base.breaks_rules as i64;
    if breaks != 0 {
        decide(
            breaks < 0,
            format!(
                "{} {} breaking rules",
                breaks.abs(),
                if breaks < 0 { "fewer" } else { "more" }
            ),
        );
    }
    let clean = new.clean as i64 - base.clean as i64;
    if clean != 0 {
        decide(
            clean > 0,
            format!(
                "{} {} clean",
                clean.abs(),
                if clean > 0 { "more" } else { "fewer" }
            ),
        );
    }
    for (name, mean) in [("open", ratios.open), ("quality", ratios.quality)] {
        if let Some(m) = mean {
            if (m.value - 1.0).abs() > 1e-9 {
                decide(m.value < 1.0, format!("{name} ratio {:.3}", m.value));
            }
        }
    }
    let head = match direction {
        Some(true) => "better",
        Some(false) => "worse",
        None if said.is_empty() => return "same".into(),
        None => "mixed",
    };
    format!("{head}: {}", said.join(", "))
}
