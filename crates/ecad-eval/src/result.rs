//! A result line (one board × router, a line of `results.jsonl`), a run's
//! header (`run.json`) and its budget, as E1 of `docs/evals.md`
//! sets them out: written here, read back by `--resume` and `--repeat`,
//! and by E2's compare.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::routers::{Crossing, Way};

/// One board routed by one router, and how it was judged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultLine {
    pub board: String,
    pub router: String,
    /// Which time this board × router was routed, with `--repeat`: 2 and
    /// on are written to `results.<pass>.jsonl`; 1 (or 0, unset) isn't
    /// written.
    #[serde(skip_serializing_if = "is_first")]
    pub pass: usize,
    /// `ok`, `import_failed`, `panicked` (caught in the child), `killed`
    /// (past its limit, by the parent) or `crashed` (the child died with no
    /// line).
    pub status: String,
    /// Where a killed or crashed child had got to: `import`, `fill`,
    /// `check` (the problems it starts with), `route`, `judge` (which
    /// refills) or `picture`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// What went wrong, when it isn't `ok`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Whether the budget stopped the router.
    pub stopped: bool,
    pub wanted: usize,
    pub open: usize,
    /// The corpus's count of connections on the unrouted board (KiCad's,
    /// from the TraceMaker baseline), set beside `wanted`, never mixed.
    pub kicad_connections: Option<u64>,
    pub gate: usize,
    pub gate_by_rule: BTreeMap<String, usize>,
    pub relaxed_problems: usize,
    pub other: BTreeMap<String, usize>,
    pub length_mm: f64,
    pub direct_mm: f64,
    pub vias: usize,
    pub bends: usize,
    pub sharp: usize,
    pub worst_detour: f64,
    /// Pads that share another's way into their pour
    /// (`ecad_core::suggest::sharing`); `None` from before it was counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<usize>,
    pub steps: u64,
    /// Pin and gate swaps it made (Improve).
    #[serde(skip_serializing_if = "is_none_made")]
    pub swaps: usize,
    pub route_s: f64,
    /// CPU time routing, every thread; `None` where it can't be read.
    pub cpu_s: Option<f64>,
    pub fill_s: f64,
    pub refill_s: f64,
    /// The child's peak memory, MiB (`ru_maxrss`); `None` in process (the
    /// smoke test) or for a child that left no line.
    pub peak_mb: Option<f64>,
    pub copper: String,
    pub notes: usize,
    pub rule_notes: usize,
    pub custom_rules: bool,
    pub ways: Vec<Way>,
    /// Boards crossed and cleared (`cross-trials`, G1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crossing: Option<Crossing>,
    /// How unlike each other the boards bred ended: the share of nets that
    /// lie differently on two of them (`breed`, G3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variety: Option<f64>,
    /// How neat its tracks are, and what free play its routes have (N1 of
    /// `docs/neat_plan.md`); `None` with no copper, or from before there was
    /// a measure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neat: Option<Neat>,
    /// The best board so far each time there was a better one, and at the
    /// end (Improve and the routers that carry on from Route).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<Point>,
}

/// A board's [`ecad_core::neat::Neatness`] (lower is neater) and its routes'
/// [`ecad_core::suggest::FreePlay`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Neat {
    /// The terms weighed and added up.
    pub sum: f64,
    pub together: f64,
    pub in_line: f64,
    pub even: f64,
    pub calm: f64,
    pub exits: f64,
    pub alone: f64,
    pub stacked: f64,
    /// Routes the router laid at 45°, and those with any free play.
    pub routes: usize,
    pub free: usize,
    pub slide_mm: f64,
    pub flips: usize,
}

impl Neat {
    /// `laid`'s, with its copper as `copper`; `None` with no tracks.
    pub fn of(
        laid: &ecad_core::model::Drawing,
        footprints: &std::collections::HashMap<String, ecad_core::Footprint>,
        copper: &ecad_core::BoardCopper,
    ) -> Option<Self> {
        let neat = ecad_core::neat::neatness(copper);
        let play = ecad_core::suggest::free_play(laid, footprints);
        (neat.length > 0.0).then(|| Self {
            sum: rounded(neat.sum(), 4),
            together: rounded(neat.together, 4),
            in_line: rounded(neat.in_line, 4),
            even: rounded(neat.even, 4),
            calm: rounded(neat.calm, 4),
            exits: rounded(neat.exits, 4),
            alone: rounded(neat.alone, 4),
            stacked: rounded(neat.stacked, 4),
            routes: play.routes,
            free: play.free,
            slide_mm: rounded(play.slide, 1),
            flips: play.flips,
        })
    }
}

/// The best board a router had, after so much CPU time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub cpu_s: f64,
    pub open: usize,
    pub broken: usize,
    pub length_mm: f64,
    pub vias: usize,
}

