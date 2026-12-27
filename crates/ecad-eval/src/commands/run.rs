//! `run`: every board asked for × each router, each in a child of its own,
//! and with `--repeat` the passes set beside each other.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use ecad_core::tuning;

use super::split::in_split;
use crate::corpus::{board_ids, kicad_connections, picked, BoardRef};
use crate::flags::{extras, settings, Flags, USAGE};
use crate::result::{mend_results, read_results, results_path, ResultLine, RunHeader};
use crate::system::{evals_dir, git, machine, now_utc};
use crate::{compare, pool};

/// `run`: every board asked for × each router, each in a child, so many
/// at once.
pub fn run(flags: &Flags) -> Result<()> {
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
                n == "notes"
                    || n == "svg"
                    || n == "boards"
                    || n == "repeat.txt"
                    || n.starts_with("results")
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
        if resume && mend_results(&path)? {
            println!(
                "{}: its last line was cut short, and is routed again",
                path.display()
            );
        }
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
                if flags.has("keep") {
                    command.arg("--keep");
                }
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
pub fn repeat_differences(first: &[ResultLine], again: &[ResultLine], pass: usize) -> String {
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
