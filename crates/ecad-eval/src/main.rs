//! `ecad-eval`: eCad's routers run on the KiCad corpus's unrouted boards
//! and judged, a JSON line per board × router (E1 of
//! `docs/evals.md`). The commands:
//!
//! - `ecad-eval one --board <id> --router <r> [--steps N | --seconds S]
//!   [--settings file.json]` routes one board with one router, in this
//!   process, and prints its
//!   line. `--extra <drawing.ecad>` in place of `--board` routes an eCad
//!   drawing. `run` starts it as a child with `--child` (stage lines too),
//!   `--out <dir>` (where its notes and picture go), `--pictures` and
//!   `--pass`.
//! - `ecad-eval run --name <n> [--routers r,…] [--boards part,…] [--split s]
//!   [--steps N | --seconds S] [--jobs N] [--threads N] [--limit S]
//!   [--extra a.ecad,…] [--repeat 2] [--resume] [--pictures failed|all]
//!   [--settings file.json] [--at-cpu 2 --cpu-of <run>]` routes the boards
//!   whose ids hold any `part` (a `part` that is a whole id names that
//!   board alone; every board by default) with each router,
//!   each board × router a child of its own, `--jobs` at once (half the
//!   cores by default) on `--threads` threads each (`ECAD_THREADS`, for
//!   Route's ways and PathFinder's searches; the cores over the jobs by default, so the
//!   children don't oversubscribe the box), and writes `evals/<n>/` at the repo's root
//!   (git-ignored; `ECAD_EVAL_DIR` moves it): `run.json`,
//!   `results.jsonl` (`results.<pass>.jsonl` for repeats), `repeat.txt`,
//!   `notes/<board>.txt` and `svg/<board>.<router>.svg`. `--at-cpu 2
//!   --cpu-of <run>` stops what carries on from Route at 2 times the CPU
//!   `improve` took on the board in that run.
//!
//! - `ecad-eval compare <base> <new> [--router r [--base-router r]] [--md file]
//!   [--fail-on-worse] [--anyway]` sets two runs (each a run under
//!   `evals/`, a folder, or a `baseline.json`) side by side per router:
//!   totals, ratios and a verdict, then the boards worse and better (E2).
//!   `--at-cpu 2 --cpu-of <run>` reads each side's traces at 2 times the
//!   CPU `improve` took on the board in that run.
//! - `ecad-eval baseline <run> [--out file]` writes the run as
//!   `crates/ecad-eval/baseline.json`.
//! - `ecad-eval split [--out file] [--check]` deals the corpus's boards
//!   into held-out, train, quick and core (`split`, E3b) and writes
//!   `crates/ecad-eval/splits.json`, or checks the committed one; `run
//!   --split <name>` runs one of them (`all`, every board).
//! - `ecad-eval tune --name <n> --router <r> --knob group.field=v1,v2,…
//!   [--grid] [--split quick|train|held-out] [--train <n>]` runs each
//!   value of the knobs (`tune`, E3c) and the default as runs under
//!   `evals/<n>/`, and ranks them in `evals/<n>/tune.md`; a look at
//!   held-out is written to `crates/ecad-eval/tuning.md`.
//! - `ecad-eval cases [--name n] [--only part,…] [--held-out] [--list]`
//!   routes the small cases with known answers (`cases`, E4) with each
//!   router, in this process and with no corpus, and prints a table per
//!   family; `--list` only names them.
//!
//! `--settings` is routing's tuning for the run (`ecad_core::tuning`, E3):
//! a JSON file naming only what it changes; `run` records what it changes
//! in `run.json` and gives the file to each child, which sets it before
//! routing.
//!
//! The corpus is `--corpus <dir>`, else `ECAD_CORPUS`. With
//! `ECAD_EVAL_SHOW` set, each gate problem is printed as it's found.
//! `ECAD_EVAL_COMMIT`, `ECAD_EVAL_DIRTY` and `ECAD_EVAL_MACHINE` say, in
//! `run.json`, what a tree with no `.git` was and what it ran on
//! (`scripts/aws/eval_ec2.sh` sets them).
//!
//! `board` makes a board ready, `routers` routes it, `judge` judges what
//! was routed, `picture` draws it, `pool` runs the children, and `result`
//! holds the lines written; `score` and `compare` are E2.

mod board;
mod cases;
mod compare;
mod judge;
mod maps;
mod picture;
mod pool;
mod result;
mod routers;
mod score;
mod split;
#[cfg(test)]
mod tests;
mod tune;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use ecad_core::tuning;

use board::Ready;
use picture::Pictures;
use result::{rounded, Budget, Machine, ResultLine, RunHeader};
use routers::Router;

/// Asks to go on before a router is stopped, unless `--steps` says
/// otherwise; set from E1a's first runs (see the plan).
pub const DEFAULT_STEPS: u64 = 5_000;

/// The wall time a child on a steps budget has before its grace: steps
/// have no clock, so a child gets this, unless `--limit` says otherwise.
pub const STEPS_LIMIT_S: f64 = 20.0 * 60.0;

/// How long past its budget a child runs before it's killed.
pub const GRACE_S: f64 = 5.0 * 60.0;

/// Whether this process is a child of `run`, which reads its stages.
static CHILD: AtomicBool = AtomicBool::new(false);

