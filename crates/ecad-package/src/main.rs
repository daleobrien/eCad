//! `ecad-package`: packs a build of eCad for people to install, or to open in
//! a browser.
//!
//! - `ecad-package linux BINARY LIBRARY OUT.tar.gz`, for `make linux`, packs
//!   the program, the starter library and what a desktop needs to show it
//!   (`linux.rs`).
//! - `ecad-package library LIBRARY OUT`, for `make web`, packs the starter
//!   library into one file (`library.rs`).
//! - `ecad-package site BUILD SITE`, for `make site`, makes the website from
//!   the web build, its files named after their contents (`site.rs`).

mod library;
mod linux;
mod site;

use std::path::Path;

use anyhow::{bail, Result};

const USAGE: &str = "usage: ecad-package linux BINARY LIBRARY OUT.tar.gz | \
    library LIBRARY OUT | site BUILD SITE";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["linux", binary, library, out] => {
            linux::pack(Path::new(binary), Path::new(library), Path::new(out))?;
            println!("Built {out}");
        }
        ["library", library, out] => library::pack(Path::new(library), Path::new(out))?,
        ["site", build, site] => site::make(Path::new(build), Path::new(site))?,
        _ => bail!(USAGE),
    }
    Ok(())
}
