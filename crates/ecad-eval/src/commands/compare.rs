//! `compare` and `baseline`: two runs set side by side, and a run written
//! as `baseline.json`.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::flags::{Flags, USAGE};
use crate::system::{evals_dir, write_whole};
use crate::{compare, score};

/// `compare`: `base` against `new`, printed (and written to `--md`); with
/// `--fail-on-worse`, exits 1 when any board's verdict dropped.
pub fn compare_runs(base: &str, new: &str, flags: &Flags) -> Result<()> {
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

/// `baseline`: `run` as `baseline.json` (`--out`, else
/// `crates/ecad-eval/baseline.json`).
pub fn write_baseline(run: &str, flags: &Flags) -> Result<()> {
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
