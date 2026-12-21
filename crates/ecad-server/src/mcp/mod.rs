//! `ecad-server mcp`: the commands as MCP tools over stdio. Plain JSON-RPC,
//! a message a line, on std threads (no rmcp, no tokio). Only protocol
//! messages go to stdout; anything for a person goes to stderr.
//!
//! - `rpc`: telling lines apart and building replies; `writer`: the shared
//!   line writer; `tools`: the tool list from the commands; `call`: running
//!   one; `large`: replies too big to send; `waits`: `job_wait`, on threads of its own; `server`: the methods.

mod call;
mod large;
mod rpc;
mod server;
mod tools;
mod waits;
mod writer;

use std::io::{self, BufRead};

use anyhow::{bail, Result};

use crate::options::Options;
use server::Server;
use writer::Writer;

/// `ecad-server mcp [--root DIR]... [--library DIR]`, on stdin and stdout.
pub fn run(args: &[String]) -> Result<()> {
    let (options, rest) = Options::take(args)?;
    if let Some(extra) = rest.first() {
        bail!("mcp: unexpected argument {extra}");
    }
    eprintln!(
        "ecad-server mcp: ready (folder {})",
        options.first_root()?.display()
    );
    serve(&options, io::stdin().lock(), Writer::new(io::stdout()))
}

/// Answer every line of `input` until it ends, which is the client closing
/// the pipe. Waits still going are left unanswered, and routing jobs stop
/// with their sessions.
pub fn serve(options: &Options, input: impl BufRead, output: Writer) -> Result<()> {
    let mut server = Server::new(options, output)?;
    for line in input.split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        let line = line.trim();
        if !line.is_empty() {
            server.handle_line(line)?;
        }
    }
    server.input_ended();
    Ok(())
}
