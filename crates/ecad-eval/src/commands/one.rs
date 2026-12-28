//! `one`: a board routed by a router in this process, judged, and its line
//! printed. `run` starts it as a child.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use ecad_core::document::save_drawing;
use ecad_core::tuning;

use crate::board::Ready;
use crate::corpus::{board_id, kicad_connections, BoardRef};
use crate::flags::{settings, Flags, USAGE};
use crate::judge;
use crate::picture::{self, Drawn, Pictures};
use crate::result::{rounded, Budget, Neat, ResultLine};
use crate::routers::{self, Router};
use crate::system::{be_child, cpu_seconds, panic_message, peak_mb, stage, write_whole};

/// `one`: a board, a router, a line printed.
pub fn one(flags: &Flags) -> Result<()> {
    if let Some(tuning) = settings(flags)? {
        if tuning::set(tuning).is_err() {
            bail!("routing's tuning was read before --settings was");
        }
    }
    if flags.has("child") {
        be_child();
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
        out.as_deref().map(|dir| Keep {
            dir,
            pictures,
            boards: flags.has("keep"),
        }),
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

/// What to keep of a result besides its line: the folder it goes in, which
/// pictures, and whether the board itself (for `neat`).
#[derive(Clone, Copy)]
pub struct Keep<'a> {
    pub dir: &'a Path,
    pub pictures: Pictures,
    pub boards: bool,
}

/// `board` made ready and routed by `router`: its line (bar the pass and
/// peak memory), and the board's notes. With `keep`, a picture is drawn
/// into its folder's `svg/` when its choice wants one.
fn evaluate(
    board: &BoardRef,
    router: Router,
    budget: &Budget,
    kicad_connections: Option<u64>,
    keep: Option<Keep>,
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
        route_and_judge(&ready, router, budget, keep, &id)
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
/// KiCad's count; drawn and kept in `keep`'s folder if it wants it.
pub fn route_and_judge(
    ready: &Ready,
    router: Router,
    budget: &Budget,
    keep: Option<Keep>,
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
    if let Some(Keep { dir, .. }) = keep.filter(|k| k.boards) {
        let path = super::neat::kept(dir, id, router.name());
        let mut board = judged.laid.clone();
        board.footprints = ready.footprints.clone().into_iter().collect();
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        if let Err(e) = made
            .map_err(anyhow::Error::from)
            .and_then(|()| save_drawing(&board, &path))
        {
            eprintln!("{}: {e:#}", path.display());
        }
    }
    if let Some(Keep {
        dir: out, pictures, ..
    }) = keep
    {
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
            if let Err(e) = write_whole(&path, &picture::draw(&Drawn::from(&judged), &title)) {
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
        shared: Some(judged.shared),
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
        neat: Neat::of(&judged.laid, &ready.footprints, &judged.laid_copper),
        trace: routed.trace,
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
