//! A folder of examples (the ecad-examples repo): `order.txt` names them in
//! order, and each has a folder with `example.json` (what it says of itself),
//! its drawing, its picture and a `README.md`. Everything is checked: each
//! passes Check with nothing left to route and makes its manufacturing files,
//! and one whose recipe has a barrier still keeps to it ([`barrier`]).
//! Then its picture is drawn and [`INDEX`] written.

use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use ecad_core::board_copper::BoardCopper;
use ecad_core::examples::{read_index, write_index, Example, INDEX};
use ecad_core::model::Drawing;
use ecad_core::netlist::Netlist;
use ecad_core::{checks, document, footprints, gerber, pour};
use ecad_library::library_folder;
use serde::Deserialize;

use crate::{barrier, picture, recipe};

const ORDER: &str = "order.txt";

/// `example.json`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct About {
    title: String,
    summary: String,
    group: String,
    #[serde(default)]
    tags: Vec<String>,
    built: bool,
}

/// A file that's made: where, and what's in it.
type Made = (String, String);

/// The files made from the examples in `folder`: their pictures and the list.
pub fn make(folder: &Path) -> Result<Vec<Made>> {
    let order = std::fs::read_to_string(folder.join(ORDER)).context(ORDER)?;
    let ids: Vec<&str> = order.lines().map(str::trim).collect();
    let ids: Vec<&str> = ids.into_iter().filter(|id| !id.is_empty()).collect();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.join("example.json").exists() && !ids.contains(&name) {
            bail!("{name} isn't in {ORDER}");
        }
    }
    let recipes = recipe::all()?;
    let mut made = Vec::new();
    let mut examples = Vec::new();
    for id in ids {
        let (example, picture) = one(folder, id, &recipes).with_context(|| id.to_string())?;
        made.push((example.picture.clone(), picture));
        examples.push(example);
    }
    let index = write_index(&examples)?;
    // As the app will read it: one it would leave out is a mistake here.
    let read = read_index(index.as_bytes())?;
    if let Some(lost) = examples.iter().find(|e| !read.contains(e)) {
        bail!("{} has a name, title or file the app won't take", lost.id);
    }
    made.push((INDEX.to_string(), index));
    Ok(made)
}

fn one(folder: &Path, id: &str, recipes: &[recipe::Recipe]) -> Result<(Example, String)> {
    let at = |ending: &str| format!("{id}/{id}.{ending}");
    let about = std::fs::read(folder.join(id).join("example.json")).context("example.json")?;
    let about: About = serde_json::from_slice(&about).context("example.json")?;
    ensure!(folder.join(id).join("README.md").exists(), "no README.md");

    let bytes = std::fs::read(folder.join(at("ecad"))).context("its drawing")?;
    let format = document::inspect(&bytes)?;
    let picture = examine(id, &bytes)?;
    // However it's been changed since it was drawn.
    let recipe = recipes.iter().find(|recipe| recipe.id == id);
    if let Some(apart) = recipe.and_then(|recipe| recipe.apart.as_ref()) {
        let crossed = barrier::problems(&document::read_drawing(&bytes)?, apart);
        ensure!(crossed.is_empty(), "{}", crossed.join("\n"));
    }

    let example = Example {
        id: id.to_string(),
        title: about.title,
        summary: about.summary,
        group: about.group,
        tags: about.tags,
        built: about.built,
        file: at("ecad"),
        picture: at("svg"),
        version: format.version,
        revision: format.revision,
    };
    Ok((example, picture))
}

/// Check the drawing in `bytes` as someone about to order it would, and
/// draw its picture.
fn examine(id: &str, bytes: &[u8]) -> Result<String> {
    let drawing = document::read_drawing(bytes)?;
    let footprints = footprints::for_board(&drawing, Some(&library_folder()));
    let wrong = problems(&drawing);
    ensure!(wrong.is_empty(), "Check finds:\n{}", wrong.join("\n"));
    ensure!(drawing.swapped.is_empty(), "swapped pins still marked");
    gerber::manufacturing(&drawing, &footprints, id).context("its manufacturing files")?;
    picture::draw(&drawing, &footprints)
}

/// What Check has to say, and what's left to route.
pub fn problems(drawing: &Drawing) -> Vec<String> {
    let footprints = footprints::for_board(drawing, Some(&library_folder()));
    let fills = pour::fill_board(drawing, &footprints);
    let report = checks::run(drawing, &footprints, Some(&fills));
    let open = report.open.iter().map(|i| i.message.clone());
    let nets = Netlist::new(drawing).nets;
    let copper = BoardCopper::with_fills(drawing, &footprints, Some(&fills));
    let left = copper.unrouted().into_iter().map(|line| {
        let pad = |n: usize| format!("{} pad {}", copper.pads[n].reference, copper.pads[n].number);
        let (from, to) = (pad(line.pads.0), pad(line.pads.1));
        format!("{} to route, {from} to {to}", nets[line.net].name)
    });
    let left: Vec<String> = left.collect();
    debug_assert_eq!(left.len(), report.unrouted);
    open.chain(left).collect()
}

/// The files in `folder` that aren't as [`make`] has them.
pub fn behind(folder: &Path, made: &[Made]) -> Vec<String> {
    let is_behind = |(name, content): &&Made| {
        let kept = std::fs::read_to_string(folder.join(name)).ok();
        !kept.is_some_and(|kept| {
            kept == *content || (name.ends_with(".svg") && picture::is_same(&kept, content))
        })
    };
    let behind = made.iter().filter(is_behind);
    behind.map(|(name, _)| name.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{draw, recipe};

    /// Those that come with eCad, copies of the repo's.
    #[test]
    fn the_built_in_examples_are_good_and_their_pictures_true() {
        let folder = library_folder().join("../Samples");
        let index = std::fs::read(folder.join(INDEX)).unwrap();
        let examples = read_index(&index).unwrap();
        assert!(!examples.is_empty());
        for example in examples {
            let bytes = std::fs::read(folder.join(&example.file)).unwrap();
            let picture = examine(&example.id, &bytes).unwrap();
            let kept = std::fs::read_to_string(folder.join(&example.picture)).unwrap();
            assert!(
                picture::is_same(&picture, &kept),
                "{}: build and copy it again",
                example.id
            );
        }
    }

    /// With the parts and nets joined, before a track is laid.
    #[test]
    fn every_recipe_passes_check_but_for_its_routes() {
        let recipes = recipe::all().unwrap();
        // A second or two each, so a few at a time.
        std::thread::scope(|scope| {
            for some in recipes.chunks(recipes.len().div_ceil(6)) {
                scope.spawn(move || some.iter().for_each(passes_unrouted));
            }
        });
    }

    fn passes_unrouted(recipe: &recipe::Recipe) {
        let drawing = draw::unrouted(recipe, 0).unwrap();
        let footprints = footprints::for_board(&drawing, Some(&library_folder()));
        let report = checks::run(&drawing, &footprints, None);
        let open: Vec<_> = report.open.iter().map(|i| &i.message).collect();
        assert!(open.is_empty(), "{}: {open:#?}", recipe.id);
        assert!(report.unrouted > 0);
    }
}
