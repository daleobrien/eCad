//! `ecad-examples`: for the example boards, which are kept in a repo of
//! their own and read from there by the app (`docs/examples.md`).
//!
//! - `ecad-examples draw FOLDER [ID…]` draws and routes the boards in
//!   `recipes.rs` afresh, over what's there: every one, or those named.
//! - `ecad-examples build FOLDER` checks every example in the folder, draws
//!   its picture and writes the list the app reads.
//! - `ecad-examples check FOLDER` does the same but changes nothing, and
//!   fails when a file isn't as `build` would write it.

mod draw;
mod list;
mod picture;
mod recipes;

use std::path::Path;

use anyhow::{bail, Context, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["draw", folder, ids @ ..] => {
            let recipes = recipes::all();
            if let Some(id) = ids.iter().find(|id| recipes.iter().all(|r| r.id != **id)) {
                bail!("no recipe is called {id}");
            }
            for recipe in &recipes {
                if ids.is_empty() || ids.contains(&recipe.id) {
                    draw::draw(recipe, Path::new(folder)).context(recipe.id)?;
                    println!("drawn: {}", recipe.id);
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
        _ => bail!("usage: ecad-examples draw FOLDER [ID…] | build FOLDER | check FOLDER"),
    }
    Ok(())
}
