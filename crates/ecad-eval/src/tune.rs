//! E3c's search (`ecad-eval tune`, `docs/routing_evals_plan.md`): the
//! values to try for routing's knobs (`ecad_core::tuning` fields), each a
//! run with its own settings file, ranked against the default's run on
//! the same split by Scoring's order; and the held-out test a value kept
//! on train must pass, each look written to `crates/ecad-eval/tuning.md`.
//!
//! One knob at a time by default: each value alone, the rest left at the
//! default. With `--grid`, every mix of the knobs' values.

use std::fmt::Write as _;

use anyhow::{bail, Context, Result};
use ecad_core::tuning::Tuning;
use serde_json::Value;

use crate::result::ResultLine;
use crate::score::{run_verdict, Mean, Ratios, Totals, SLOWER};

/// A knob and the values to try: `group.field=v1,v2,…`.
#[derive(Clone, Debug, PartialEq)]
pub struct Knob {
    pub group: String,
    pub field: String,
    pub values: Vec<Value>,
}

impl Knob {
    pub fn parse(text: &str) -> Result<Self> {
        let (path, values) = text
            .split_once('=')
            .with_context(|| format!("--knob is group.field=v1,v2,…, not {text:?}"))?;
        let (group, field) = path
            .trim()
            .split_once('.')
            .with_context(|| format!("--knob {path:?} is not group.field"))?;
        let values = values
            .split(',')
            .map(|v| {
                serde_json::from_str(v.trim())
                    .with_context(|| format!("--knob {path}: {v:?} is not a number"))
            })
            .collect::<Result<Vec<Value>>>()?;
        if values.is_empty() {
            bail!("--knob {path} has no values");
        }
        Ok(Self {
            group: group.to_string(),
            field: field.to_string(),
            values,
        })
    }

    fn path(&self) -> String {
        format!("{}.{}", self.group, self.field)
    }
}

/// One run of a search: its label (`group.field=v`, mixes joined by
/// `+`) and its settings file's text; `None` for the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    pub label: String,
    pub settings: Option<String>,
}

impl Trial {
    pub fn default_run() -> Self {
        Self {
            label: "default".into(),
            settings: None,
        }
    }

    /// A trial setting each `(knob, value)`; refused if `Tuning` has no
    /// such field or it takes no such value.
    fn of(set: &[(&Knob, &Value)]) -> Result<Self> {
        let mut json = serde_json::Map::new();
        let mut label = Vec::new();
        for (knob, value) in set {
            let group = json
                .entry(knob.group.clone())
                .or_insert_with(|| Value::Object(Default::default()));
            group
                .as_object_mut()
                .expect("a group is an object")
                .insert(knob.field.clone(), (*value).clone());
            label.push(format!("{}={value}", knob.path()));
        }
        let text = Value::Object(json).to_string();
        Tuning::from_json(&text).with_context(|| format!("--knob {}", label.join(" ")))?;
        Ok(Self {
            label: label.join("+"),
            settings: Some(text),
        })
    }
}

/// The runs a search makes: the default first, then one per value of
/// each knob (or per mix, with `grid`).
pub fn trials(knobs: &[Knob], grid: bool) -> Result<Vec<Trial>> {
    let mut out = vec![Trial::default_run()];
    if grid {
        let mut mixes: Vec<Vec<(&Knob, &Value)>> = vec![Vec::new()];
        for knob in knobs {
            mixes = mixes
                .into_iter()
                .flat_map(|mix| {
                    knob.values.iter().map(move |v| {
                        let mut mix = mix.clone();
                        mix.push((knob, v));
                        mix
                    })
                })
                .collect();
        }
        for mix in mixes {
            out.push(Trial::of(&mix)?);
        }
    } else {
        for knob in knobs {
            for value in &knob.values {
                out.push(Trial::of(&[(knob, value)])?);
            }
        }
    }
    Ok(out)
}

/// A trial's run set against the default's, one router.
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub base: Totals,
    pub totals: Totals,
    pub ratios: Ratios,
    /// Boards in both runs.
    pub over: usize,
}

impl Row {
    /// `lines` against `default` for `router`, on the boards in both.
    pub fn of(label: &str, default: &[ResultLine], lines: &[ResultLine], router: &str) -> Self {
        let pairs: Vec<(&ResultLine, &ResultLine)> = default
            .iter()
            .filter(|b| b.router == router)
            .filter_map(|b| {
                let n = lines
                    .iter()
                    .find(|n| n.router == router && n.board == b.board)?;
                Some((b, n))
            })
            .collect();
        Self {
            label: label.to_string(),
            base: Totals::of(pairs.iter().map(|p| p.0)),
            totals: Totals::of(pairs.iter().map(|p| p.1)),
            ratios: Ratios::of(&pairs),
            over: pairs.len(),
        }
    }

