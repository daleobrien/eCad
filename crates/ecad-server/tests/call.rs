//! `ecad-server call` as CI runs it: the built binary, its exit codes and
//! what it writes. `check` exits 1 for a drawing with errors and 0 for one
//! with only warnings; a failed command is 1 with the error on stderr; a
//! mistake in how it was run is 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// Core's fixture drawings: `drawing-v3.json` has Design Check errors,
/// `drawing-v1.json` only warnings.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures")
}

fn call(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ecad-server"))
        .arg("call")
        .args(args)
        .arg("--root")
        .arg(fixtures())
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn check_exits_1_on_a_drawing_with_errors_and_still_prints_the_report() {
    let output = call(&["check", r#"{"path": "drawing-v3.json"}"#]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = stdout(&output);
    assert!(report["errors"].as_u64().unwrap() > 0);
    assert!(stderr(&output).contains("error"));
}

#[test]
fn check_exits_0_on_a_drawing_with_only_warnings() {
    let output = call(&["check", r#"{"path": "drawing-v1.json"}"#]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = stdout(&output);
    assert_eq!(report["errors"], 0);
    assert!(report["warnings"].as_u64().unwrap() > 0);
    assert_eq!(stderr(&output), "");
}

#[test]
fn a_failed_command_is_exit_1_with_the_error_on_stderr() {
    let output = call(&["check", r#"{"path": "no-such.ecad"}"#]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error: Value = serde_json::from_str(&stderr(&output)).unwrap();
    assert_eq!(error["code"], "not_found");

    let outside = call(&["check", r#"{"path": "/etc/hosts"}"#]);
    assert_eq!(outside.status.code(), Some(1));
    let error: Value = serde_json::from_str(&stderr(&outside)).unwrap();
    assert_eq!(error["code"], "outside_root");

    let bad = call(&["check", "{}"]);
    assert_eq!(bad.status.code(), Some(1));
    let error: Value = serde_json::from_str(&stderr(&bad)).unwrap();
    assert_eq!(error["code"], "bad_argument");
}

#[test]
fn a_command_with_no_arguments_needs_no_json() {
    let output = call(&["sessions"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output)["sessions"], serde_json::json!([]));
}

#[test]
fn a_mistake_in_usage_is_exit_2() {
    for args in [
        &[][..],
        &["nope"],
        &["check", "{not json"],
        &["check", "{}", "extra"],
        &["check", "--bogus"],
    ] {
        let output = call(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(stderr(&output).contains("usage:"), "{args:?}");
    }
}

#[test]
fn a_command_that_needs_a_session_is_a_mistake_here() {
    for name in [
        "route",
        "improve",
        "job_wait",
        "lay",
        "undo",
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
    ] {
        let output = call(&[name, r#"{"session": "a"}"#]);
        assert_eq!(output.status.code(), Some(2), "{name}");
        assert!(output.stdout.is_empty(), "{name}");
        assert!(stderr(&output).contains("no session"), "{name}");
    }
}
