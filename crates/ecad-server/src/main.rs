//! `ecad-server`: eCad's commands with no window ([`ecad_api`]). The
//! subcommands: `spec` writes the OpenAPI document
//! (`docs/api/openapi.json`); `mcp` serves the commands as MCP tools over
//! stdio (`mcp/`, with `options.rs` for `--root` and `--library`); `http`
//! serves them as HTTP/JSON and the OpenAPI document (`http/`); `call` runs
//! one (`cli.rs`). `run.rs` runs a command by name for all three.

mod cli;
mod http;
mod mcp;
mod options;
mod run;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Result};

/// The app's: quicker than the system's at what routing asks of it.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> Result<ExitCode> {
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
            Ok(ExitCode::SUCCESS)
        }
        Some("mcp") => mcp::run(&args[1..]).map(|()| ExitCode::SUCCESS),
        Some("http") => http::run(&args[1..]).map(|()| ExitCode::SUCCESS),
        Some("call") => Ok(cli::run(&args[1..])),
        _ => bail!(
            "usage: ecad-server spec [file]  (default {})\n       \
             ecad-server mcp [--root DIR]... [--library DIR]\n       \
             ecad-server http [--addr 127.0.0.1:7878] [--token T] [--root DIR]... [--library DIR]\n       \
             ecad-server call <command> [json] [--root DIR]... [--library DIR]",
            ecad_api::spec::SPEC_FILE
        ),
    }
}