    /// Scoring's order, smallest best: fewer failed, fewer breaking
    /// rules, more clean, then the open and quality ratios (1 when there
    /// are none).
    fn key(&self) -> (usize, usize, std::cmp::Reverse<usize>, f64, f64) {
        let ratio = |m: Option<Mean>| m.map_or(1.0, |m| m.value);
        (
            self.totals.failed,
            self.totals.breaks_rules,
            std::cmp::Reverse(self.totals.clean),
            ratio(self.ratios.open),
            ratio(self.ratios.quality),
        )
    }

    fn slower(&self) -> bool {
        self.ratios.time.is_some_and(|t| t.value > SLOWER)
    }
}

/// `rows` best first by Scoring's order (the default's row among them).
pub fn rank(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort_by(|a, b| {
        a.key()
            .partial_cmp(&b.key())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows
}

fn mean(m: Option<Mean>) -> String {
    m.map_or("–".to_string(), |m| format!("{:.3}", m.value))
}

/// The ranked rows as a markdown table, a time over [`SLOWER`] marked.
pub fn table(rows: &[Row], times: bool) -> String {
    let mut text = String::from(
        "| value | clean | breaks rules | open | failed | routed | open ratio | quality ratio | time ratio | against the default |\n|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for row in rows {
        let t = &row.totals;
        let time = if !times {
            "–".to_string()
        } else if row.slower() {
            format!("**{} slower**", mean(row.ratios.time))
        } else {
            mean(row.ratios.time)
        };
        let _ = writeln!(
            text,
            "| `{}` | {} | {} | {} | {} | {:.1}% | {} | {} | {time} | {} |",
            row.label,
            t.clean,
            t.breaks_rules,
            t.open,
            t.failed,
            100.0 * t.share(),
            mean(row.ratios.open),
            mean(row.ratios.quality),
            run_verdict(&row.base, &row.totals, &row.ratios),
        );
    }
    text
}

/// Why a value fails the held-out test, against the default on held-out:
/// no more boards failed or breaking rules, no fewer clean, open and
/// quality ratios at most 1, a time ratio under [`SLOWER`]. Empty if it
/// passes.
pub fn held_out_fails(row: &Row) -> Vec<String> {
    let (b, n) = (&row.base, &row.totals);
    let mut fails = Vec::new();
    if n.failed > b.failed {
        fails.push(format!("failed {} → {}", b.failed, n.failed));
    }
    if n.breaks_rules > b.breaks_rules {
        fails.push(format!(
            "breaking rules {} → {}",
            b.breaks_rules, n.breaks_rules
        ));
    }
    if n.clean < b.clean {
        fails.push(format!("clean {} → {}", b.clean, n.clean));
    }
    for (name, m) in [("open", row.ratios.open), ("quality", row.ratios.quality)] {
        if let Some(m) = m.filter(|m| m.value > 1.0 + 1e-9) {
            fails.push(format!("{name} ratio {:.3}", m.value));
        }
    }
    if row.slower() {
        fails.push(format!("time ratio {}", mean(row.ratios.time)));
    }
    fails
}

/// How many looks at held-out `tuning.md` has recorded (a `## ` heading
/// each).
pub fn looks(tuning_md: &str) -> usize {
    tuning_md.lines().filter(|l| l.starts_with("## ")).count()
}

/// A look at held-out, as `tuning.md` records it.
pub fn look_entry(n: usize, when: &str, router: &str, commit: &str, row: &Row) -> String {
    let fails = held_out_fails(row);
    let (b, t) = (&row.base, &row.totals);
    format!(
        "## {n}. `{}` for `{router}`, {when}\n\n\
         - At `{commit}`, on held-out's {} boards. Default → this value: clean {} → {}, \
         breaking rules {} → {}, open {} → {}, failed {} → {}; ratios open {}, quality {}, time {}.\n\
         - Held-out test: **{}**.\n\
         - Train: (the train run's numbers).\n\
         - Kept: (yes or no, and why).\n\n",
        row.label,
        row.over,
        b.clean,
        t.clean,
        b.breaks_rules,
        t.breaks_rules,
        b.open,
        t.open,
        b.failed,
        t.failed,
        mean(row.ratios.open),
        mean(row.ratios.quality),
        mean(row.ratios.time),
        if fails.is_empty() {
            "passes".to_string()
        } else {
            format!("fails ({})", fails.join(", "))
        },
    )
}