/// In a child, say the stage it has got to (`pool` keeps the last, for
/// a child it kills).
pub fn stage(name: &str) {
    if CHILD.load(Ordering::Relaxed) {
        println!("stage {name}");
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        bail!("{USAGE}");
    };
    let rest = &args[1..];
    let leading = rest.iter().take_while(|a| !a.starts_with("--")).count();
    let (positional, rest) = rest.split_at(leading);
    let flags = Flags::parse(rest)?;
    match (command.as_str(), positional) {
        ("one", []) => one(&flags),
        ("run", []) => run(&flags),
        ("compare", [base, new]) => compare_runs(base, new, &flags),
        ("baseline", [run]) => write_baseline(run, &flags),
        ("split", []) => write_splits(&flags),
        ("tune", []) => tune(&flags),
        ("cases", []) => cases::run::cases(&flags),
        ("one" | "run" | "compare" | "baseline" | "split" | "tune" | "cases", _) => {
            bail!("{command}: wrong arguments {positional:?}\n{USAGE}")
        }
        _ => bail!("no command {command:?}\n{USAGE}"),
    }
}

const USAGE: &str = "usage:
  ecad-eval one (--board <id> | --extra <drawing.ecad>) --router <r>
                [--steps N | --seconds S] [--settings file.json] [--corpus dir]
  ecad-eval run --name <n> [--routers r,…] [--boards part,…]
                [--split held-out|train|quick|core|all]
                [--steps N | --seconds S] [--jobs N] [--threads N]
                [--limit S] [--extra a.ecad,…] [--repeat N] [--resume]
                [--pictures failed|all] [--settings file.json] [--corpus dir]
                [--at-cpu <times> --cpu-of <run>]
  ecad-eval compare <base> <new> [--router r [--base-router r]] [--md file]
                [--fail-on-worse] [--anyway] [--corpus dir]
                [--at-cpu <times> --cpu-of <run>]
  ecad-eval baseline <run> [--out file]
  ecad-eval split [--out file] [--check] [--corpus dir]
  ecad-eval tune --name <n> --router <r> --knob group.field=v1,v2,…
                [--knob …] [--grid] [--split quick|train|held-out]
                [--train <tune n>] and run's --steps, --jobs, --threads,
                --boards, --corpus
  ecad-eval cases [--name <n>] [--only part,…] [--held-out] [--list]
                [--routers r,…] [--steps N | --seconds S] [--jobs N]
                [--pictures failed|all] [--settings file.json]
    (a <run> is a folder under evals/ or a path; a <base> or <new> may
    also be a baseline .json file)
routers: route, suggest-topo, suggest-maze, pathfinder, improve";

/// Flags that take no value.
const SWITCHES: [&str; 8] = [
    "resume",
    "child",
    "anyway",
    "fail-on-worse",
    "check",
    "grid",
    "held-out",
    "list",
];

/// Flags that may be given more than once, their values a line each.
const REPEATED: [&str; 1] = ["knob"];

/// The flags after the command: `--name value` each, or a switch alone.
#[derive(Clone)]
struct Flags(HashMap<String, String>);

