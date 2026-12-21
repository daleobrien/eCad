//! `ecad-server`: eCad's commands with no window ([`ecad_api`]). For now
//! one subcommand, `spec`, which writes the OpenAPI document
//! (`docs/api/openapi.json`); `mcp`, `http` and `call` follow (A3, A4 of
//! `docs/server_plan.md`).

use std::path::PathBuf;

use anyhow::{bail, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("spec") => {
            let to = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(ecad_api::spec::SPEC_FILE));
            let text = ecad_api::spec::to_sorted_text(&ecad_api::spec::openapi());
            if let Some(folder) = to.parent().filter(|f| !f.as_os_str().is_empty()) {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&to, text)?;
            println!("wrote {}", to.display());
            Ok(())
        }
        _ => bail!(
            "usage: ecad-server spec [file]  (default {})",
            ecad_api::spec::SPEC_FILE
        ),
    }
}
