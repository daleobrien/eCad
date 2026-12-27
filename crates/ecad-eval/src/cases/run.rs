//! `ecad-eval cases` (E4): every case, or those `--only` names, routed by
//! each router and graded. All in this process, on a few threads: a child
//! each would cost more than the routing. Writes `evals/<name>/` as `run`
//! does (`run.json`, `results.jsonl`, `svg/`, so `compare` sets two runs
//! side by side) and the tables as `cases.md`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{bail, Context, Result};
use ecad_core::tuning;

use super::grade::{tables, Row};
use super::{planted, text, Case};
use crate::board::Ready;
use crate::flags::Flags;
use crate::judge::Judged;
use crate::picture::{self, Pictures};
use crate::result::{rounded, Budget, ResultLine, RunHeader};
use crate::routers::Router;

/// What `run.json` has as its corpus.
const CORPUS: &str = "cases";

/// The witness's name in lines and pictures.
const WITNESS: &str = "witness";

/// `cases`: see the module's doc.
pub fn cases(flags: &Flags) -> Result<()> {
    if let Some(tuning) = crate::flags::settings(flags)? {
        if tuning::set(tuning).is_err() {
            bail!("routing's tuning was read before --settings was");
        }
    }
    let seeds = if flags.has("held-out") {
        planted::HELD_OUT
    } else {
        planted::SEEDS
    };
    let mut cases = text::drawn()?;
    cases.extend(planted::planted(&seeds));
    if let Some(parts) = flags.list("only") {
        cases.retain(|c| parts.iter().any(|p| c.id.contains(p.as_str())));
    }
    if cases.is_empty() {
        bail!("no case is named by --only");
    }
    if flags.has("list") {
        for case in &cases {
            println!("{}: {}", case.id, case.why);
        }
        return Ok(());
    }
    let routers = flags.routers()?;
    let budget = flags.budget()?;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let at_once: usize = flags.number("jobs", (cores / 2).max(1))?;
    let pictures = flags.pictures()?;
    let name = flags.get("name").unwrap_or("cases");
    let out = crate::system::evals_dir().join(name);
    // A run of cases is quick, so one of the same name is written over;
    // a run of the corpus never is.
    if let Ok(old) = std::fs::read_to_string(out.join("run.json")) {
        let old: RunHeader = serde_json::from_str(&old)?;
        if old.corpus != CORPUS {
            bail!("{} is a run of the corpus", out.display());
        }
        if out.join("svg").is_dir() {
            std::fs::remove_dir_all(out.join("svg"))?;
        }
    }
    std::fs::create_dir_all(out.join("svg"))
        .with_context(|| format!("making {}", out.display()))?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let header = RunHeader {
        name: name.to_string(),
        ecad_commit: crate::system::git(repo, &["rev-parse", "HEAD"]),
        ecad_dirty: !crate::system::git(repo, &["status", "--porcelain"]).is_empty(),
        corpus: CORPUS.into(),
        routers: routers.iter().map(|r| r.name().to_string()).collect(),
        budget: budget.clone(),
        jobs: at_once,
        repeat: 1,
        settings: tuning::current().changes(),
        machine: crate::system::machine(),
        started: crate::system::now_utc(),
        ..RunHeader::default()
    };
    crate::system::write_whole(
        &out.join("run.json"),
        &serde_json::to_string_pretty(&header)?,
    )?;

    // Each case's witness first, which must hold, then case × router.
    let ready: Vec<(Ready, ResultLine)> = cases
        .iter()
        .map(|case| {
            let ready = case.ready();
            let judged = case.witness(&ready)?;
            if pictures == Pictures::All {
                let title = format!("{} · {WITNESS} · {}", case.id, case.why);
                let path = out.join("svg").join(format!("{}.{WITNESS}.svg", case.id));
                crate::system::write_whole(&path, &picture::draw(&(&judged).into(), &title))?;
            }
            let line = witness_line(case, &ready, &judged);
            Ok((ready, line))
        })
        .collect::<Result<_>>()?;
    let jobs: Vec<(usize, Router)> = (0..cases.len())
        .flat_map(|c| routers.iter().map(move |&r| (c, r)))
        .collect();
    eprintln!(
        "{} cases × {} routers, {}, {at_once} at once, into {}",
        cases.len(),
        routers.len(),
        budget.text(),
        out.display()
    );
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<Option<ResultLine>>> = Mutex::new(vec![None; jobs.len()]);
    std::thread::scope(|scope| {
        for _ in 0..at_once.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(c, router)) = jobs.get(i) else {
                    break;
                };
                let picture = Some((out.as_path(), pictures));
                let mut line = route_case(&cases[c], &ready[c].0, router, &budget, picture);
                if at_once > 1 {
                    // It's the process's, so every thread's.
                    line.cpu_s = None;
                }
                if let Ok(mut done) = done.lock() {
                    done[i] = Some(line);
                }
            });
        }
    });
    let lines: Vec<ResultLine> = done
        .into_inner()
        .ok()
        .and_then(|lines| lines.into_iter().collect())
        .context("a case wasn't routed")?;
    let mut text = String::new();
    for line in &lines {
        text.push_str(&serde_json::to_string(line)?);
        text.push('\n');
    }
    crate::system::write_whole(&out.join("results.jsonl"), &text)?;
    let rows: Vec<Row> = cases
        .iter()
        .zip(ready)
        .zip(lines.chunks(routers.len()))
        .map(|((case, (_, witness)), lines)| Row {
            case,
            witness,
            lines: lines.to_vec(),
        })
        .collect();
    let names: Vec<&str> = routers.iter().map(|r| r.name()).collect();
    let report = tables(&rows, &names);
    crate::system::write_whole(&out.join("cases.md"), &report)?;
    print!("{report}");
    Ok(())
}

/// `case` routed by `router` and judged; a panic is a line saying so.
pub fn route_case(
    case: &Case,
    ready: &Ready,
    router: Router,
    budget: &Budget,
    picture: Option<(&Path, Pictures)>,
) -> ResultLine {
    let routed = catch_unwind(AssertUnwindSafe(|| {
        let keep = picture.map(|(dir, pictures)| crate::commands::one::Keep {
            dir,
            pictures,
            boards: false,
        });
        crate::commands::one::route_and_judge(ready, router, budget, keep, &case.id)
    }));
    let mut line = routed.unwrap_or_else(|panic| ResultLine {
        router: router.name().to_string(),
        status: "panicked".into(),
        error: Some(crate::system::panic_message(&*panic)),
        wanted: ready.wanted.len(),
        ..ResultLine::default()
    });
    line.board = case.id.clone();
    line
}

/// The witness as a line, for its quality.
pub fn witness_line(case: &Case, ready: &Ready, judged: &Judged) -> ResultLine {
    ResultLine {
        board: case.id.clone(),
        router: WITNESS.into(),
        status: "ok".into(),
        wanted: ready.wanted.len(),
        open: judged.open,
        gate: judged.gate,
        length_mm: rounded(judged.length_mm, 3),
        vias: judged.vias,
        ..ResultLine::default()
    }
}
