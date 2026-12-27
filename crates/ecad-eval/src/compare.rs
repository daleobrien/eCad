//! E2 of `docs/evals.md`: two runs (a run folder or
//! `baseline.json` each) set side by side per router: totals and ratios,
//! a one-line verdict, then every board that got worse, then those that
//! got better. Also `baseline.json` itself, written from a run: per
//! board × router what compare needs, and no geometry.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::result::{rounded, ResultLine, RunHeader};
use crate::score::{by_router, run_verdict, Change, Groups, Ratios, Totals, Verdict, SLOWER};

/// One side of a compare: a run's header and its first pass's lines.
pub struct Side {
    /// As given on the command line, for the report.
    pub label: String,
    pub header: RunHeader,
    pub lines: Vec<ResultLine>,
    /// The run's folder, for its pictures; none for a baseline file.
    pub dir: Option<PathBuf>,
}

impl Side {
    /// `what` is a `.json` baseline file, a run folder, or the name of a
    /// run under `evals`.
    pub fn load(what: &str, evals: &Path) -> Result<Self> {
        let path = Path::new(what);
        if path.is_file() {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("reading {}", path.display()))?;
            let file: Baseline = serde_json::from_str(&text)
                .with_context(|| format!("{} isn't a baseline file", path.display()))?;
            return Ok(Self {
                label: what.to_string(),
                header: file.header,
                lines: file.results.into_iter().map(ResultLine::from).collect(),
                dir: None,
            });
        }
        let dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            evals.join(what)
        };
        let header_path = dir.join("run.json");
        let text = std::fs::read_to_string(&header_path)
            .with_context(|| format!("no run {what:?} (no {})", header_path.display()))?;
        let header: RunHeader = serde_json::from_str(&text)
            .with_context(|| format!("reading {}", header_path.display()))?;
        let lines = crate::result::read_results(&dir.join("results.jsonl"))?;
        Ok(Self {
            label: what.to_string(),
            header,
            lines,
            dir: Some(dir),
        })
    }

    /// The CPU `router` took on each board it finished.
    pub fn cpu_of(&self, router: &str) -> HashMap<String, f64> {
        let lines = self.lines.iter();
        let lines = lines.filter(|l| l.router == router && l.status == "ok");
        lines
            .filter_map(|l| Some((l.board.clone(), l.cpu_s?)))
            .collect()
    }

    /// Its lines as they'd be had each been stopped after `times` the CPU
    /// `of` gives its board ([`ResultLine::at_cpu`]); a board that didn't
    /// run that far is said and left out.
    pub fn at_cpu(self, of: &HashMap<String, f64>, times: f64) -> Self {
        let lines = self.lines.iter().filter_map(|l| {
            let at = of.get(&l.board).and_then(|cpu| l.at_cpu(cpu * times));
            if at.is_none() {
                eprintln!("{}: {} {} left out", self.label, l.board, l.router);
            }
            at
        });
        Self {
            lines: lines.collect(),
            ..self
        }
    }

    /// The picture of a board × router, if this side has one.
    fn picture(&self, board: &str, router: &str) -> Option<PathBuf> {
        let path = self
            .dir
            .as_ref()?
            .join("svg")
            .join(format!("{board}.{router}.svg"));
        path.is_file().then_some(path)
    }
}

/// How a compare is asked for.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// Only this router.
    pub router: Option<String>,
    /// The base's router to set `router` against, when it's another.
    pub base_router: Option<String>,
    /// Go on though the budgets or settings differ.
    pub anyway: bool,
    /// Colour worse red and better green (a terminal).
    pub colour: bool,
    /// The corpus's splits and stackups, a totals row each.
    pub groups: Groups,
}

/// A compare's report and whether any board's verdict dropped.
pub struct Report {
    pub text: String,
    pub dropped: bool,
}