impl Flags {
    fn parse(args: &[String]) -> Result<Self> {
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

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// These flags with `name` set to `value` (a switch: `""`).
    fn with(&self, name: &str, value: &str) -> Self {
        let mut map = self.0.clone();
        map.insert(name.to_string(), value.to_string());
        Self(map)
    }

    /// These flags without `names`.
    fn without(&self, names: &[&str]) -> Self {
        let mut map = self.0.clone();
        map.retain(|k, _| !names.contains(&k.as_str()));
        Self(map)
    }

    fn list(&self, name: &str) -> Option<Vec<String>> {
        self.get(name)
            .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
    }

    fn number<T: std::str::FromStr>(&self, name: &str, or: T) -> Result<T> {
        match self.get(name) {
            Some(n) => n
                .parse()
                .ok()
                .with_context(|| format!("--{name} takes a number, not {n:?}")),
            None => Ok(or),
        }
    }

    /// `--steps` or `--seconds`, not both; `DEFAULT_STEPS` without either.
    fn budget(&self) -> Result<Budget> {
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
    fn limit(&self, budget: &Budget) -> Result<Duration> {
        let grace = budget.seconds.unwrap_or(STEPS_LIMIT_S) + GRACE_S;
        Ok(Duration::from_secs_f64(
            self.number("limit", grace)?.max(0.0),
        ))
    }

    fn pictures(&self) -> Result<Pictures> {
        match self.get("pictures") {
            None => Ok(Pictures::Failed),
            Some(p) => {
                Pictures::by_name(p).with_context(|| format!("--pictures failed or all, not {p:?}"))
            }
        }
    }

    /// `--corpus`, else `ECAD_CORPUS`; `None` if neither is given.
    fn corpus(&self) -> Result<Option<PathBuf>> {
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

    fn routers(&self) -> Result<Vec<Router>> {
        match self.list("routers") {
            None => Ok(routers::ALL.to_vec()),
            Some(names) => names
                .iter()
                .map(|n| Router::by_name(n).with_context(|| format!("no router {n:?}\n{USAGE}")))
                .collect(),
        }
    }
}

/// A board to route: a corpus board, or an eCad drawing (`--extra`).
#[derive(Clone, Debug)]
enum BoardRef {
    Corpus { id: String, dir: PathBuf },
    Extra(PathBuf),
}

impl BoardRef {
    /// Its id in result lines and file names: the corpus's, or the
    /// drawing's file name without `.ecad`.
    fn id(&self) -> String {
        match self {
            Self::Corpus { id, .. } => id.clone(),
            Self::Extra(path) => path
                .file_stem()
                .map_or_else(|| "extra".into(), |s| s.to_string_lossy().into_owned()),
        }
    }

    /// The flags that name it to a child.
    fn args(&self) -> Vec<String> {
        match self {
            Self::Corpus { id, .. } => vec!["--board".into(), id.clone()],
            Self::Extra(path) => vec!["--extra".into(), path.display().to_string()],
        }
    }

    fn load(&self) -> Result<Ready> {
        match self {
            Self::Corpus { dir, .. } => Ready::from_corpus(dir),
            Self::Extra(path) => Ready::from_ecad(path),
        }
    }

    /// Its file's size, so the biggest start first.
    fn size(&self) -> u64 {
        let file = match self {
            Self::Corpus { dir, .. } => dir.join("unrouted.kicad_pcb"),
            Self::Extra(path) => path.clone(),
        };
        std::fs::metadata(file).map_or(0, |m| m.len())
    }
}

/// The `--extra` drawings, each checked to be there.
fn extras(flags: &Flags) -> Result<Vec<PathBuf>> {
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

/// `one`: a board, a router, a line printed.
fn one(flags: &Flags) -> Result<()> {
    if let Some(tuning) = settings(flags)? {
        if tuning::set(tuning).is_err() {
            bail!("routing's tuning was read before --settings was");
        }
    }
    if flags.has("child") {
        CHILD.store(true, Ordering::Relaxed);
        // The parent holds stdin open; when it closes, the parent has gone.
        std::thread::spawn(|| {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            std::process::exit(3);
        });
    }
    let corpus = flags.corpus()?;
    let board = match (flags.get("extra"), flags.get("board")) {
        (Some(path), None) => BoardRef::Extra(PathBuf::from(path)),
        (None, Some(asked)) => {
            let corpus = corpus
                .as_deref()
                .context("give --corpus or set ECAD_CORPUS")?;
            let id = board_id(corpus, asked)?;
            BoardRef::Corpus {
                dir: corpus.join("boards").join(&id),
                id,
            }
        }
        _ => bail!("one needs --board or --extra\n{USAGE}"),
    };
    let router = flags
        .get("router")
        .context("one needs --router")
        .and_then(|n| Router::by_name(n).with_context(|| format!("no router {n:?}")))?;
    let kicad = match (&board, &corpus) {
        (BoardRef::Corpus { id, .. }, Some(corpus)) => kicad_connections(corpus).get(id).copied(),
        _ => None,
    };
    let out = flags.get("out").map(PathBuf::from);
    let pictures = flags.pictures()?;
    stage("import");
    let (mut line, notes) = evaluate(
        &board,
        router,
        &flags.budget()?,
        kicad,
        out.as_deref().map(|dir| (dir, pictures)),
    );
    line.pass = flags.number("pass", 1)?;
    line.peak_mb = peak_mb();
    if let Some(out) = &out {
        if !notes.is_empty() {
            write_whole(
                &out.join("notes").join(format!("{}.txt", line.board)),
                &notes,
            )?;
        }
    }
    println!("{}", serde_json::to_string(&line)?);
    Ok(())
}

/// `run`: every board asked for × each router, each in a child, so many
/// at once.
fn run(flags: &Flags) -> Result<()> {
    let corpus = flags.corpus()?;
    let extras = extras(flags)?;
    let Some(name) = flags.get("name") else {
        bail!("run needs --name\n{USAGE}");
    };
    let routers = flags.routers()?;
    let budget = flags.budget()?;
    let limit = flags.limit(&budget)?;
    // Read here so a bad file stops the run before any child, and written
    // as what it changes, so `compare` matches runs by their settings.
    let tuning = settings(flags)?;
    let settings_file = match flags.get("settings") {
        Some(path) => {
            Some(std::fs::canonicalize(path).with_context(|| format!("--settings {path}"))?)
        }
        None => None,
    };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let at_once: usize = flags.number("jobs", (cores / 2).max(1))?;
    // Each child's threads: every core each, 64 children on 96 cores each
    // ran PathFinder's searches on 96 threads, a search's state on each.
    let threads: usize = flags.number("threads", (cores / at_once.max(1)).max(1))?;
    if threads == 0 {
        bail!("--threads is at least 1");
    }
    let repeat: usize = flags.number("repeat", 1)?;
    if repeat == 0 {
        bail!("--repeat is at least 1");
    }
    let resume = flags.has("resume");
    let pictures = flags.pictures()?;

    let mut boards: Vec<BoardRef> = Vec::new();
    if let Some(corpus) = &corpus {
        let mut ids = board_ids(corpus)?;
        if let Some(name) = flags.get("split") {
            ids = in_split(ids, name)?;
        }
        if let Some(parts) = flags.list("boards") {
            ids = picked(ids, &parts);
        }
        boards.extend(ids.into_iter().map(|id| BoardRef::Corpus {
            dir: corpus.join("boards").join(&id),
            id,
        }));
    } else if extras.is_empty() {
        bail!("give --corpus or set ECAD_CORPUS (or route only --extra drawings)");
    }
    boards.extend(extras.iter().cloned().map(BoardRef::Extra));
    if boards.is_empty() {
        bail!("no boards to run");
    }

    let out = evals_dir().join(name);
    if !resume && out.is_dir() {
        // A fresh run: what an earlier run of this name wrote goes.
        for entry in std::fs::read_dir(&out)?.flatten() {
            let path = entry.path();
            let ours = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n == "notes" || n == "svg" || n == "repeat.txt" || n.starts_with("results")
            });
            if ours && path.is_dir() {
                std::fs::remove_dir_all(&path)?;
            } else if ours {
                std::fs::remove_file(&path)?;
            }
        }
    }
    for folder in ["notes", "svg"] {
        std::fs::create_dir_all(out.join(folder))
            .with_context(|| format!("making {}", out.join(folder).display()))?;
    }
    let mut header = RunHeader {
        name: name.to_string(),
        // A tree uploaded without its `.git` (scripts/aws) says what it
        // was through these two.
        ecad_commit: std::env::var("ECAD_EVAL_COMMIT").unwrap_or_else(|_| {
            git(
                Path::new(env!("CARGO_MANIFEST_DIR")),
                &["rev-parse", "HEAD"],
            )
        }),
        ecad_dirty: std::env::var("ECAD_EVAL_DIRTY").map_or_else(
            |_| {
                !git(
                    Path::new(env!("CARGO_MANIFEST_DIR")),
                    &["status", "--porcelain"],
                )
                .is_empty()
            },
            |d| d == "1" || d == "true",
        ),
        corpus: corpus
            .as_ref()
            .map_or_else(String::new, |c| c.display().to_string()),
        corpus_commit: corpus
            .as_ref()
            .map_or_else(String::new, |c| git(c, &["rev-parse", "HEAD"])),
        routers: routers.iter().map(|r| r.name().to_string()).collect(),
        budget: budget.clone(),
        jobs: at_once,
        threads,
        repeat,
        extra: extras.iter().map(|p| p.display().to_string()).collect(),
        settings: tuning.as_ref().and_then(tuning::Tuning::changes),
        machine: machine(),
        started: now_utc(),
    };
    let header_path = out.join("run.json");
    if resume {
        if let Ok(text) = std::fs::read_to_string(&header_path) {
            let old: RunHeader = serde_json::from_str(&text).context("reading run.json")?;
            if old.budget != budget {
                bail!(
                    "{name} ran with {}; resume it with the same budget",
                    old.budget.text()
                );
            }
            header.started = old.started;
        }
    }
    std::fs::write(&header_path, serde_json::to_string_pretty(&header)?)?;

    // What's done already, and the files to add to, one per pass.
    let mut files = Vec::new();
    let mut done: Vec<HashSet<(String, String)>> = Vec::new();
    for pass in 1..=repeat {
        let path = results_path(&out, pass);
        done.push(if resume {
            read_results(&path)?
                .into_iter()
                .map(|l| (l.board, l.router))
                .collect()
        } else {
            HashSet::new()
        });
        files.push(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .with_context(|| format!("opening {}", path.display()))?,
        );
    }

    // The jobs, biggest board first so the long ones don't come last; a
    // board's repeats side by side.
    boards.sort_by_key(|b| std::cmp::Reverse(b.size()));
    let kicad = corpus.as_deref().map(kicad_connections).unwrap_or_default();
    let exe = std::env::current_exe().context("finding ecad-eval")?;
    // How much CPU each board may take, by what `improve` took.
    let cpu_of = match flags.get("cpu-of") {
        Some(of) => compare::Side::load(of, &evals_dir())?.cpu_of("improve"),
        None => HashMap::new(),
    };
    let times: f64 = flags.number("at-cpu", 1.0)?;
    let mut jobs = Vec::new();
    for board in &boards {
        let id = board.id();
        for &router in &routers {
            for pass in 1..=repeat {
                if done[pass - 1].contains(&(id.clone(), router.name().to_string())) {
                    continue;
                }
                let mut command = Command::new(&exe);
                command
                    .args(["one", "--child", "--router", router.name()])
                    .args(["--pass", &pass.to_string()])
                    .env("ECAD_THREADS", threads.to_string())
                    .args(["--pictures", pictures.name()])
                    .arg("--out")
                    .arg(&out)
                    .args(budget.args())
                    .args(board.args());
                if let Some(corpus) = &corpus {
                    command.arg("--corpus").arg(corpus);
                }
                if let Some(cpu) = cpu_of.get(&id) {
                    command.env("ECAD_EVAL_CPU_S", (cpu * times).to_string());
                }
                if let Some(file) = &settings_file {
                    command.arg("--settings").arg(file);
                }
                jobs.push(pool::Job {
                    command,
                    blank: ResultLine {
                        board: id.clone(),
                        router: router.name().to_string(),
                        pass,
                        kicad_connections: kicad.get(&id).copied(),
                        ..ResultLine::default()
                    },
                });
            }
        }
    }
    let total = jobs.len();
    eprintln!(
        "{} boards × {} routers{}, {} ({total} to run), {at_once} at once, killed after {} s, into {}",
        boards.len(),
        routers.len(),
        if repeat > 1 {
            format!(" × {repeat}")
        } else {
            String::new()
        },
        budget.text(),
        limit.as_secs(),
        out.display()
    );
    let started = Instant::now();
    let mut finished = 0;
    pool::run(jobs, at_once, limit, |line| {
        finished += 1;
        let file = &mut files[line.pass.max(1) - 1];
        writeln!(file, "{}", serde_json::to_string(&line)?)?;
        file.flush()?;
        println!(
            "[{finished}/{total} {:.0} s] {}",
            started.elapsed().as_secs_f64(),
            line.summary()
        );
        Ok(())
    })?;
    if repeat > 1 {
        let report = repeat_report(&out, repeat)?;
        std::fs::write(out.join("repeat.txt"), &report)?;
        print!("{report}");
    }
    Ok(())
}

/// The tuning `--settings` names (a JSON file naming only what it
/// changes from `Tuning::default()`), or none.
fn settings(flags: &Flags) -> Result<Option<tuning::Tuning>> {
    let Some(path) = flags.get("settings") else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let tuning = tuning::Tuning::from_json(&text).with_context(|| format!("--settings {path}"))?;
    Ok(Some(tuning))
}

/// `compare`: `base` against `new`, printed (and written to `--md`); with
/// `--fail-on-worse`, exits 1 when any board's verdict dropped.
fn compare_runs(base: &str, new: &str, flags: &Flags) -> Result<()> {
    use std::io::IsTerminal;
    let evals = evals_dir();
    let (base, new) = (
        compare::Side::load(base, &evals)?,
        compare::Side::load(new, &evals)?,
    );
    let (base, new) = match flags.get("at-cpu") {
        Some(_) => {
            let times: f64 = flags.number("at-cpu", 1.0)?;
            let Some(of) = flags.get("cpu-of") else {
                bail!("--at-cpu needs --cpu-of, a run with `improve`\n{USAGE}");
            };
            let of = compare::Side::load(of, &evals)?.cpu_of("improve");
            (base.at_cpu(&of, times), new.at_cpu(&of, times))
        }
        None => (base, new),
    };
    let mut asked = compare::Asked {
        router: flags.get("router").map(str::to_string),
        base_router: flags.get("base-router").map(str::to_string),
        anyway: flags.has("anyway"),
        colour: std::io::stdout().is_terminal(),
        groups: flags
            .corpus()?
            .map_or_else(Vec::new, |c| score::corpus_groups(&c)),
    };
    if asked.base_router.is_some() && asked.router.is_none() {
        bail!("--base-router needs --router, the new side's\n{USAGE}");
    }
    let report = compare::compare(&base, &new, &asked)?;
    print!("{}", report.text);
    if let Some(md) = flags.get("md") {
        asked.colour = false;
        let plain = compare::compare(&base, &new, &asked)?;
        write_whole(Path::new(md), &plain.text)?;
        eprintln!("wrote {md}");
    }
    if report.dropped && flags.has("fail-on-worse") {
        eprintln!("a board's verdict dropped");
        std::process::exit(1);
    }
    Ok(())
}

/// `split`: the corpus's boards dealt into the splits (`split.rs`) and
/// written to `--out`, else `crates/ecad-eval/splits.json`; with
/// `--check`, compared with the committed file instead, failing if they
/// differ (the corpus commit aside).
fn write_splits(flags: &Flags) -> Result<()> {
    let corpus = flags
        .corpus()?
        .context("give --corpus or set ECAD_CORPUS")?;
    let ids = board_ids(&corpus)?;
    let made = split::Splits::deal(
        &split::strata(&corpus, &ids)?,
        &git(&corpus, &["rev-parse", "HEAD"]),
    );
    let counts = |s: &split::Splits| {
        format!(
            "held-out {}, train {}, quick {}, core {}",
            s.held_out.len(),
            s.train.len(),
            s.quick.len(),
            s.core.len()
        )
    };
    if flags.has("check") {
        let committed = split::committed();
        let same = split::Splits {
            corpus_commit: committed.corpus_commit.clone(),
            ..made.clone()
        } == committed;
        if !same {
            bail!(
                "the corpus deals differently from the committed splits.json: made {}, committed {}",
                counts(&made),
                counts(&committed)
            );
        }
        eprintln!("splits.json is as the corpus deals it ({})", counts(&made));
        return Ok(());
    }
    let out = flags.get("out").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("splits.json"),
        PathBuf::from,
    );
    write_whole(&out, &made.text()?)?;
    eprintln!("wrote {} ({})", out.display(), counts(&made));
    Ok(())
}

/// The ids of `ids` in the committed split `name` (`all` keeps them all).
fn in_split(ids: Vec<String>, name: &str) -> Result<Vec<String>> {
    if name == "all" {
        return Ok(ids);
    }
    let splits = split::committed();
    let Some(wanted) = splits.named(name) else {
        bail!(
            "--split is one of {} or all, not {name:?}",
            split::NAMES.join(", ")
        );
    };
    let missing = wanted.iter().filter(|id| !ids.contains(id)).count();
    if missing > 0 {
        eprintln!("{missing} of {name}'s boards are not in this corpus");
    }
    Ok(ids.into_iter().filter(|id| wanted.contains(id)).collect())
}

/// `tune`: each trial of the knobs (`tune.rs`) a run under
/// `evals/<name>/<label>` on `--split` (`quick` by default) with one
/// router, then the trials ranked against `default` in
/// `evals/<name>/tune.md`. The runs resume, so a tune stopped part way
/// carries on: give a fresh `--name` after changing the code. On
/// held-out it takes one value only, and its look goes in
/// `crates/ecad-eval/tuning.md` (with `--train`'s numbers for the value).
fn tune(flags: &Flags) -> Result<()> {
    let Some(name) = flags.get("name") else {
        bail!("tune needs --name\n{USAGE}");
    };
    let Some(router) = flags.get("router") else {
        bail!("tune needs --router\n{USAGE}");
    };
    let router = routers::ALL
        .iter()
        .find(|r| r.name() == router)
        .with_context(|| format!("no router {router:?}"))?
        .name();
    let Some(knobs) = flags.get("knob") else {
        bail!("tune needs a --knob\n{USAGE}");
    };
    let knobs = knobs
        .lines()
        .map(tune::Knob::parse)
        .collect::<Result<Vec<_>>>()?;
    let split = flags.get("split").unwrap_or("quick");
    if split::committed().named(split).is_none() {
        bail!("tune's --split is quick, train or held-out (or core), not {split:?}");
    }
    let trials = tune::trials(&knobs, flags.has("grid"))?;
    let held_out = split == "held-out";
    if held_out && trials.len() != 2 {
        bail!(
            "held-out is looked at for one value only (the one kept on train), not {}",
            trials.len() - 1
        );
    }

    let evals = evals_dir();
    let dir = evals.join(name);
    std::fs::create_dir_all(dir.join("settings"))?;
    let base = flags
        .without(&["knob", "grid", "router", "settings", "name", "train"])
        .with("routers", router)
        .with("split", split)
        .with("resume", "");
    for trial in &trials {
        let mut run_flags = base.with("name", &format!("{name}/{}", trial.label));
        if let Some(text) = &trial.settings {
            let path = dir.join("settings").join(format!("{}.json", trial.label));
            std::fs::write(&path, text)?;
            run_flags = run_flags.with("settings", &path.display().to_string());
        }
        eprintln!("tune {name}: {}", trial.label);
        run(&run_flags)?;
    }

    let rows_of = |tune: &str| -> Result<(compare::Side, Vec<tune::Row>)> {
        let default = compare::Side::load(&format!("{tune}/default"), &evals)?;
        let mut rows = Vec::new();
        for trial in &trials {
            let side = compare::Side::load(&format!("{tune}/{}", trial.label), &evals)?;
            rows.push(tune::Row::of(
                &trial.label,
                &default.lines,
                &side.lines,
                router,
            ));
        }
        Ok((default, rows))
    };
    let (default, rows) = rows_of(name)?;
    let h = &default.header;
    let mut text = format!(
        "# tune `{name}`: `{router}` on {split}\n\n- `{}`{} at {}, {}, {} jobs on {}, {} boards\n- Best first by Scoring's order, each against `default` on the boards in both.\n\n",
        h.ecad_commit.get(..7).unwrap_or(&h.ecad_commit),
        if h.ecad_dirty { " (dirty)" } else { "" },
        h.started,
        h.budget.text(),
        h.jobs,
        h.machine.model,
        rows[0].over,
    );
    let look_row = rows[1].clone();
    text.push_str(&tune::table(&tune::rank(rows), true));
    std::fs::write(dir.join("tune.md"), &text)?;
    print!("{text}");

    if held_out {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tuning.md");
        let mut md = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            "# Looks at held-out\n\nEvery run on E3b's held-out split, in order \
             (`docs/evals.md`, E3c). After ten, ask whether to draw a \
             fresh held-out.\n\n"
                .to_string()
        });
        let n = tune::looks(&md) + 1;
        let mut entry = tune::look_entry(
            n,
            &h.started,
            router,
            h.ecad_commit.get(..7).unwrap_or(&h.ecad_commit),
            &look_row,
        );
        if let Some(train) = flags.get("train") {
            let (_, train_rows) = rows_of(train)?;
            let t = &train_rows[1];
            entry = entry.replace(
                "- Train: (the train run's numbers).",
                &format!(
                    "- Train (`{train}`, {} boards): clean {} → {}, breaking rules {} → {}, open {} → {}; {}.",
                    t.over,
                    t.base.clean,
                    t.totals.clean,
                    t.base.breaks_rules,
                    t.totals.breaks_rules,
                    t.base.open,
                    t.totals.open,
                    score::run_verdict(&t.base, &t.totals, &t.ratios)
                ),
            );
        }
        print!("\n{entry}");
        md.push_str(&entry);
        std::fs::write(&path, md)?;
        eprintln!("look {n} at held-out written to {}", path.display());
        if n >= 10 {
            eprintln!("{n} looks at held-out: time to ask whether to draw a fresh one");
        }
    }
    Ok(())
}

