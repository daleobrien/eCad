//! Drawing an example: its sheet and board from the recipe, its tracks from
//! the routers (Route, then Improve, thoroughly), as the app's buttons do.

use std::path::Path;

use anyhow::{bail, Context, Result};
use ecad_api::{Api, Config};
use ecad_core::checks::Rule;
use ecad_core::model::Drawing;
use ecad_core::{document, footprints};
use ecad_library::library_folder;
use serde_json::{json, Value};

use crate::recipe::Recipe;
use crate::{barrier, joints, list, picture, place, sheet};

/// How many ways of placing a board are tried.
const TRIES: u64 = 12;

/// What Check says of a footprint that's as its maker draws it: the footprint,
/// the rule and why it's accepted.
const AS_DRAWN: [(&str, Rule, &str); 1] = [(
    "USB-C 2.0 USB4105",
    Rule::PadByHole,
    "The pads and pegs are where GCT's drawing of the USB4105 (rev. B4) has them",
)];

/// The example with nothing routed, its parts placed from `seed`.
pub fn unrouted(recipe: &Recipe, seed: u64) -> Result<Drawing> {
    let mut drawing = sheet::draw(recipe).context("its sheet")?;
    place::place(recipe, &mut drawing, seed).context("its board")?;
    accept_as_drawn(&mut drawing);
    Ok(drawing)
}

/// Accept what's in [`AS_DRAWN`] of the footprints on `drawing`'s board.
fn accept_as_drawn(drawing: &mut Drawing) {
    for (footprint, rule, why) in AS_DRAWN {
        let boards = drawing.pages.iter().filter_map(|page| page.board.as_ref());
        let mut placed = boards.flat_map(|board| &board.placements);
        if placed.any(|p| p.footprint == footprint) {
            drawing.waive(&rule.key(format!("footprint:{footprint}")), why);
        }
    }
}

/// Route the board in `file`, and save it there.
pub fn route(file: &Path) -> Result<()> {
    let folder = file.parent().context("no folder")?;
    let mut api = Api::new(Config {
        roots: vec![folder.to_path_buf()],
        library: Some(library_folder()),
    })?;
    let mut call = |command: Value| -> Result<Value> {
        api.call_json(command)
            .map_err(|error| anyhow::anyhow!("{}", error.message))
    };
    let name = file.file_name().and_then(|n| n.to_str()).context("name")?;
    let opened = call(json!({"command": "open", "path": name}))?;
    let session = opened["session"]["id"]
        .as_str()
        .context("no session")?
        .to_string();
    let job = call(json!({"command": "improve", "session": session, "effort": "thorough"}))?;
    let job = job["job"].as_str().context("no job")?.to_string();
    let ended = call(json!({"command": "job_wait", "job": job, "timeout_s": 600}))?;
    if ended["state"] == "running" {
        bail!("it's still routing after ten minutes");
    }
    call(json!({"command": "lay", "job": job}))?;
    call(json!({"command": "save", "session": session}))?;
    Ok(())
}

/// Draw `recipe` into its folder in `examples`, with its picture, and route
/// it unless it's only to be looked at. A few ways of placing its parts are
/// tried until Check has nothing to say, and the best is kept. Says what's
/// wrong with it still.
pub fn draw(recipe: &Recipe, examples: &Path, routed: bool) -> Result<Vec<String>> {
    let folder = examples.join(&recipe.id);
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{}.ecad", recipe.id));
    let mut best: Option<(Vec<String>, Drawing)> = None;
    for seed in 0..if routed { TRIES } else { 1 } {
        let mut drawing = unrouted(recipe, seed)?;
        if routed {
            document::save_drawing(&drawing, &file)?;
            route(&file)?;
            drawing = document::load_drawing(&file)?;
            let before = list::problems(&drawing);
            if !before.is_empty() {
                let mut squared = drawing.clone();
                for board in squared.pages.iter_mut().filter_map(|p| p.board.as_mut()) {
                    joints::square(&mut board.tracks);
                }
                if list::problems(&squared).len() < before.len() {
                    drawing = squared;
                }
            }
        }
        // The pins routing swapped are how it was drawn, so none is marked.
        drawing.swapped.clear();
        let mut wrong = list::problems(&drawing);
        if let Some(apart) = &recipe.apart {
            wrong.extend(barrier::problems(&drawing, apart));
        }
        let done = wrong.is_empty();
        if routed && !done {
            // Said as it goes: a big board's twelve take an hour.
            eprintln!("{}, placement {seed}: {}", recipe.id, wrong.join("; "));
        }
        if best.as_ref().is_none_or(|(b, _)| wrong.len() < b.len()) {
            // So there's something to look at while it tries the others.
            save_picture(&drawing, &folder, &recipe.id)?;
            best = Some((wrong, drawing));
        }
        if done {
            break;
        }
    }
    let (wrong, drawing) = best.context("nothing drawn")?;
    document::save_drawing(&drawing, &file)?;
    Ok(wrong)
}

fn save_picture(drawing: &Drawing, folder: &Path, id: &str) -> Result<()> {
    let footprints = footprints::for_board(drawing, Some(&library_folder()));
    let picture = picture::draw(drawing, &footprints)?;
    std::fs::write(folder.join(format!("{id}.svg")), picture)?;
    Ok(())
}
