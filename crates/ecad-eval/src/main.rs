//! `ecad-eval`: eCad's routers run on the KiCad corpus's unrouted boards
//! and judged, a JSON line per board × router (E1 of
//! `docs/routing_evals_plan.md`). The commands:
//!
//! - `ecad-eval one --board <id> --router <r> [--steps N]` routes one
//!   board with one router and prints its line.
//! - `ecad-eval run --name <n> [--routers r,…] [--boards part,…] [--steps N]`
//!   routes the boards whose ids hold any `part` (every board by default)
//!   with each router, one board at a time, and writes
//!   `target/eval/<n>/`: `run.json`, `results.jsonl` and
//!   `notes/<board>.txt`.
//!
//! The corpus is `--corpus <dir>`, else `ECAD_CORPUS`. With
//! `ECAD_EVAL_SHOW` set, each gate problem is printed as it's found. Children side by
//! side, the seconds budget, pictures and the rest are E1b.
//!
//! `board` makes a board ready, `routers` routes it, `judge` judges what
//! was routed, and `result` holds the lines written.

mod board;
mod judge;
mod result;
mod routers;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{bail, Context, Result};

use board::Ready;
use result::{rounded, Budget, Machine, ResultLine, RunHeader};
use routers::Router;

/// Asks to go on before a router is stopped, unless `--steps` says
/// otherwise; set from E1a's first runs (see the plan).
pub const DEFAULT_STEPS: u64 = 5_000;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        bail!("{USAGE}");
    };
    let flags = Flags::parse(&args[1..])?;
    match command.as_str() {
        "one" => one(&flags),
        "run" => run(&flags),
        _ => bail!("no command {command:?}\n{USAGE}"),
    }
}

const USAGE: &str = "usage:
  ecad-eval one --board <id> --router <r> [--steps N] [--corpus dir]
  ecad-eval run --name <n> [--routers r,…] [--boards part,…] [--steps N] [--corpus dir]
routers: route, suggest-topo, suggest-maze, pathfinder";

/// The flags after the command, `--name value` each.
struct Flags(HashMap<String, String>);

