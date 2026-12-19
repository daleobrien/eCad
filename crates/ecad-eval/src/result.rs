//! A result line (one board × router, a line of `results.jsonl`) and a
//! run's header (`run.json`), as E1 of `docs/routing_evals_plan.md` sets
//! them out: written here, and read back by E2's compare.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::routers::Way;

/// One board routed by one router, and how it was judged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultLine {
    pub board: String,
    pub router: String,
    /// `ok`, `import_failed` or `panicked` (E1b adds `killed`, `crashed`).
    pub status: String,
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
    pub steps: u64,
    pub route_s: f64,
    /// CPU time routing, every thread; `None` where it can't be read.
    pub cpu_s: Option<f64>,
    pub fill_s: f64,
    pub refill_s: f64,
    /// Peak memory, megabytes: E1b, once each result has its own process.
    pub peak_mb: Option<f64>,
    pub copper: String,
    pub notes: usize,
    pub rule_notes: usize,
    pub custom_rules: bool,
    pub ways: Vec<Way>,
}

impl ResultLine {
    /// A short line for the terminal.
    pub fn summary(&self) -> String {
        if self.status != "ok" {
            return format!(
                "{} {}: {} {}",
                self.board,
                self.router,
                self.status,
                self.error.as_deref().unwrap_or("")
            );
        }
        format!(
            "{} {}: {}/{} routed, gate {}{}, {:.1} mm, {} vias, {} steps{}, route {:.1} s, fill {:.1}+{:.1} s",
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
    /// The settings file and its hash: E3.
    pub settings: Option<String>,
    pub machine: Machine,
    /// When it started, UTC, ISO 8601.
    pub started: String,
}

/// A run's budget.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Budget {
    /// Asks to go on before a router is stopped.
    pub steps: u64,
}

/// The machine a run ran on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub model: String,
    pub cores: usize,
}

/// `x` to `places` decimal places, for lines a person reads.
pub fn rounded(x: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (x * scale).round() / scale + 0.0
}
