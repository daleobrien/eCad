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
//! - `ecad-eval neat <run> [--slide <n>]` measures the boards a run kept
//!   (`run --keep`) for neatness again (`docs/neat_plan.md`), or writes them
//!   as run `<n>` with their free pieces slid at random.
//! - `ecad-eval kicad <run> --out <dir>` writes the boards a run kept as
//!   KiCad boards, for KiCad's DRC to judge (`scripts/kicad_judge.py`).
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
//! `flags` reads the command line, `commands/` has a file per command,
//! `corpus` finds the boards and `system` asks the machine. `board` makes a board ready, `routers` routes it, `judge` judges what
//! was routed, `picture` draws it, `pool` runs the children, and `result`
//! holds the lines written; `score` and `compare` are E2.

mod board;
mod cases;
mod commands;
mod compare;
mod corpus;
mod flags;
mod judge;
mod maps;
mod picture;
mod pool;
mod result;
mod routers;
mod score;
mod split;
mod system;
#[cfg(test)]
mod tests;
mod tune;

use anyhow::{bail, Result};

use flags::{Flags, USAGE};

/// The app's, so that what's measured is what it does.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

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
        ("one", []) => commands::one::one(&flags),
        ("run", []) => commands::run::run(&flags),
        ("compare", [base, new]) => commands::compare::compare_runs(base, new, &flags),
        ("baseline", [run]) => commands::compare::write_baseline(run, &flags),
        ("split", []) => commands::split::write_splits(&flags),
        ("tune", []) => commands::tune::tune(&flags),
        ("neat", [run]) => commands::neat::neat(run, &flags),
        ("kicad", [run]) => commands::kicad::kicad(run, &flags),
        ("cases", []) => cases::run::cases(&flags),
        (
            "one" | "run" | "compare" | "baseline" | "split" | "tune" | "cases" | "neat" | "kicad",
            _,
        ) => {
            bail!("{command}: wrong arguments {positional:?}\n{USAGE}")
        }
        _ => bail!("no command {command:?}\n{USAGE}"),
    }
}
