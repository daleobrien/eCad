//! `ecad-kicad`: routes a KiCad board's open connections with eCad's router
//! and prints the copper to add, as JSON. The KiCad plugin (`plugin/`) runs
//! it on a copy of the open board and adds what it prints; `docs/kicad-plugin.md`
//! says how to use it.
//!
//! `ecad-kicad route <board.kicad_pcb> [--seconds N]` reads the board, with
//! the rules of the `.kicad_pro` beside it, and writes nothing to disk. The
//! JSON is on stdout and is a [`route::Reply`]; an error is on stderr, with
//! exit code 1.
//!
//! `route` does the work.

mod route;

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Context, Result};

/// The app's, so routing is as quick here.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const USAGE: &str = "usage: ecad-kicad route <board.kicad_pcb> [--seconds N]";

/// How long it looks for better ways unless told otherwise, seconds.
const SECONDS: f64 = 60.0;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (board, seconds) = parse(&args)?;
    let reply = route::route_file(&board, Duration::from_secs_f64(seconds))?;
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &reply)?;
    writeln!(out)?;
    Ok(())
}

/// The board and how many seconds to route it for.
fn parse(args: &[String]) -> Result<(PathBuf, f64)> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (board, seconds) = match args[..] {
        ["route", board] => (board, SECONDS),
        ["route", board, "--seconds", n] => {
            let n: f64 = n.parse().with_context(|| format!("--seconds {n}"))?;
            (board, n)
        }
        _ => bail!("{USAGE}"),
    };
    if !(seconds > 0.0 && seconds <= 86_400.0) {
        bail!("--seconds must be over 0 and at most a day");
    }
    Ok((board.into(), seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn the_command_line_is_read() {
        let (board, seconds) = parse(&args("route a.kicad_pcb")).unwrap();
        assert_eq!((board, seconds), ("a.kicad_pcb".into(), SECONDS));
        let (_, seconds) = parse(&args("route a.kicad_pcb --seconds 5")).unwrap();
        assert_eq!(seconds, 5.0);
        for wrong in [
            "route",
            "draw a",
            "route a --seconds",
            "route a --seconds 0",
            "route a --seconds NaN",
        ] {
            assert!(parse(&args(wrong)).is_err(), "{wrong}");
        }
    }
}
