//! `neat`: the boards a run kept (`run --keep`) measured for neatness again
//! (N1 of `docs/neat_plan.md`), so a changed measure is tried in seconds,
//! with nothing routed. With `--slide <n>`, they're written as a run of their
//! own first, each with its free pieces slid at random: the same boards but
//! for their looks.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{bail, Context, Result};
use ecad_core::document::{load_drawing, save_drawing};
use ecad_core::pour::fill_board;
use ecad_core::suggest::slid_at_random;
use ecad_core::{tuning, BoardCopper};

use crate::flags::{settings, Flags};
use crate::picture::{self, Drawn};
use crate::result::{read_results, results_path, Neat, ResultLine};
use crate::system::{evals_dir, write_whole};

/// Where a run keeps `board` as `router` left it.
pub fn kept(run: &Path, board: &str, router: &str) -> std::path::PathBuf {
    run.join("boards").join(format!("{board}.{router}.ecad"))
}

/// `neat <run> [--slide <n>] [--settings file.json]`.
pub fn neat(run: &str, flags: &Flags) -> Result<()> {
    if let Some(tuning) = settings(flags)? {
        if tuning::set(tuning).is_err() {
            bail!("routing's tuning was read before --settings was");
        }
    }
    let from = evals_dir().join(run);
    let to = match flags.get("slide") {
        Some(name) => evals_dir().join(name),
        None => from.clone(),
    };
    let slide = to != from;
    if slide {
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
                let made = measured(line, &from, slide.then_some(&*to));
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
    write_whole(&results_path(&to, 1), &text)?;
    println!(
        "{measured} of {} boards measured, into {}",
        lines.len(),
        to.display()
    );
    Ok(())
}

/// `line` with its kept board measured again, and whether it had one; first
/// slid at random and written to run `to`, when there is one.
fn measured(line: &ResultLine, from: &Path, to: Option<&Path>) -> Result<(ResultLine, bool)> {
    let path = kept(from, &line.board, &line.router);
    if !path.is_file() {
        return Ok((line.clone(), false));
    }
    let mut drawing = load_drawing(&path).with_context(|| format!("reading {}", path.display()))?;
    let footprints: std::collections::HashMap<_, _> =
        drawing.footprints.clone().into_iter().collect();
    if to.is_some() {
        drawing = slid_at_random(&drawing, &footprints, 1);
    }
    let fill = fill_board(&drawing, &footprints);
    let copper = BoardCopper::with_fills(&drawing, &footprints, Some(&fill));
    if let Some(to) = to {
        save_drawing(&drawing, kept(to, &line.board, &line.router))?;
        let drawn = Drawn {
            laid: &drawing,
            fill: &fill,
            copper: &copper,
            open_ends: &[],
            gate_at: &[],
        };
        let name = format!("{}.{}", line.board, line.router);
        let svg = picture::draw(&drawn, &format!("{name}, slid at random"));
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