/// `baseline`: `run` as `baseline.json` (`--out`, else
/// `crates/ecad-eval/baseline.json`).
fn write_baseline(run: &str, flags: &Flags) -> Result<()> {
    let side = compare::Side::load(run, &evals_dir())?;
    if side.dir.is_none() {
        bail!("{run} is a baseline file already; give a run");
    }
    let baseline = compare::Baseline::of(&side)?;
    let out = flags.get("out").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("baseline.json"),
        PathBuf::from,
    );
    write_whole(&out, &baseline.text()?)?;
    eprintln!(
        "wrote {} ({} lines from {}{})",
        out.display(),
        baseline.results.len(),
        run,
        if side.header.ecad_dirty {
            ", a dirty tree"
        } else {
            ""
        }
    );
    Ok(())
}

/// Where pass `pass`'s lines go: `results.jsonl`, then `results.2.jsonl`…
fn results_path(out: &Path, pass: usize) -> PathBuf {
    if pass <= 1 {
        out.join("results.jsonl")
    } else {
        out.join(format!("results.{pass}.jsonl"))
    }
}

/// The lines in a results file; none if it isn't there.
fn read_results(path: &Path) -> Result<Vec<ResultLine>> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(Vec::new());
    };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).with_context(|| format!("a line of {}", path.display())))
        .collect()
}

