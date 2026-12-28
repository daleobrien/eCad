//! Drawing an example: its sheet and board from the recipe, its tracks from
//! the routers (Route, then Improve, thoroughly), as the app's buttons do.

use std::path::Path;

use anyhow::{bail, Context, Result};
use ecad_api::{Api, Config};
use ecad_core::geometry::Pt;
use ecad_core::model::{Drawing, Part, Primitive, PrimitiveKind, Size, TitleBlock};
use ecad_core::{document, footprints};
use ecad_library::{carrier, library_folder};
use serde_json::{json, Value};

use crate::picture;
use crate::recipes::Recipe;

/// A3, in millimetres.
const SHEET: Size = Size::new(420.0, 297.0);

/// The example with nothing routed.
pub fn unrouted(recipe: &Recipe) -> Drawing {
    let mut drawing = carrier::wired(
        SHEET,
        recipe.board,
        &recipe.items,
        &[],
        recipe.nets,
        recipe.wires,
    );
    for ((x, y), words) in recipe.notes {
        let mut note = Primitive::template(PrimitiveKind::Text);
        note.points = vec![Pt::new(*x, *y)];
        // Straight, not round an arc.
        note.radius = 0.0;
        note.text = (*words).to_string();
        drawing.pages[0].parts.push(Part::new(vec![note], None));
    }
    drawing.title_block = Some(TitleBlock {
        title: recipe.title.to_string(),
        ..TitleBlock::default()
    });
    drawing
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

/// Draw and route `recipe` into its folder in `examples`, with its picture.
pub fn draw(recipe: &Recipe, examples: &Path) -> Result<()> {
    let folder = examples.join(recipe.id);
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{}.ecad", recipe.id));
    document::save_drawing(&unrouted(recipe), &file)?;
    route(&file)?;
    let mut drawing = document::load_drawing(&file)?;
    // The pins routing swapped are how it was drawn, so none is marked.
    drawing.swapped.clear();
    document::save_drawing(&drawing, &file)?;
    let footprints = footprints::for_board(&drawing, Some(&library_folder()));
    let picture = picture::draw(&drawing, &footprints)?;
    std::fs::write(folder.join(format!("{}.svg", recipe.id)), picture)?;
    Ok(())
}