impl Flags {
    fn parse(args: &[String]) -> Result<Self> {
        let mut map = HashMap::new();
        let mut it = args.iter();
        while let Some(flag) = it.next() {
            let Some(name) = flag.strip_prefix("--") else {
                bail!("expected a --flag, not {flag:?}\n{USAGE}");
            };
            let Some(value) = it.next() else {
                bail!("--{name} needs a value");
            };
            map.insert(name.to_string(), value.clone());
        }
        Ok(Self(map))
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    fn list(&self, name: &str) -> Option<Vec<String>> {
        self.get(name)
            .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
    }

    fn steps(&self) -> Result<u64> {
        match self.get("steps") {
            Some(n) => n.parse().context("--steps takes a whole number"),
            None => Ok(DEFAULT_STEPS),
        }
    }

    fn corpus(&self) -> Result<PathBuf> {
        let dir = match self.get("corpus") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(
                std::env::var("ECAD_CORPUS").context("give --corpus or set ECAD_CORPUS")?,
            ),
        };
        if !dir.join("boards").is_dir() {
            bail!("{} has no boards folder", dir.display());
        }
        Ok(dir)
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

/// `one`: a board, a router, a line printed.
fn one(flags: &Flags) -> Result<()> {
    let corpus = flags.corpus()?;
    let Some(id) = flags.get("board") else {
        bail!("one needs --board\n{USAGE}");
    };
    let id = board_id(&corpus, id)?;
    let router = flags
        .get("router")
        .context("one needs --router")
        .and_then(|n| Router::by_name(n).with_context(|| format!("no router {n:?}")))?;
    let kicad = kicad_connections(&corpus);
    let (lines, _) = evaluate(
        &corpus.join("boards").join(&id),
        &id,
        &[router],
        flags.steps()?,
        kicad.get(&id).copied(),
    );
    for line in lines {
        println!("{}", serde_json::to_string(&line)?);
    }
    Ok(())
}

/// `run`: every board asked for, each router, one at a time.
fn run(flags: &Flags) -> Result<()> {
    let corpus = flags.corpus()?;
    let Some(name) = flags.get("name") else {
        bail!("run needs --name\n{USAGE}");
    };
    let routers = flags.routers()?;
    let steps = flags.steps()?;
    let mut ids = board_ids(&corpus)?;
    if let Some(parts) = flags.list("boards") {
        ids.retain(|id| parts.iter().any(|p| id.contains(p.as_str())));
    }
    if ids.is_empty() {
        bail!("no boards to run");
    }

    let out = target_dir().join("eval").join(name);
    std::fs::create_dir_all(out.join("notes"))
        .with_context(|| format!("making {}", out.display()))?;
    let header = RunHeader {
        name: name.to_string(),
        ecad_commit: git(
            Path::new(env!("CARGO_MANIFEST_DIR")),
            &["rev-parse", "HEAD"],
        ),
        ecad_dirty: !git(
            Path::new(env!("CARGO_MANIFEST_DIR")),
            &["status", "--porcelain"],
        )
        .is_empty(),
        corpus: corpus.display().to_string(),
        corpus_commit: git(&corpus, &["rev-parse", "HEAD"]),
        routers: routers.iter().map(|r| r.name().to_string()).collect(),
        budget: Budget { steps },
        jobs: 1,
        settings: None,
        machine: machine(),
        started: now_utc(),
    };
    std::fs::write(out.join("run.json"), serde_json::to_string_pretty(&header)?)?;
    let mut results = std::fs::File::create(out.join("results.jsonl"))?;
    let kicad = kicad_connections(&corpus);
    eprintln!(
        "{} boards × {} routers, {steps} steps, into {}",
        ids.len(),
        routers.len(),
        out.display()
    );
    for (n, id) in ids.iter().enumerate() {
        eprintln!("[{}/{}] {id}", n + 1, ids.len());
        let (lines, notes) = evaluate(
            &corpus.join("boards").join(id),
            id,
            &routers,
            steps,
            kicad.get(id).copied(),
        );
        std::fs::write(out.join("notes").join(format!("{id}.txt")), notes)?;
        for line in lines {
            writeln!(results, "{}", serde_json::to_string(&line)?)?;
            results.flush()?;
            println!("{}", line.summary());
        }
    }
    Ok(())
}

/// Board `id` (in `dir`) made ready and routed by each of `routers`: a
/// line each, and the board's notes.
fn evaluate(
    dir: &Path,
    id: &str,
    routers: &[Router],
    steps: u64,
    kicad_connections: Option<u64>,
) -> (Vec<ResultLine>, String) {
    let failed = |status: &str, error: String| -> Vec<ResultLine> {
        routers
            .iter()
            .map(|r| ResultLine {
                board: id.to_string(),
                router: r.name().to_string(),
                status: status.to_string(),
                error: Some(error.clone()),
                kicad_connections,
                ..ResultLine::default()
            })
            .collect()
    };
    let ready = match catch_unwind(|| Ready::from_corpus(dir)) {
        Ok(Ok(ready)) => ready,
        Ok(Err(e)) => return (failed("import_failed", format!("{e:#}")), String::new()),
        Err(panic) => return (failed("panicked", panic_message(&*panic)), String::new()),
    };
    let notes = notes_text(&ready);
    let lines = routers
        .iter()
        .map(|&router| {
            let line = catch_unwind(AssertUnwindSafe(|| route_and_judge(&ready, router, steps)));
            let mut line = line.unwrap_or_else(|panic| ResultLine {
                router: router.name().to_string(),
                status: "panicked".to_string(),
                error: Some(panic_message(&*panic)),
                wanted: ready.wanted.len(),
                ..ResultLine::default()
            });
            line.board = id.to_string();
            line.kicad_connections = kicad_connections;
            line
        })
        .collect();
    (lines, notes)
}

/// `ready` routed by `router` and judged: its line, bar the board's id and
/// KiCad's count.
fn route_and_judge(ready: &Ready, router: Router, steps: u64) -> ResultLine {
    let (started, cpu) = (Instant::now(), cpu_seconds());
    let routed = routers::route(router, ready, steps);
    let route_s = started.elapsed().as_secs_f64();
    let cpu_s = cpu.zip(cpu_seconds()).map(|(a, b)| b - a);
    let judged = judge::judge(ready, &routed.suggestions);
    if std::env::var_os("ECAD_EVAL_SHOW").is_some() {
        for problem in &judged.gate_problems {
            eprintln!("  {} {problem}", router.name());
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
        route_s: rounded(route_s, 3),
        cpu_s: cpu_s.map(|s| rounded(s, 3)),
        fill_s: rounded(ready.fill_s, 3),
        refill_s: rounded(judged.refill_s, 3),
        copper: judged.copper,
        notes: ready.notes.len() - ready.rule_notes,
        rule_notes: ready.rule_notes,
        custom_rules: ready.custom_rules,
        ways: routed.ways,
        ..ResultLine::default()
    }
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

/// Where cargo builds: `CARGO_TARGET_DIR`, else the folder this binary
/// was built in (`<target>/release/ecad-eval`), else the workspace's
/// `target`.
fn target_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(dir);
    }
    let built = std::env::current_exe().ok().and_then(|exe| {
        let profile = exe.parent()?;
        matches!(profile.file_name()?.to_str()?, "release" | "debug")
            .then(|| profile.parent().map(Path::to_path_buf))
            .flatten()
    });
    built.unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .map_or_else(|| PathBuf::from("target"), |root| root.join("target"))
    })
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

/// The machine's model and cores.
fn machine() -> Machine {
    let model = Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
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

/// The process's CPU time so far, user and system, every thread.
fn cpu_seconds() -> Option<f64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct it's handed when it returns 0.
    let usage = unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0 {
            return None;
        }
        usage.assume_init()
    };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    Some(seconds(usage.ru_utime) + seconds(usage.ru_stime))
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