impl ResultLine {
    /// This line as it would be had the router been stopped after `cpu_s`,
    /// by its trace. One that came to the end of what it had to try by
    /// then stays as it ended; `None` if it was stopped short of that, or
    /// had no board yet.
    pub fn at_cpu(&self, cpu_s: f64) -> Option<Self> {
        if self.status != "ok" {
            return Some(self.clone());
        }
        let last = self.trace.last()?;
        let end = last.cpu_s;
        if self.stopped && end < cpu_s {
            return None;
        }
        let at = self.trace.iter().rev().find(|p| p.cpu_s <= cpu_s)?;
        Some(Self {
            open: at.open,
            // The trace counts what the board came with too; `gate` doesn't.
            gate: (self.gate + at.broken).saturating_sub(last.broken),
            length_mm: at.length_mm,
            vias: at.vias,
            cpu_s: Some(end.min(cpu_s)),
            trace: Vec::new(),
            ..self.clone()
        })
    }

    /// A short line for the terminal.
    pub fn summary(&self) -> String {
        let pass = if self.pass > 1 {
            format!(" (pass {})", self.pass)
        } else {
            String::new()
        };
        if self.status != "ok" {
            return format!(
                "{} {}{pass}: {}{} {}",
                self.board,
                self.router,
                self.status,
                self.stage
                    .as_deref()
                    .map_or(String::new(), |s| format!(" in {s}")),
                self.error.as_deref().unwrap_or("")
            );
        }
        let peak = self
            .peak_mb
            .map_or(String::new(), |mb| format!(", {mb:.0} MiB"));
        format!(
            "{} {}{pass}: {}/{} routed, gate {}{}, {:.1} mm, {} vias, {} steps{}, route {:.1} s, fill {:.1}+{:.1} s{peak}",
            self.board,
            self.router,
            self.wanted.saturating_sub(self.open),
            self.wanted,
            self.gate,
            if self.gate_by_rule.is_empty() {
                String::new()
            } else {
                format!(" {:?}", self.gate_by_rule)
            },
            self.length_mm,
            self.vias,
            self.steps,
            if self.stopped { " (stopped)" } else { "" },
            self.route_s,
            self.fill_s,
            self.refill_s,
        )
    }
}

/// A run's header: what made it, and on what.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunHeader {
    pub name: String,
    pub ecad_commit: String,
    /// Whether eCad's tree had changes not committed.
    pub ecad_dirty: bool,
    pub corpus: String,
    pub corpus_commit: String,
    pub routers: Vec<String>,
    pub budget: Budget,
    pub jobs: usize,
    /// Threads each child routes on (`--threads`, set as `ECAD_THREADS`);
    /// 0 in runs from before it, which took every core each.
    pub threads: usize,
    /// How many times each board × router is routed, each in its own
    /// process (`--repeat`): 1, or 2 to check the copper repeats.
    pub repeat: usize,
    /// eCad drawings routed beside the corpus's boards (`--extra`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
    /// What `--settings` changed from routing's default tuning, as compact
    /// JSON (`Tuning::changes`); none for the defaults (E3).
    pub settings: Option<String>,
    pub machine: Machine,
    /// When it started, UTC, ISO 8601.
    pub started: String,
}

/// A run's budget: steps or seconds, never both.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Budget {
    /// Asks to go on before a router is stopped (`--steps`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<u64>,
    /// Wall time routing before a router is stopped (`--seconds`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
}

impl Budget {
    /// The flags that give a child this budget.
    pub fn args(&self) -> Vec<String> {
        match (self.steps, self.seconds) {
            (_, Some(s)) => vec!["--seconds".into(), s.to_string()],
            (Some(n), None) => vec!["--steps".into(), n.to_string()],
            (None, None) => Vec::new(),
        }
    }

    /// As a person reads it.
    pub fn text(&self) -> String {
        match (self.steps, self.seconds) {
            (_, Some(s)) => format!("{s} s"),
            (Some(n), None) => format!("{n} steps"),
            (None, None) => "no budget".into(),
        }
    }
}

/// The machine a run ran on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub model: String,
    pub cores: usize,
}

fn is_first(pass: &usize) -> bool {
    *pass <= 1
}

fn is_none_made(swaps: &usize) -> bool {
    *swaps == 0
}

/// `x` to `places` decimal places, for lines a person reads.
pub fn rounded(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (x * scale).round() / scale + 0.0
}

/// Where pass `pass`'s lines go: `results.jsonl`, then `results.2.jsonl`…
pub fn results_path(out: &Path, pass: usize) -> PathBuf {
    if pass <= 1 {
        out.join("results.jsonl")
    } else {
        out.join(format!("results.{pass}.jsonl"))
    }
}

/// Makes a results file safe to add to after its run was cut off, or it was
/// copied, part way through a line. That line goes, so it's routed again, or
/// gets its newline if that's all it lacked. Whether a line went.
pub fn mend_results(path: &Path) -> Result<bool> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1);
    let last = &bytes[whole..];
    if last.is_empty() {
        return Ok(false);
    }
    let mut file = OpenOptions::new()
        .append(true)
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    let finished = serde_json::from_slice::<ResultLine>(last).is_ok();
    if finished {
        file.write_all(b"\n")
    } else {
        file.set_len(whole as u64)
    }
    .with_context(|| format!("mending {}", path.display()))?;
    Ok(!finished)
}

/// The lines in a results file; none if it isn't there.
pub fn read_results(path: &Path) -> Result<Vec<ResultLine>> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).with_context(|| format!("a line of {}", path.display())))
        .collect()
}