/// Each pass after the first set beside the first: every board × router
/// whose copper (or any way's) or status differs.
fn repeat_report(out: &Path, repeat: usize) -> Result<String> {
    let first = read_results(&results_path(out, 1))?;
    let mut report = String::new();
    for pass in 2..=repeat {
        let again = read_results(&results_path(out, pass))?;
        report.push_str(&repeat_differences(&first, &again, pass));
    }
    Ok(report)
}

/// Lines `again` (pass `pass`) set beside `first`, as text: the counts,
/// then a line for each board × router whose copper (or any way's)
/// differs, which is a leaked order, then each whose status differs (one
/// pass killed or crashed, the other not), which may be the machine (a
/// child near its limit), not the code.
fn repeat_differences(first: &[ResultLine], again: &[ResultLine], pass: usize) -> String {
    let key = |l: &ResultLine| (l.board.clone(), l.router.clone());
    let again: HashMap<_, _> = again.iter().map(|l| (key(l), l)).collect();
    let (mut compared, mut not_ok) = (0, 0);
    let (mut copper, mut status) = (Vec::new(), Vec::new());
    let mut sorted: Vec<&ResultLine> = first.iter().collect();
    sorted.sort_by_key(|l| key(l));
    for a in sorted {
        let Some(b) = again.get(&key(a)) else {
            continue;
        };
        if a.status != b.status {
            status.push(format!(
                "{} {}: {} then {}",
                a.board, a.router, a.status, b.status
            ));
            continue;
        }
        if a.status != "ok" {
            not_ok += 1;
            continue;
        }
        compared += 1;
        let ways_a: BTreeMap<&str, &str> = a
            .ways
            .iter()
            .map(|w| (w.name.as_str(), w.copper.as_str()))
            .collect();
        let ways: Vec<&str> = b
            .ways
            .iter()
            .filter(|w| ways_a.get(w.name.as_str()) != Some(&w.copper.as_str()))
            .map(|w| w.name.as_str())
            .collect();
        if a.copper != b.copper || !ways.is_empty() {
            copper.push(format!(
                "{} {}: copper {} then {}{}{}",
                a.board,
                a.router,
                a.copper,
                b.copper,
                if a.open == b.open {
                    String::new()
                } else {
                    format!(", open {} then {}", a.open, b.open)
                },
                if ways.is_empty() {
                    String::new()
                } else {
                    format!(", ways differing: {}", ways.join("; "))
                }
            ));
        }
    }
    let mut text = format!(
        "repeat pass {pass}: {compared} compared, {} differ in copper, {} in status, {not_ok} not ok in both\n",
        copper.len(),
        status.len()
    );
    for line in copper.iter().chain(&status) {
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// `board` made ready and routed by `router`: its line (bar the pass and
/// peak memory), and the board's notes. With `picture`, a picture is drawn
/// into its folder's `svg/` when its choice wants one.
fn evaluate(
    board: &BoardRef,
    router: Router,
    budget: &Budget,
    kicad_connections: Option<u64>,
    picture: Option<(&Path, Pictures)>,
) -> (ResultLine, String) {
    let id = board.id();
    let blank = ResultLine {
        board: id.clone(),
        router: router.name().to_string(),
        kicad_connections,
        ..ResultLine::default()
    };
    let failed = |status: &str, error: String| ResultLine {
        status: status.to_string(),
        error: Some(error),
        ..blank.clone()
    };
    let ready = match catch_unwind(AssertUnwindSafe(|| board.load())) {
        Ok(Ok(ready)) => ready,
        Ok(Err(e)) => return (failed("import_failed", format!("{e:#}")), String::new()),
        Err(panic) => return (failed("panicked", panic_message(&*panic)), String::new()),
    };
    let notes = notes_text(&ready);
    let line = catch_unwind(AssertUnwindSafe(|| {
        route_and_judge(&ready, router, budget, picture, &id)
    }));
    let mut line = line.unwrap_or_else(|panic| ResultLine {
        wanted: ready.wanted.len(),
        fill_s: rounded(ready.fill_s, 3),
        ..failed("panicked", panic_message(&*panic))
    });
    line.board = id;
    line.kicad_connections = kicad_connections;
    (line, notes)
}

/// `ready` routed by `router` and judged: its line, bar the board's id and
/// KiCad's count; drawn into `picture`'s folder if it wants it.
fn route_and_judge(
    ready: &Ready,
    router: Router,
    budget: &Budget,
    picture: Option<(&Path, Pictures)>,
    id: &str,
) -> ResultLine {
    stage("route");
    let (started, cpu) = (Instant::now(), cpu_seconds());
    let routed = routers::route(router, ready, budget);
    let route_s = started.elapsed().as_secs_f64();
    let cpu_s = cpu.zip(cpu_seconds()).map(|(a, b)| b - a);
    let judged = judge::judge_routed(ready, &routed);
    if std::env::var_os("ECAD_EVAL_SHOW").is_some() {
        for problem in &judged.gate_problems {
            eprintln!("  {id} {} {problem}", router.name());
        }
    }
    if let Some((out, pictures)) = picture {
        if pictures.wants(&judged) {
            stage("picture");
            let title = format!(
                "{id} · {} · {}/{} routed · gate {} · {}",
                router.name(),
                ready.wanted.len().saturating_sub(judged.open),
                ready.wanted.len(),
                judged.gate,
                budget.text()
            );
            let path = out.join("svg").join(format!("{id}.{}.svg", router.name()));
            if let Err(e) = write_whole(&path, &picture::draw(&judged, &title)) {
                eprintln!("{}: {e:#}", path.display());
            }
        }
    }
    ResultLine {
        router: router.name().to_string(),
        status: "ok".to_string(),
        stopped: routed.stopped,
        wanted: ready.wanted.len(),
        open: judged.open,
        gate: judged.gate,
        gate_by_rule: judged.gate_by_rule,
        relaxed_problems: judged.relaxed_problems,
        other: judged.other,
        length_mm: rounded(judged.length_mm, 3),
        direct_mm: rounded(judged.direct_mm, 3),
        vias: judged.vias,
        bends: judged.bends,
        sharp: judged.sharp,
        worst_detour: rounded(judged.worst_detour, 3),
        steps: routed.steps,
        swaps: routed.swaps,
        route_s: rounded(route_s, 3),
        cpu_s: cpu_s.map(|s| rounded(s, 3)),
        fill_s: rounded(ready.fill_s, 3),
        refill_s: rounded(judged.refill_s, 3),
        copper: judged.copper,
        notes: ready.notes.len() - ready.rule_notes,
        rule_notes: ready.rule_notes,
        custom_rules: ready.custom_rules,
        ways: routed.ways,
        crossing: routed.crossing,
        variety: routed.variety,
        trace: routed.trace,
        ..ResultLine::default()
    }
}

/// Write `text` to `path` whole: to a file of this process's own, then
/// renamed, so children writing the same file never mix.
fn write_whole(path: &Path, text: &str) -> Result<()> {
    let part = path.with_extension(format!("part{}", std::process::id()));
    std::fs::write(&part, text).with_context(|| format!("writing {}", part.display()))?;
    std::fs::rename(&part, path).with_context(|| format!("writing {}", path.display()))
}

/// A board's notes file: what it starts with, then the import's and the
/// rules' notes.
fn notes_text(ready: &Ready) -> String {
    let mut out = format!(
        "wanted {}, starting problems {}, fill {:.2} s, relaxed {:?}, custom rules {}\n",
        ready.wanted.len(),
        ready.start_keys.len(),
        ready.fill_s,
        ready.relaxed,
        ready.custom_rules,
    );
    let import = ready.notes.len() - ready.rule_notes;
    for (i, note) in ready.notes.iter().enumerate() {
        let kind = if i < import { "import" } else { "rules" };
        out.push_str(&format!("{kind}: {note}\n"));
    }
    out
}

/// A panic's message.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with no message".to_string())
}

/// The corpus's board ids, sorted.
fn board_ids(corpus: &Path) -> Result<Vec<String>> {
    let mut ids: Vec<String> = std::fs::read_dir(corpus.join("boards"))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("unrouted.kicad_pcb").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    Ok(ids)
}

/// The ids `--boards`' entries name: an entry that is a whole id names that
/// board alone; any other names every id holding it.
fn picked(ids: Vec<String>, parts: &[String]) -> Vec<String> {
    let whole: Vec<bool> = parts.iter().map(|p| ids.contains(p)).collect();
    ids.iter()
        .filter(|id| {
            parts.iter().zip(&whole).any(|(p, &whole)| {
                if whole {
                    *id == p
                } else {
                    id.contains(p.as_str())
                }
            })
        })
        .cloned()
        .collect()
}

/// The board `asked` names: its id, or the one id holding it.
fn board_id(corpus: &Path, asked: &str) -> Result<String> {
    let ids = board_ids(corpus)?;
    if ids.iter().any(|id| id == asked) {
        return Ok(asked.to_string());
    }
    let matching: Vec<&String> = ids.iter().filter(|id| id.contains(asked)).collect();
    match matching[..] {
        [one] => Ok(one.clone()),
        [] => bail!("no board {asked:?}"),
        _ => bail!(
            "{asked:?} names {} boards: {}",
            matching.len(),
            matching
                .iter()
                .take(5)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// KiCad's count of connections on each unrouted board, from the corpus's
/// TraceMaker baseline.
fn kicad_connections(corpus: &Path) -> HashMap<String, u64> {
    let Ok(text) = std::fs::read_to_string(corpus.join("baselines/tracemaker-30s.json")) else {
        return HashMap::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    json["boards"]
        .as_object()
        .map(|boards| {
            boards
                .iter()
                .filter_map(|(id, b)| Some((id.clone(), b["connections"].as_u64()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// Where runs go: `ECAD_EVAL_DIR`, else `evals/` at the repo's root
/// (git-ignored: the pictures are the corpus boards' own geometry, under
/// their own licences).
fn evals_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ECAD_EVAL_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from("evals"), |root| root.join("evals"))
}

/// `git args` in `dir`, trimmed; empty if it fails.
fn git(dir: &Path, args: &[&str]) -> String {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// The machine's model and cores. `ECAD_EVAL_MACHINE` wins (scripts/aws
/// sets it to the EC2 instance type); then macOS's brand string, then
/// `lscpu`'s model name (Graviton's `/proc/cpuinfo` has none), then
/// `/proc/cpuinfo`'s.
fn machine() -> Machine {
    let output = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    };
    let model = std::env::var("ECAD_EVAL_MACHINE")
        .ok()
        .filter(|m| !m.trim().is_empty())
        .or_else(|| {
            output("sysctl", &["-n", "machdep.cpu.brand_string"]).map(|s| s.trim().to_string())
        })
        .or_else(|| {
            output("lscpu", &[]).and_then(|t| {
                t.lines()
                    .find(|l| l.trim_start().starts_with("Model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|m| m.trim().to_string())
            })
        })
        .or_else(|| {
            std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| {
                t.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|m| m.trim().to_string())
            })
        })
        .unwrap_or_else(|| "unknown".to_string());
    Machine {
        model,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

/// The process's resource use so far.
fn usage() -> Option<libc::rusage> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct it's handed when it returns 0.
    unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0 {
            return None;
        }
        Some(usage.assume_init())
    }
}

/// The process's CPU time so far, user and system, every thread.
pub fn cpu_seconds() -> Option<f64> {
    let usage = usage()?;
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    Some(seconds(usage.ru_utime) + seconds(usage.ru_stime))
}

/// The process's peak memory so far, MiB: `ru_maxrss` is bytes on macOS,
/// KiB on Linux.
fn peak_mb() -> Option<f64> {
    let rss = usage()?.ru_maxrss as f64;
    let bytes = if cfg!(target_os = "macos") {
        rss
    } else {
        rss * 1024.0
    };
    Some(rounded(bytes / (1024.0 * 1024.0), 1))
}

/// Now, UTC, as `2026-12-19T10:04:05Z`.
fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}
