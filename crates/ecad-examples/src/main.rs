//! `ecad-examples`: for the example boards, which are kept in a repo of
//! their own and read from there by the app (`docs/examples.md`).
//!
//! - `ecad-examples draw FOLDER [ID…]` draws and routes the boards in
//!   `recipes/` afresh, over what's there: every one, or those named. `place`
//!   does all but the routing, to look at first.
//! - `ecad-examples build FOLDER` checks every example in the folder, draws
//!   its picture and writes the list the app reads.
//! - `ecad-examples check FOLDER` does the same but changes nothing, and
//!   fails when a file isn't as `build` would write it.
//! - `ecad-examples cover LIBRARY OUT.png`, for `make cover`, draws the
//!   README's picture from the library's parts (`cover.rs`).

mod barrier;
mod cover;
mod draw;
mod joints;
mod list;
mod picture;
mod place;
mod recipe;
mod sheet;

use std::path::Path;

use anyhow::{bail, Context, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [how @ ("draw" | "place"), folder, ids @ ..] => {
            let recipes = recipe::all()?;
            if let Some(id) = ids.iter().find(|id| recipes.iter().all(|r| r.id != **id)) {
                bail!("no recipe is called {id}");
            }
            for recipe in &recipes {
                if ids.is_empty() || ids.contains(&recipe.id.as_str()) {
                    let wrong = draw::draw(recipe, Path::new(folder), *how == "draw")
                        .with_context(|| recipe.id.clone())?;
                    println!("drawn: {}", recipe.id);
                    for wrong in wrong.iter().filter(|_| *how == "draw") {
                        println!("  {wrong}");
                    }
                }
            }
        }
        ["build", folder] => {
            let folder = Path::new(folder);
            let made = list::make(folder)?;
            for name in list::behind(folder, &made) {
                let content = made.iter().find(|(n, _)| *n == name);
                std::fs::write(folder.join(&name), &content.context("made")?.1)?;
                println!("written: {name}");
            }
        }
        ["check", folder] => {
            let folder = Path::new(folder);
            let behind = list::behind(folder, &list::make(folder)?);
            if !behind.is_empty() {
                bail!("run `ecad-examples build`: {}", behind.join(", "));
            }
            println!("every example is good");
        }
        ["cover", library, out] => std::fs::write(out, cover::draw(Path::new(library))?)?,
        _ => bail!(
            "usage: ecad-examples draw|place FOLDER [ID…] | build FOLDER | check FOLDER | \
             cover LIBRARY OUT.png"
        ),
    }
    Ok(())
}
