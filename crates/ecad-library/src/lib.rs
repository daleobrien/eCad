//! The starter library's parts and footprints, made from lists: `list` reads
//! the text, `package` draws chips' footprints and `board` all others,
//! `part` makes symbols that are boxes of pins and fills in details,
//! `symbol` reads those drawn line by line, and `header` makes pin headers,
//! both halves. [`make`] is all of it; `main.rs`
//! writes the files. `carrier` draws a board from the library's parts.
//!
//! Only the files it makes are its business: parts drawn by hand stay as
//! they are. Making a file again gives the same content, ids included.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ecad_core::document;
use ecad_core::footprint::Footprint;
use ecad_core::footprints;
use ecad_core::model::Part;

pub mod board;
pub mod carrier;
pub mod header;
pub mod list;
pub mod package;
pub mod part;
pub mod symbol;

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

    /// `footprint`, in `folder` below the library's `Footprints`.
    pub(crate) fn footprint(folder: &str, footprint: Footprint) -> Made {
        let file = format!("{}.{}", footprint.name, footprints::EXTENSION);
        Made {
            path: Path::new(footprints::FOLDER).join(folder).join(file),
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

/// The lists of footprints and of parts, by file name.
const FOOTPRINTS: [(&str, &str); 3] = [
    ("packages.txt", include_str!("../lists/packages.txt")),
    (
        "board_packages.txt",
        include_str!("../lists/board_packages.txt"),
    ),
    (
        "everyday_packages.txt",
        include_str!("../lists/everyday_packages.txt"),
    ),
];
const PARTS: [(&str, &str); 3] = [
    ("parts.txt", include_str!("../lists/parts.txt")),
    ("boards.txt", include_str!("../lists/boards.txt")),
    ("everyday.txt", include_str!("../lists/everyday.txt")),
];

/// Drawings for the parts to use; they make no files of their own.
const SYMBOLS: &str = include_str!("../lists/symbols.txt");

/// Every file the lists make. `library` gives the hand-drawn parts and
/// footprints they name.
pub fn make(library: &Path) -> Result<Vec<Made>> {
    make_all(&FOOTPRINTS, &PARTS, library)
}

/// [`make`], from lists given.
pub fn make_from(packages: &str, parts: &str, library: &Path) -> Result<Vec<Made>> {
    make_all(
        &[("packages.txt", packages)],
        &[("parts.txt", parts)],
        library,
    )
}

fn make_all(
    footprints: &[(&str, &str)],
    parts: &[(&str, &str)],
    library: &Path,
) -> Result<Vec<Made>> {
    let mut made = Vec::new();
    for (file, text) in footprints {
        for mut block in list::read(text).with_context(|| file.to_string())? {
            let folder = match block.name.rsplit_once('/') {
                Some((folder, name)) => {
                    let (folder, name) = (folder.to_string(), name.to_string());
                    block.name = name;
                    folder
                }
                None => String::new(),
            };
            let footprint = match block.kind.as_str() {
                "board" => board::footprint(&block),
                _ => package::Package::read(&block).map(|p| p.footprint()),
            };
            let at = block.line;
            let footprint = footprint.with_context(|| format!("{file}, line {at}"))?;
            made.push(Made::footprint(&folder, footprint));
        }
    }
    let mut symbols = BTreeMap::new();
    for block in list::read(SYMBOLS).context("symbols.txt")? {
        if block.kind != "symbol" {
            bail!("symbols.txt, line {}: only symbols go here", block.line);
        }
        let symbol = symbol::read(&block);
        let symbol = symbol.with_context(|| format!("symbols.txt, line {}", block.line))?;
        symbols.insert(block.name, symbol);
    }
    for (file, text) in parts {
        for block in list::read(text).with_context(|| file.to_string())? {
            let more = match block.kind.as_str() {
                "headers" => header::make(&block),
                "part" => part::make(&block, &symbols, &made, library),
                other => Err(anyhow::anyhow!("\"{other}\" isn't a thing to make")),
            };
            let at = block.line;
            made.extend(more.with_context(|| format!("{file}, line {at}"))?);
        }
    }
    for (i, file) in made.iter().enumerate() {
        let twice = |other: &Made| match (&other.content, &file.content) {
            // Parts know a footprint by its name, whatever its folder.
            (Content::Footprint(a), Content::Footprint(b)) => a.name == b.name,
            _ => other.path == file.path,
        };
        if made[..i].iter().any(twice) {
            bail!("{} is made twice", file.path.display());
        }
    }
    Ok(made)
}
