//! `ecad-library`: makes the starter library's parts and footprints from the
//! lists in `crates/ecad-library/lists` (`docs/library.md`).
//!
//! - `ecad-library build` writes what the lists make into `Library/`,
//!   leaving a file alone when it already holds the same.
//! - `ecad-library check` changes nothing, and fails when a file differs
//!   from its list. `cargo test` checks the same.
//!
//! The lists: chips and headers from `parts.txt` and `packages.txt`; boards and
//! modules from `boards.txt` and `board_packages.txt`; everything else (sockets,
//! parts on legs, sensors) from `everyday.txt` and `everyday_packages.txt`.

use anyhow::{bail, Result};
use ecad_library::{library_folder, make, State};

fn main() -> Result<()> {
    let command = std::env::args().nth(1).unwrap_or_default();
    let build = match command.as_str() {
        "build" => true,
        "check" => false,
        _ => bail!("usage: ecad-library build | check"),
    };
    let library = library_folder();
    let files = make(&library)?;
    let mut behind = 0;
    for file in &files {
        let state = file.state(&library);
        if state == State::Same {
            continue;
        }
        behind += 1;
        if build {
            file.save(&library)?;
        }
        let did = match (state, build) {
            (State::Missing, true) => "added",
            (State::Missing, false) => "missing",
            (_, true) => "changed",
            (_, false) => "differs",
        };
        println!("{did}: {}", file.path.display());
    }
    println!(
        "{} files from the lists, {behind} not as listed",
        files.len()
    );
    if behind > 0 && !build {
        bail!("run `cargo run -p ecad-library -- build`");
    }
    Ok(())
}
