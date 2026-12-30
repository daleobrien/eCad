//! The command line: its usage, the `--name value` flags after a command
//! and what they're read as, and the limits used when they're not given.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ecad_core::tuning;

use crate::picture::Pictures;
use crate::result::Budget;
use crate::routers::{self, Router};

/// Asks to go on before a router is stopped, unless `--steps` says
/// otherwise; set from E1a's first runs (see the plan).
pub const DEFAULT_STEPS: u64 = 5_000;

/// The wall time a child on a steps budget has before its grace: steps
/// have no clock, so a child gets this, unless `--limit` says otherwise.
pub const STEPS_LIMIT_S: f64 = 20.0 * 60.0;

/// How long past its budget a child runs before it's killed.
pub const GRACE_S: f64 = 5.0 * 60.0;

pub const USAGE: &str = "usage:
  ecad-eval one (--board <id> | --extra <drawing.ecad>) --router <r>
                [--steps N | --seconds S] [--settings file.json] [--corpus dir]
  ecad-eval run --name <n> [--routers r,…] [--boards part,…]
                [--split held-out|train|quick|core|all]
                [--steps N | --seconds S] [--jobs N] [--threads N]
                [--limit S] [--extra a.ecad,…] [--repeat N] [--resume]
                [--pictures failed|all] [--keep] [--settings file.json]
                [--corpus dir] [--at-cpu <times> --cpu-of <run>]
  ecad-eval compare <base> <new> [--router r [--base-router r]] [--md file]
                [--fail-on-worse] [--anyway] [--corpus dir]
                [--at-cpu <times> --cpu-of <run>]
  ecad-eval baseline <run> [--out file]
  ecad-eval split [--out file] [--check] [--corpus dir]
  ecad-eval tune --name <n> --router <r> --knob group.field=v1,v2,…
                [--knob …] [--grid] [--split quick|train|held-out]
                [--train <tune n>] and run's --steps, --jobs, --threads,
                --boards, --corpus
  ecad-eval neat <run> [--slide <n>] [--settings file.json]
  ecad-eval kicad <run> --out <dir> [--corpus dir]
  ecad-eval cases [--name <n>] [--only part,…] [--held-out] [--list]
                [--routers r,…] [--steps N | --seconds S] [--jobs N]
                [--pictures failed|all] [--settings file.json]
    (a <run> is a folder under evals/ or a path; a <base> or <new> may
    also be a baseline .json file)
routers: route, suggest-topo, suggest-maze, pathfinder, improve";

/// Flags that take no value.
pub const SWITCHES: [&str; 9] = [
    "resume",
    "child",
    "anyway",
    "fail-on-worse",
    "check",
    "grid",
    "held-out",
    "list",
    "keep",
];

/// Flags that may be given more than once, their values a line each.
pub const REPEATED: [&str; 1] = ["knob"];

/// The flags after the command: `--name value` each, or a switch alone.
#[derive(Clone)]
pub struct Flags(HashMap<String, String>);

impl Flags {
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut map = HashMap::new();
        let mut it = args.iter();
        while let Some(flag) = it.next() {
            let Some(name) = flag.strip_prefix("--") else {
                bail!("expected a --flag, not {flag:?}\n{USAGE}");
            };
            if SWITCHES.contains(&name) {
                map.insert(name.to_string(), String::new());
                continue;
            }
            let Some(value) = it.next() else {
                bail!("--{name} needs a value");
            };
            match map.get_mut(name) {
                Some(was) if REPEATED.contains(&name) => {
                    *was = format!("{was}\n{value}");
                }
                _ => {
                    map.insert(name.to_string(), value.clone());
                }
            }
        }
        Ok(Self(map))
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// These flags with `name` set to `value` (a switch: `""`).
    pub fn with(&self, name: &str, value: &str) -> Self {
        let mut map = self.0.clone();
        map.insert(name.to_string(), value.to_string());
        Self(map)
    }

    /// These flags without `names`.
    pub fn without(&self, names: &[&str]) -> Self {
        let mut map = self.0.clone();
        map.retain(|k, _| !names.contains(&k.as_str()));
        Self(map)
    }

    pub fn list(&self, name: &str) -> Option<Vec<String>> {
        self.get(name)
            .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
    }

    pub fn number<T: std::str::FromStr>(&self, name: &str, or: T) -> Result<T> {
        match self.get(name) {
            Some(n) => n
                .parse()
                .ok()
                .with_context(|| format!("--{name} takes a number, not {n:?}")),
            None => Ok(or),
        }
    }

    /// `--steps` or `--seconds`, not both; `DEFAULT_STEPS` without either.
    pub fn budget(&self) -> Result<Budget> {
        match (self.has("steps"), self.has("seconds")) {
            (true, true) => bail!("give --steps or --seconds, not both"),
            (_, true) => {
                let seconds: f64 = self.number("seconds", 0.0)?;
                if seconds <= 0.0 {
                    bail!("--seconds must be more than 0");
                }
                Ok(Budget {
                    steps: None,
                    seconds: Some(seconds),
                })
            }
            _ => Ok(Budget {
                steps: Some(self.number("steps", DEFAULT_STEPS)?),
                seconds: None,
            }),
        }
    }

    /// When a child is killed: after `--limit` seconds, else its budget's
    /// seconds (the seconds budget, else [`STEPS_LIMIT_S`]) and the grace.
    pub fn limit(&self, budget: &Budget) -> Result<Duration> {
        let grace = budget.seconds.unwrap_or(STEPS_LIMIT_S) + GRACE_S;
        Ok(Duration::from_secs_f64(
            self.number("limit", grace)?.max(0.0),
        ))
    }

    pub fn pictures(&self) -> Result<Pictures> {
        match self.get("pictures") {
            None => Ok(Pictures::Failed),
            Some(p) => {
                Pictures::by_name(p).with_context(|| format!("--pictures failed or all, not {p:?}"))
            }
        }
    }

    /// `--corpus`, else `ECAD_CORPUS`; `None` if neither is given.
    pub fn corpus(&self) -> Result<Option<PathBuf>> {
        let dir = match self.get("corpus") {
            Some(dir) => PathBuf::from(dir),
            None => match std::env::var_os("ECAD_CORPUS") {
                Some(dir) => PathBuf::from(dir),
                None => return Ok(None),
            },
        };
        if !dir.join("boards").is_dir() {
            bail!("{} has no boards folder", dir.display());
        }
        Ok(Some(dir))
    }

    pub fn routers(&self) -> Result<Vec<Router>> {
        match self.list("routers") {
            None => Ok(routers::ALL.to_vec()),
            Some(names) => names
                .iter()
                .map(|n| Router::by_name(n).with_context(|| format!("no router {n:?}\n{USAGE}")))
                .collect(),
        }
    }
}

/// The `--extra` drawings, each checked to be there.
pub fn extras(flags: &Flags) -> Result<Vec<PathBuf>> {
    let paths: Vec<PathBuf> = flags
        .list("extra")
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect();
    for path in &paths {
        if !path.is_file() {
            bail!("no drawing {}", path.display());
        }
    }
    Ok(paths)
}

/// The tuning `--settings` names (a JSON file naming only what it
/// changes from `Tuning::default()`), or none.
pub fn settings(flags: &Flags) -> Result<Option<tuning::Tuning>> {
    let Some(path) = flags.get("settings") else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let tuning = tuning::Tuning::from_json(&text).with_context(|| format!("--settings {path}"))?;
    Ok(Some(tuning))
}
