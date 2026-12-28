//! The starter library's parts and footprints, made from lists: `list` reads
//! the text, `package` draws footprints, `part` draws symbols and fills in
//! details, and `header` makes pin headers, both halves. [`make`] is all of
//! it; `main.rs` writes the files.
//!
//! Only the files it makes are its business: parts drawn by hand stay as
//! they are. Making a file again gives the same content, ids included.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ecad_core::document;
use ecad_core::footprint::Footprint;
use ecad_core::model::Part;

pub mod header;
pub mod list;
pub mod package;
pub mod part;

/// What a made file holds.
#[derive(Debug, PartialEq)]
pub enum Content {
    Part(Box<Part>),
    Footprint(Footprint),
}

/// One file of the library, as the lists would have it.
#[derive(Debug)]
pub struct Made {
    /// From the library's folder.
    pub path: PathBuf,
    pub content: Content,
}

/// How a file on disk compares with its list.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum State {
    Same,
    Differs,
    Missing,
}

impl Made {
    pub(crate) fn part(path: String, part: Part) -> Made {
        Made {
            path: path.into(),
            content: Content::Part(Box::new(part)),
        }
    }

    pub(crate) fn footprint(footprint: Footprint) -> Made {
        Made {
            path: format!("Footprints/{}.ecadfoot", footprint.name).into(),
            content: Content::Footprint(footprint),
        }
    }

    /// Whether the file in `library` holds this. What it says is compared,
    /// not its bytes: they change with the compression.
    pub fn state(&self, library: &Path) -> State {
        let path = library.join(&self.path);
        if !path.exists() {
            return State::Missing;
        }
        let same = match &self.content {
            Content::Part(part) => document::load_part(&path).is_ok_and(|p| p == **part),
            Content::Footprint(footprint) => {
                document::load_footprint(&path).is_ok_and(|f| f == *footprint)
            }
        };
        if same {
            State::Same
        } else {
            State::Differs
        }
    }

    pub fn save(&self, library: &Path) -> Result<()> {
        let path = library.join(&self.path);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        match &self.content {
            Content::Part(part) => document::save_part(part, &path)?,
            Content::Footprint(footprint) => document::save_footprint(footprint, &path)?,
        }
        Ok(())
    }
}

/// The repo's `Library`.
pub fn library_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Library")
}

/// Every file the lists make. `library` gives the hand-drawn parts and
/// footprints they name.
pub fn make(library: &Path) -> Result<Vec<Made>> {
    make_from(
        include_str!("../lists/packages.txt"),
        include_str!("../lists/parts.txt"),
        library,
    )
}

/// [`make`], from lists given.
pub fn make_from(packages: &str, parts: &str, library: &Path) -> Result<Vec<Made>> {
    let mut made = Vec::new();
    for block in list::read(packages).context("packages.txt")? {
        let at = block.line;
        let package = package::Package::read(&block)
            .with_context(|| format!("packages.txt, the package at line {at}"))?;
        made.push(Made::footprint(package.footprint()));
    }
    for block in list::read(parts).context("parts.txt")? {
        let at = block.line;
        let more = match block.kind.as_str() {
            "headers" => header::make(&block),
            "part" => part::make(&block, &made, library),
            other => Err(anyhow::anyhow!("\"{other}\" isn't a thing to make")),
        };
        made.extend(more.with_context(|| format!("parts.txt, line {at}"))?);
    }
    for (i, file) in made.iter().enumerate() {
        if made[..i].iter().any(|other| other.path == file.path) {
            bail!("{} is made twice", file.path.display());
        }
    }
    Ok(made)
}
