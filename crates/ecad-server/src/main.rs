//! `ecad-server`: eCad's commands with no window ([`ecad_api`]). The
//! subcommands: `spec` writes the OpenAPI document
//! (`docs/api/openapi.json`); `mcp` serves the commands as MCP tools over
//! stdio (`mcp/`, with `options.rs` for `--root` and `--library`); `http`
//! and `call` follow (A4 of `docs/server_plan.md`).

mod mcp;
mod options;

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
        Some("mcp") => mcp::run(&args[1..]),
        _ => bail!(
            "usage: ecad-server spec [file]  (default {})\n       \
             ecad-server mcp [--root DIR]... [--library DIR]",
            ecad_api::spec::SPEC_FILE
        ),
    }
}
