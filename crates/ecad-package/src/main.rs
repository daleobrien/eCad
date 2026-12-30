//! `ecad-package`: packs a build of eCad for people to install.
//!
//! - `ecad-package linux BINARY LIBRARY OUT.tar.gz`, for `make linux`, packs
//!   the program, the starter library and what a desktop needs to show it
//!   (`linux.rs`).

mod linux;

use std::path::Path;

use anyhow::{bail, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["linux", binary, library, out] => {
            linux::pack(Path::new(binary), Path::new(library), Path::new(out))?;
            println!("Built {out}");
        }
        _ => bail!("usage: ecad-package linux BINARY LIBRARY OUT.tar.gz"),
    }
    Ok(())
}
