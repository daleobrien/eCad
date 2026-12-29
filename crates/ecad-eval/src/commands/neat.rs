//! `neat`: the boards a run kept (`run --keep`) measured for neatness again
//! (N1 of `docs/neat_plan.md`), so a changed measure is tried in seconds,
//! with nothing routed. With `--slide <n>`, they're written as a run of their
//! own first, each with its free pieces slid at random: the same boards but
//! for their looks. With `--neaten <n>`, they're laid more neatly instead (N2),
//! as the end of a run does, to try a change to that in a minute. With
//! `--bundle <n>`, their routes are laid again in bundles (N5), as Neater does.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{bail, Context, Result};
use ecad_core::document::{load_drawing, save_drawing};
use ecad_core::pour::fill_board;
use ecad_core::suggest::{laid_in_bundles, laid_neatly, slid_at_random};
use ecad_core::{tuning, BoardCopper};

use crate::flags::{settings, Flags};
use crate::picture::{self, Drawn};
use crate::result::{read_results, results_path, Neat, ResultLine};
use crate::system::{evals_dir, write_whole};

/// Where a run keeps `board` as `router` left it.
pub fn kept(run: &Path, board: &str, router: &str) -> std::path::PathBuf {
    run.join("boards").join(format!("{board}.{router}.ecad"))
}

/// What's done to kept boards before they're measured, for a run of their own.
#[derive(Clone, Copy)]
enum Change {
    Slide,
    Neaten,
    Bundle,
}

/// `neat <run> [--slide <n> | --neaten <n> | --bundle <n>] [--settings file.json]`.
pub fn neat(run: &str, flags: &Flags) -> Result<()> {
    if let Some(tuning) = settings(flags)? {
        if tuning::set(tuning).is_err() {
            bail!("routing's tuning was read before --settings was");
        }
    }
    let from = evals_dir().join(run);
    let changes = [
        ("slide", Change::Slide),
        ("neaten", Change::Neaten),
        ("bundle", Change::Bundle),
    ];
    let asked = changes
        .into_iter()
        .find_map(|(flag, change)| Some((change, evals_dir().join(flags.get(flag)?))));
    let to = asked.as_ref().map_or(&from, |(_, to)| to);
    if asked.is_some() && *to == from {
        bail!("give the new run a name of its own");
    }
    if asked.is_some() {
        for folder in ["boards", "svg"] {
            std::fs::create_dir_all(to.join(folder))
                .with_context(|| format!("making {}", to.display()))?;
        }
        std::fs::copy(from.join("run.json"), to.join("run.json"))
            .with_context(|| format!("reading {}", from.join("run.json").display()))?;
    }
    let lines = read_results(&results_path(&from, 1))?;
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..(cores / 2).max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(line) = lines.get(i) else { break };
                let made = measured(line, &from, asked.as_ref());
                done.lock().expect("no thread panicked").push((i, made));
            });
        }
    });
    let mut done = done.into_inner().expect("no thread panicked");
    done.sort_by_key(|(i, _)| *i);
    let (mut text, mut measured) = (String::new(), 0);
    for (_, line) in done {
        let (line, looked) = line?;
        measured += usize::from(looked);
        text.push_str(&serde_json::to_string(&line)?);
        text.push('\n');
    }
    if measured == 0 {
        bail!("{} kept no boards: run it with --keep", from.display());
    }
    write_whole(&results_path(to, 1), &text)?;
    println!(
        "{measured} of {} boards measured, into {}",
        lines.len(),
        to.display()
    );
    Ok(())
}

/// `line` with its kept board measured again, and whether it had one; first
/// changed as `asked` and written to its run, when there is one.
fn measured(
    line: &ResultLine,
    from: &Path,
    asked: Option<&(Change, PathBuf)>,
) -> Result<(ResultLine, bool)> {
    let path = kept(from, &line.board, &line.router);
    if !path.is_file() {
        return Ok((line.clone(), false));
    }
    let mut drawing = load_drawing(&path).with_context(|| format!("reading {}", path.display()))?;
    let footprints: std::collections::HashMap<_, _> =
        drawing.footprints.clone().into_iter().collect();
    if let Some((change, _)) = asked {
        drawing = match change {
            Change::Slide => slid_at_random(&drawing, &footprints, 1),
            Change::Neaten => laid_neatly(&drawing, &footprints),
            Change::Bundle => laid_in_bundles(&drawing, &footprints).unwrap_or(drawing),
        };
    }
    let fill = fill_board(&drawing, &footprints);
    let copper = BoardCopper::with_fills(&drawing, &footprints, Some(&fill));
    if let Some((change, to)) = asked {
        save_drawing(&drawing, kept(to, &line.board, &line.router))?;
        let drawn = Drawn {
            laid: &drawing,
            fill: &fill,
            copper: &copper,
            open_ends: &[],
            gate_at: &[],
        };
        let what = match change {
            Change::Slide => "slid at random",
            Change::Neaten => "laid neatly",
            Change::Bundle => "laid in bundles",
        };
        let name = format!("{}.{}", line.board, line.router);
        let svg = picture::draw(&drawn, &format!("{name}, {what}"));
        write_whole(&to.join("svg").join(format!("{name}.svg")), &svg)?;
    }
    let neat = Neat::of(&drawing, &footprints, &copper);
    Ok((
        ResultLine {
            neat,
            ..line.clone()
        },
        true,
    ))
}
