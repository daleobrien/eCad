//! `ecad-font`: makes the silkscreen's stroke font, the table in
//! `ecad-core/src/data/silk/glyphs.rs`, from a FontoBene font.
//!
//! `ecad-font FONT.bene GLYPHS.rs [--lines]`
//!
//! NewStroke Bene is at <https://github.com/fontobene/fontobene-fonts>. The
//! font is read by `bene.rs`; `table.rs` writes it as Rust, with smooth arcs
//! fitted by `fit_arcs.rs` to the pieces of a font that has none of its own.
//! `--lines` leaves its straight pieces straight.

mod bene;
mod fit_arcs;
mod table;

use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (options, paths): (Vec<&str>, Vec<&str>) = args
        .iter()
        .map(String::as_str)
        .partition(|arg| arg.starts_with("--"));
    let ([from, to], [] | ["--lines"]) = (paths.as_slice(), options.as_slice()) else {
        bail!("usage: ecad-font FONT.bene GLYPHS.rs [--lines]");
    };
    let text = fs::read_to_string(from).with_context(|| from.to_string())?;
    let font = bene::parse(&text)?;
    let outlines = table::outlines(&font, options.is_empty())?;
    let name = Path::new(from).file_name().and_then(|name| name.to_str());
    let made = table::write(&font, &outlines, name.context("the font has no name")?)?;
    fs::write(to, made).with_context(|| to.to_string())?;

    let strokes = || outlines.values().flat_map(|outline| &outline.strokes);
    println!(
        "Wrote {to}: {} glyphs, {} pieces, {} of them arcs",
        outlines.len(),
        strokes().map(|stroke| stroke.len() - 1).sum::<usize>(),
        strokes()
            .flatten()
            .filter(|(_, _, bend)| *bend != 0)
            .count()
    );
    Ok(())
}