/// `base` against `new`, as Markdown (coloured when `asked.colour`).
pub fn compare(base: &Side, new: &Side, asked: &Asked) -> Result<Report> {
    if let (Some(from), Some(to)) = (&asked.base_router, &asked.router) {
        // The base's lines of that router stand in for this one's.
        let mut lines: Vec<ResultLine> = base.lines.clone();
        lines.retain(|l| l.router == *from);
        lines.iter_mut().for_each(|l| l.router = to.clone());
        let base = Side {
            label: format!("{} `{from}`", base.label),
            header: base.header.clone(),
            lines,
            dir: None,
        };
        let new = Side {
            label: format!("{} `{to}`", new.label),
            header: new.header.clone(),
            lines: new.lines.clone(),
            dir: new.dir.clone(),
        };
        let asked = Asked {
            base_router: None,
            ..asked.clone()
        };
        return compare(&base, &new, &asked);
    }
    let (hb, hn) = (&base.header, &new.header);
    let mut text = String::new();
    let mut refusals = Vec::new();
    if hb.budget != hn.budget {
        refusals.push(format!(
            "budgets differ: {} against {}",
            hb.budget.text(),
            hn.budget.text()
        ));
    }
    if hb.settings != hn.settings {
        refusals.push(format!(
            "settings differ: {} against {}",
            hb.settings.as_deref().unwrap_or("none"),
            hn.settings.as_deref().unwrap_or("none")
        ));
    }
    if !refusals.is_empty() && !asked.anyway {
        bail!("{}; --anyway to go on", refusals.join("; "));
    }
    let times = hb.machine == hn.machine && hb.jobs == hn.jobs && hb.threads == hn.threads;

    let _ = writeln!(text, "# {} → {}\n", base.label, new.label);
    for (label, h) in [("base", hb), ("new", hn)] {
        let _ = writeln!(
            text,
            "- {label}: `{}`{} at {}, {}, {} × {} cores, {} jobs on {}",
            short(&h.ecad_commit),
            if h.ecad_dirty { " (dirty)" } else { "" },
            h.started,
            h.budget.text(),
            h.machine.model,
            h.machine.cores,
            h.jobs,
            match h.threads {
                0 => "every core each".to_string(),
                1 => "1 thread each".to_string(),
                n => format!("{n} threads each"),
            }
        );
    }
    for refusal in &refusals {
        let _ = writeln!(text, "- **{refusal}** (`--anyway`)");
    }
    if !times {
        let _ = writeln!(
            text,
            "- Times are left out: the runs differ in machine, job or thread count."
        );
    }
    text.push('\n');

    let (rb, rn) = (by_router(&base.lines), by_router(&new.lines));
    let routers: BTreeSet<&str> = rb
        .keys()
        .chain(rn.keys())
        .copied()
        .filter(|r| asked.router.as_deref().is_none_or(|a| a == *r))
        .collect();
    if routers.is_empty() {
        bail!("no router to compare");
    }
    let mut dropped = false;
    for router in routers {
        let (Some(b), Some(n)) = (rb.get(router), rn.get(router)) else {
            let _ = writeln!(
                text,
                "## `{router}`\n\nIn {} only.\n",
                if rb.contains_key(router) {
                    "base"
                } else {
                    "new"
                }
            );
            continue;
        };
        let pairs: Vec<(&ResultLine, &ResultLine)> = b
            .iter()
            .filter_map(|(board, &lb)| Some((lb, *n.get(board)?)))
            .collect();
        let (tb, tn) = (
            Totals::of(pairs.iter().map(|p| p.0)),
            Totals::of(pairs.iter().map(|p| p.1)),
        );
        let ratios = Ratios::of(&pairs);
        let _ = writeln!(text, "## `{router}`\n");
        if let Some(t) = ratios.time.filter(|t| times && t.value > SLOWER) {
            let _ = writeln!(text, "**Slower: time ratio {:.2}.**\n", t.value);
        }
        let _ = writeln!(
            text,
            "**{}** on {} boards in both\n",
            run_verdict(&tb, &tn, &ratios),
            pairs.len()
        );
        totals_table(&mut text, &pairs, &asked.groups, times);
        let mean = |m: Option<crate::score::Mean>| {
            m.map_or("none".to_string(), |m| {
                format!("{:.3} ({})", m.value, m.over)
            })
        };
        let _ = writeln!(
            text,
            "Ratios (geometric mean, over boards): open {}, quality {}{}\n",
            mean(ratios.open),
            mean(ratios.quality),
            if times {
                format!(", time {}", mean(ratios.time))
            } else {
                String::new()
            }
        );

        if ratios.neat.is_some() {
            let (neater, less) = ratios.neater;
            let _ = writeln!(
                text,
                "Neatness, where nothing is open: ratio {} (under 1 is neater), {neater} boards neater, {less} less neat\n",
                mean(ratios.neat)
            );
        }

        let mut worse = Vec::new();
        let mut better = Vec::new();
        let mut same = 0;
        for &(lb, ln) in &pairs {
            let change = Change::of(lb, ln, times);
            if Verdict::of(ln) < Verdict::of(lb) {
                dropped = true;
            }
            if change.is_worse() {
                worse.push((lb, ln, change));
            } else if change.is_better() {
                better.push((lb, ln, change));
            } else {
                same += 1;
            }
        }
        if !worse.is_empty() {
            let _ = writeln!(text, "### Worse ({})\n", worse.len());
            for (lb, ln, change) in &worse {
                board_line(
                    &mut text,
                    base,
                    new,
                    lb,
                    ln,
                    &change.worse,
                    asked.colour,
                    RED,
                );
            }
            text.push('\n');
        }
        if !better.is_empty() {
            let _ = writeln!(text, "### Better ({})\n", better.len());
            for (lb, ln, change) in &better {
                board_line(
                    &mut text,
                    base,
                    new,
                    lb,
                    ln,
                    &change.better,
                    asked.colour,
                    GREEN,
                );
            }
            text.push('\n');
        }
        let _ = writeln!(text, "The same: {same}.\n");
        for (side, only, other) in [("base", b, n), ("new", n, b)] {
            let boards: Vec<&str> = only
                .keys()
                .filter(|board| !other.contains_key(*board))
                .copied()
                .collect();
            if !boards.is_empty() {
                let _ = writeln!(
                    text,
                    "In {side} only ({}): {}\n",
                    boards.len(),
                    boards.join(", ")
                );
            }
        }
    }
    Ok(Report { text, dropped })
}

