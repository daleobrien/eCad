//! `ecad-server call <command> [json] [--root DIR]... [--library DIR]`: one
//! command on a fresh [`Api`], its reply as JSON on stdout. For CI:
//! `ecad-server call check '{"path": "board.ecad"}'`.
//!
//! Exit codes: 0 done; 1 the command failed (the [`ecad_api::ApiError`] as
//! JSON on stderr), or `check` found problems of error severity (the
//! report is still on stdout; warnings alone are 0); 2 a mistake in how
//! `call` was run, routing and undo among them: they need a session, and
//! each `call` is a process of its own.

use std::io::Write;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use ecad_api::command::commands;
use ecad_api::{Api, ApiResult, Reply};
use serde_json::Value;

use crate::options::Options;
use crate::run;

const USAGE: &str = "usage: ecad-server call <command> [json] [--root DIR]... [--library DIR]";

/// Commands about a routing job or a session's changes. A fresh process has
/// neither, so `call` can't run them.
const NEEDS_SESSION: &[&str] = &[
    "route",
    "improve",
    "job_status",
    "job_wait",
    "job_stop",
    "job_resume",
    "candidates",
    "lay",
    "move_part",
    "rotate_part",
    "flip_part",
    "set_field",
    "set_net_property",
    "delete",
    "set_outline",
    "add_cutout",
    "set_cutout",
    "import_outline",
    "add_track",
    "remove_copper",
    "swap_pins",
    "annotate",
    "apply_fix",
    "undo",
    "redo",
    "history",
];

/// What `call` was asked: the command, its arguments, the options.
struct Request {
    options: Options,
    name: String,
    args: Value,
}

/// Run `call` on its arguments (after the word `call`).
pub fn run(args: &[String]) -> ExitCode {
    match request(args) {
        Ok(request) => carry_out(request),
        Err(e) => {
            eprintln!("ecad-server call: {e:#}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn request(args: &[String]) -> Result<Request> {
    let (options, rest) = Options::take(args)?;
    if let Some(flag) = rest.iter().find(|a| a.starts_with("--")) {
        bail!("unknown option {flag}");
    }
    let mut rest = rest.into_iter();
    let Some(name) = rest.next() else {
        bail!("no command given");
    };
    if !commands().iter().any(|c| c.name == name) {
        let names: Vec<&str> = commands().iter().map(|c| c.name).collect();
        bail!("no command {name}; the commands are {}", names.join(", "));
    }
    if NEEDS_SESSION.contains(&name.as_str()) {
        bail!(
            "`call` runs one command in a process of its own, so there's no session \
             for {name}: use `mcp` or `http`"
        );
    }
    let args = match rest.next() {
        Some(json) => serde_json::from_str(&json).context("the arguments aren't JSON")?,
        None => Value::Null,
    };
    if let Some(extra) = rest.next() {
        bail!("unexpected argument {extra}");
    }
    Ok(Request {
        options,
        name,
        args,
    })
}

fn carry_out(request: Request) -> ExitCode {
    let mut api = match Api::new(request.options.config()) {
        Ok(api) => api,
        Err(e) => {
            eprintln!("ecad-server call: {e:#}");
            return ExitCode::from(2);
        }
    };
    let result = run::execute(&mut api, &request.name, request.args);
    let (code, out, err) = outcome(result);
    if let Some(text) = out {
        let _ = writeln!(std::io::stdout(), "{text}");
    }
    if let Some(text) = err {
        eprintln!("{text}");
    }
    ExitCode::from(code)
}

/// The exit code, and what goes to stdout and to stderr, for a result.
fn outcome(result: ApiResult<Reply>) -> (u8, Option<String>, Option<String>) {
    let reply = match result {
        Ok(reply) => reply,
        Err(error) => {
            let text = serde_json::to_string(&error).unwrap_or_else(|_| error.to_string());
            return (1, None, Some(text));
        }
    };
    let errors = match &reply {
        Reply::Check(report) => report.errors,
        _ => 0,
    };
    match run::to_json(reply) {
        Ok(value) => {
            let text = serde_json::to_string_pretty(&value).unwrap_or_default();
            if errors == 0 {
                return (0, Some(text), None);
            }
            let note = format!("ecad-server call: check found {errors} error(s)");
            (1, Some(text), Some(note))
        }
        Err(error) => (1, None, Some(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_api::ApiError;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_command_and_its_json_are_taken() {
        let r = request(&args(&["--root", "a", "check", r#"{"path":"b"}"#])).unwrap();
        assert_eq!(r.name, "check");
        assert_eq!(r.args["path"], "b");
        assert_eq!(r.options.roots.len(), 1);
        let none = request(&args(&["sessions"])).unwrap();
        assert!(none.args.is_null());
    }

    #[test]
    fn a_mistake_in_usage_is_refused() {
        for bad in [
            &[][..],
            &["nope"],
            &["check", "{not json"],
            &["check", "{}", "more"],
            &["check", "--verbose"],
            &["check", "--root"],
            &["route", r#"{"session":"a"}"#],
            &["undo", r#"{"session":"a"}"#],
        ] {
            assert!(request(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_commands_refused_are_real_ones() {
        for name in NEEDS_SESSION {
            assert!(commands().iter().any(|c| c.name == *name), "{name}");
        }
    }

    #[test]
    fn an_api_error_is_exit_one_with_the_error_on_stderr() {
        let (code, out, err) = outcome(Err(ApiError::not_found("no session x")));
        assert_eq!(code, 1);
        assert!(out.is_none());
        let json: Value = serde_json::from_str(&err.unwrap()).unwrap();
        assert_eq!(json["code"], "not_found");
    }
}
