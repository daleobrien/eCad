//! `tune`: a run for each value of a knob, ranked against the default.

use std::path::Path;

use anyhow::{bail, Context, Result};

use super::run::run;
use crate::flags::{Flags, USAGE};
use crate::system::evals_dir;
use crate::{compare, routers, score, split, tune};

/// `tune`: each trial of the knobs (`tune.rs`) a run under
/// `evals/<name>/<label>` on `--split` (`quick` by default) with one
/// router, then the trials ranked against `default` in
/// `evals/<name>/tune.md`. The runs resume, so a tune stopped part way
/// carries on: give a fresh `--name` after changing the code. On
/// held-out it takes one value only, and its look goes in
/// `crates/ecad-eval/tuning.md` (with `--train`'s numbers for the value).
pub fn tune(flags: &Flags) -> Result<()> {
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