const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const RESET: &str = "\x1b[0m";

/// A board that changed: why, both lines' numbers, and its picture.
#[allow(clippy::too_many_arguments)]
fn board_line(
    text: &mut String,
    base: &Side,
    new: &Side,
    lb: &ResultLine,
    ln: &ResultLine,
    why: &[String],
    colour: bool,
    shade: &str,
) {
    let (on, off) = if colour { (shade, RESET) } else { ("", "") };
    let _ = writeln!(text, "- {on}`{}`: {}{off}", ln.board, why.join("; "));
    for (label, l) in [("base", lb), ("new", ln)] {
        let _ = writeln!(text, "  - {label}: {}", numbers(l));
    }
    if let Some(p) = new
        .picture(&ln.board, &ln.router)
        .or_else(|| base.picture(&lb.board, &lb.router))
    {
        let _ = writeln!(text, "  - picture: {}", p.display());
    }
}

/// A line's numbers, short.
fn numbers(l: &ResultLine) -> String {
    if l.status != "ok" {
        return format!(
            "{}{}",
            l.status,
            l.stage
                .as_deref()
                .map_or(String::new(), |s| format!(" in {s}"))
        );
    }
    format!(
        "{}, {}/{} routed, gate {}, {:.1} mm, {} vias, {} steps{}, CPU {}",
        Verdict::of(l).text(),
        l.wanted.saturating_sub(l.open),
        l.wanted,
        l.gate,
        l.length_mm,
        l.vias,
        l.steps,
        if l.stopped { " (stopped)" } else { "" },
        l.cpu_s.map_or("?".into(), |s| format!("{s:.1} s"))
    )
}

/// The totals, base and new, over all the boards in both and by group.
fn totals_table(
    text: &mut String,
    pairs: &[(&ResultLine, &ResultLine)],
    groups: &Groups,
    times: bool,
) {
    let _ = write!(
        text,
        "| | boards | clean | breaking rules | open | failed | routed |"
    );
    if times {
        let _ = write!(text, " CPU s (median / p90 / total) | peak MiB |");
    }
    let _ = write!(text, "\n|---|---|---|---|---|---|---|");
    if times {
        let _ = write!(text, "---|---|");
    }
    text.push('\n');
    let mut rows = vec![("all", pairs.to_vec())];
    for (name, boards) in groups {
        let some: Vec<_> = pairs
            .iter()
            .filter(|p| boards.contains(&p.1.board))
            .copied()
            .collect();
        if !some.is_empty() && some.len() < pairs.len() {
            rows.push((name.as_str(), some));
        }
    }
    for (name, some) in rows {
        for (label, t) in [
            ("base", Totals::of(some.iter().map(|p| p.0))),
            ("new", Totals::of(some.iter().map(|p| p.1))),
        ] {
            let _ = write!(
                text,
                "| {name} {label} | {} | {} | {} | {} | {} | {} of {} ({:.1}%) |",
                t.boards,
                t.clean,
                t.breaks_rules,
                t.open,
                t.failed,
                t.routed,
                t.wanted,
                100.0 * t.share()
            );
            if times {
                let _ = write!(
                    text,
                    " {:.1} / {:.1} / {:.0} | {} |",
                    t.cpu_s.median,
                    t.cpu_s.p90,
                    t.cpu_s.total,
                    t.peak_mb.map_or("?".into(), |m| format!("{m:.0}"))
                );
            }
            text.push('\n');
        }
    }
    text.push('\n');
}

fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// `baseline.json`: a run's header and, per board × router, what compare
/// needs. No geometry, so nothing of the boards' own goes in the repo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    pub header: RunHeader,
    pub results: Vec<BaselineLine>,
}

/// One board × router in `baseline.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaselineLine {
    pub board: String,
    pub router: String,
    pub verdict: Option<Verdict>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    pub stopped: bool,
    pub wanted: usize,
    pub open: usize,
    pub kicad_connections: Option<u64>,
    pub gate: usize,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub gate_by_rule: std::collections::BTreeMap<String, usize>,
    pub length_mm: f64,
    pub direct_mm: f64,
    pub vias: usize,
    pub steps: u64,
    pub route_s: f64,
    pub cpu_s: Option<f64>,
    pub peak_mb: Option<f64>,
    pub copper: String,
}

impl From<&ResultLine> for BaselineLine {
    fn from(l: &ResultLine) -> Self {
        Self {
            board: l.board.clone(),
            router: l.router.clone(),
            verdict: Some(Verdict::of(l)),
            status: l.status.clone(),
            stage: l.stage.clone(),
            stopped: l.stopped,
            wanted: l.wanted,
            open: l.open,
            kicad_connections: l.kicad_connections,
            gate: l.gate,
            gate_by_rule: l.gate_by_rule.clone(),
            length_mm: l.length_mm,
            direct_mm: l.direct_mm,
            vias: l.vias,
            steps: l.steps,
            route_s: l.route_s,
            cpu_s: l.cpu_s,
            peak_mb: l.peak_mb,
            copper: l.copper.clone(),
        }
    }
}

impl From<BaselineLine> for ResultLine {
    fn from(l: BaselineLine) -> Self {
        Self {
            board: l.board,
            router: l.router,
            status: l.status,
            stage: l.stage,
            stopped: l.stopped,
            wanted: l.wanted,
            open: l.open,
            kicad_connections: l.kicad_connections,
            gate: l.gate,
            gate_by_rule: l.gate_by_rule,
            length_mm: l.length_mm,
            direct_mm: l.direct_mm,
            vias: l.vias,
            steps: l.steps,
            route_s: l.route_s,
            cpu_s: l.cpu_s,
            peak_mb: l.peak_mb,
            copper: l.copper,
            ..Self::default()
        }
    }
}

impl Baseline {
    /// From a run, its lines sorted by board then router. The corpus's
    /// path (the machine's own) is left out.
    pub fn of(side: &Side) -> Result<Self> {
        if side.header.budget.steps.is_none() || side.header.budget.seconds.is_some() {
            bail!(
                "a baseline is a steps budget, so it compares on any machine; {} has {}",
                side.label,
                side.header.budget.text()
            );
        }
        let mut results: Vec<BaselineLine> = side.lines.iter().map(BaselineLine::from).collect();
        results.sort_by(|a, b| (&a.board, &a.router).cmp(&(&b.board, &b.router)));
        let mut header = side.header.clone();
        header.corpus = String::new();
        Ok(Self { header, results })
    }

    /// As written: the header, then a line per result, so a change to the
    /// baseline diffs a line a board × router.
    pub fn text(&self) -> Result<String> {
        let mut text = format!(
            "{{\n\"header\": {},\n\"results\": [\n",
            serde_json::to_string(&self.header)?
        );
        for (i, line) in self.results.iter().enumerate() {
            let mut line = line.clone();
            line.length_mm = rounded(line.length_mm, 3);
            line.direct_mm = rounded(line.direct_mm, 3);
            text.push_str(&serde_json::to_string(&line)?);
            text.push_str(if i + 1 < self.results.len() {
                ",\n"
            } else {
                "\n"
            });
        }
        text.push_str("]\n}\n");
        Ok(text)
    }
}
