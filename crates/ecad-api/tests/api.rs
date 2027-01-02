//! The API end to end on core's fixtures: a KiCad board imported, saved and
//! opened again; its nets, connections, Design Check and Gerbers read
//! through the API and compared with core's own calls; and the refusals
//! (paths outside the roots, a stale revision, unsaved changes, bad
//! arguments).

use std::path::{Path, PathBuf};

use ecad_api::reply::*;
use ecad_api::{Api, ApiError, Command, Config, ErrorCode, Reply};
use ecad_core::{checks, document, footprints, gerber, pour};
use serde_json::{json, Value};

/// A fresh folder under the system's temporary one, with core's fixtures
/// `files` copied in.
fn folder(name: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ecad-api-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures");
    for file in files {
        let from = fixtures.join(file);
        let to = dir.join(Path::new(file).file_name().unwrap());
        std::fs::copy(&from, &to).unwrap_or_else(|e| panic!("{}: {e}", from.display()));
    }
    dir
}

fn api(root: &Path) -> Api {
    Api::new(Config {
        roots: vec![root.to_path_buf()],
        library: None,
    })
    .unwrap()
}

fn call(api: &mut Api, json: Value) -> Value {
    api.call_json(json.clone())
        .unwrap_or_else(|e| panic!("{json}: {e}"))
}

fn refused(api: &mut Api, json: Value) -> ApiError {
    match api.call_json(json.clone()) {
        Ok(reply) => panic!("{json} gave {reply}"),
        Err(error) => error,
    }
}

fn reply<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

/// The two-part KiCad board imported, saved as `board.ecad`: its root and
/// the session's id.
fn imported_board(name: &str) -> (PathBuf, Api, String) {
    let root = folder(
        name,
        &["kicad/two_parts.kicad_pcb", "kicad/two_parts.kicad_pro"],
    );
    let mut api = api(&root);
    let opened: Opened = reply(call(
        &mut api,
        json!({"command": "import_kicad_board", "path": "two_parts.kicad_pcb"}),
    ));
    assert!(opened.session.dirty);
    assert_eq!(opened.session.name, "two_parts");
    let id = opened.session.id.clone();
    let saved: SessionInfo = reply(call(
        &mut api,
        json!({"command": "save_as", "session": id, "path": "board.ecad"}),
    ));
    assert!(!saved.dirty);
    assert_eq!(saved.path.as_deref(), Some("board.ecad"));
    (root, api, id)
}

#[test]
fn a_board_reads_as_core_works_it_out() {
    let (root, mut api, id) = imported_board("read");
    let info: Info = reply(call(&mut api, json!({"command": "info", "session": id})));
    let board = info.board.expect("a board");
    assert_eq!(board.placements, 2);
    assert!(board.tracks > 0);
    assert!(board.missing_footprints.is_empty());

    let nets: NetList = reply(call(&mut api, json!({"command": "nets", "session": id})));
    let named = nets
        .nets
        .iter()
        .find(|n| n.pins >= 2)
        .expect("a net with pins");
    let net: NetInfo = reply(call(
        &mut api,
        json!({"command": "net", "session": id, "name": named.name}),
    ));
    assert_eq!(net.pins.len(), named.pins);
    assert!(net.track_width.is_some());

    // The same drawing read back from its file, through core.
    let drawing = document::load_drawing(root.join("board.ecad")).unwrap();
    let found = footprints::for_board(&drawing, None);
    let fills = pour::fill_board(&drawing, &found);
    let copper = ecad_core::BoardCopper::with_fills(&drawing, &found, Some(&fills));
    let connections = ecad_core::connections::Connections::new(&copper);
    let listed: ConnectionList = reply(call(
        &mut api,
        json!({"command": "connections", "session": id}),
    ));
    assert_eq!(listed.connections.len(), connections.list.len());
    assert_eq!(listed.unrouted, connections.routability().unrouted);

    let report = checks::run(&drawing, &found, Some(&fills));
    let check: CheckReport = reply(call(&mut api, json!({"command": "check", "session": id})));
    assert_eq!(check.errors, report.errors());
    assert_eq!(check.warnings, report.warnings());
    let keys: Vec<&str> = check.problems.iter().map(|p| p.key.as_str()).collect();
    let core_keys: Vec<&str> = report.open.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, core_keys);

    // A path opened for one call reads the same as the session.
    let by_path: CheckReport = reply(call(
        &mut api,
        json!({"command": "check", "path": "board.ecad"}),
    ));
    assert_eq!(by_path.summary, check.summary);

    let costs: Costs = reply(call(&mut api, json!({"command": "costs", "session": id})));
    assert_eq!(costs.layers, 2);
}

#[test]
fn gerbers_are_core_own() {
    let (root, mut api, id) = imported_board("gerbers");
    let drawing = document::load_drawing(root.join("board.ecad")).unwrap();
    let found = footprints::for_board(&drawing, None);
    // Named after the file it was saved as, as in the app.
    let output = gerber::manufacturing(&drawing, &found, "board").unwrap();

    let exported: Exported = reply(call(
        &mut api,
        json!({"command": "export", "session": id, "kind": "manufacturing"}),
    ));
    let files: Vec<(String, String)> = exported
        .files
        .iter()
        .map(|f| (f.name.clone(), f.text.clone().unwrap()))
        .collect();
    assert!(
        files == output.files,
        "the API's Gerbers differ from core's"
    );

    // Some of them, written into a folder.
    std::fs::create_dir_all(root.join("out")).unwrap();
    let first = output.files[0].0.clone();
    let written: Exported = reply(call(
        &mut api,
        json!({"command": "export", "session": id, "kind": "manufacturing",
               "files": [first], "to": "out"}),
    ));
    assert_eq!(written.files.len(), 1);
    assert_eq!(
        std::fs::read_to_string(root.join("out").join(&first)).unwrap(),
        output.files[0].1
    );
    let error = refused(
        &mut api,
        json!({"command": "export", "session": id, "kind": "manufacturing", "files": ["nope.gbr"]}),
    );
    assert_eq!(error.code, ErrorCode::BadArgument);

    // The other kinds.
    for kind in ["pdf", "svg", "bom", "netlist", "step"] {
        let one: Exported = reply(call(
            &mut api,
            json!({"command": "export", "session": id, "kind": kind}),
        ));
        assert_eq!(one.files.len(), 1, "{kind}");
        let file = &one.files[0];
        assert!(file.bytes > 0, "{kind}");
        assert_eq!(kind == "pdf", file.base64.is_some(), "{kind}");
    }
    let board: Exported = reply(call(
        &mut api,
        json!({"command": "export", "session": id, "kind": "kicad_board", "name": "mine"}),
    ));
    let names: Vec<&str> = board.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["mine.kicad_pcb", "mine.kicad_pro"]);
}

#[test]
fn paths_outside_the_roots_are_refused() {
    let root = folder("outside", &["drawing-v3.json"]);
    let mut api = api(&root);
    for path in ["../drawing-v3.json", "/etc/hosts"] {
        let error = refused(&mut api, json!({"command": "open", "path": path}));
        assert_eq!(error.code, ErrorCode::OutsideRoot, "{path}");
    }
    let opened: Opened = reply(call(
        &mut api,
        json!({"command": "open", "path": "drawing-v3.json"}),
    ));
    let error = refused(
        &mut api,
        json!({"command": "save_as", "session": opened.session.id, "path": "../elsewhere.ecad"}),
    );
    assert_eq!(error.code, ErrorCode::OutsideRoot);
    let error = refused(
        &mut api,
        json!({"command": "diff", "session": opened.session.id, "against": "/etc/hosts"}),
    );
    assert_eq!(error.code, ErrorCode::OutsideRoot);
}

#[test]
fn an_export_stays_in_its_folder_and_replaces_nothing_unasked() {
    let (root, mut api, id) = imported_board("export-name");
    std::fs::create_dir_all(root.join("out")).unwrap();
    let outside = root.with_extension("outside");
    let export = |more: serde_json::Value| {
        let mut args = json!({"command": "export", "session": id, "kind": "bom", "to": "out"});
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    for name in ["../up", "a/b", "a\\b", "", outside.to_str().unwrap()] {
        let error = refused(&mut api, export(json!({"name": name})));
        assert_eq!(error.code, ErrorCode::BadArgument, "{name}");
    }
    assert!(!root.join("up.csv").exists());
    assert!(!outside.with_extension("csv").exists());

    call(&mut api, export(json!({"name": "rev. 2"})));
    let file = root.join("out/rev. 2.csv");
    std::fs::write(&file, "mine").unwrap();
    let error = refused(&mut api, export(json!({"name": "rev. 2"})));
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    call(
        &mut api,
        export(json!({"name": "rev. 2", "overwrite": true})),
    );
    assert_ne!(std::fs::read_to_string(&file).unwrap(), "mine");

    // A link out of the folder isn't followed.
    #[cfg(unix)]
    {
        std::fs::write(&outside, "theirs").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("out/link.csv")).unwrap();
        let error = refused(&mut api, export(json!({"name": "link", "overwrite": true})));
        assert_eq!(error.code, ErrorCode::OutsideRoot);
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "theirs");
        std::fs::remove_file(&outside).unwrap();
    }
}

#[test]
fn a_stale_revision_and_unsaved_changes_are_conflicts() {
    let (_, mut api, id) = imported_board("conflict");
    let sessions: SessionList = reply(call(&mut api, json!({"command": "sessions"})));
    let revision = sessions.sessions[0].revision;
    let error = refused(
        &mut api,
        json!({"command": "save", "session": id, "base_revision": revision + 1}),
    );
    assert_eq!(error.code, ErrorCode::Conflict);
    call(
        &mut api,
        json!({"command": "save", "session": id, "base_revision": revision}),
    );

    let new: Opened = reply(call(&mut api, json!({"command": "new"})));
    let error = refused(
        &mut api,
        json!({"command": "save", "session": new.session.id}),
    );
    assert_eq!(error.code, ErrorCode::BadArgument);
    call(
        &mut api,
        json!({"command": "close", "session": new.session.id}),
    );

    // An import is unsaved until saved.
    let again: Opened = reply(call(
        &mut api,
        json!({"command": "import_kicad_board", "path": "two_parts.kicad_pcb"}),
    ));
    let error = refused(
        &mut api,
        json!({"command": "close", "session": again.session.id}),
    );
    assert_eq!(error.code, ErrorCode::Conflict);
    call(
        &mut api,
        json!({"command": "close", "session": again.session.id, "discard": true}),
    );
    let sessions: SessionList = reply(call(&mut api, json!({"command": "sessions"})));
    assert_eq!(sessions.sessions.len(), 1);
}

#[test]
fn bad_arguments_and_missing_things_are_named() {
    let root = folder("bad", &["drawing-v3.json"]);
    let mut api = api(&root);
    let opened: Opened = reply(call(
        &mut api,
        json!({"command": "open", "path": "drawing-v3.json"}),
    ));
    let id = opened.session.id;
    let cases = [
        (
            json!({"command": "nets", "session": id, "colour": "red"}),
            ErrorCode::BadArgument,
        ),
        (json!({"command": "nets"}), ErrorCode::BadArgument),
        (
            json!({"command": "nets", "session": id, "path": "drawing-v3.json"}),
            ErrorCode::BadArgument,
        ),
        (json!({"command": "fly"}), ErrorCode::BadArgument),
        (
            json!({"command": "nets", "session": "nope"}),
            ErrorCode::NotFound,
        ),
        (
            json!({"command": "net", "session": id, "name": "NO SUCH NET"}),
            ErrorCode::NotFound,
        ),
        (
            json!({"command": "open", "path": "missing.ecad"}),
            ErrorCode::NotFound,
        ),
        (
            json!({"command": "export", "session": id, "kind": "svg", "page": 99}),
            ErrorCode::NotFound,
        ),
        (
            json!({"command": "export", "session": id, "kind": "bom", "page": 0}),
            ErrorCode::BadArgument,
        ),
    ];
    for (json, code) in cases {
        assert_eq!(refused(&mut api, json.clone()).code, code, "{json}");
    }
}

#[test]
fn a_command_comes_from_its_name_and_arguments() {
    let command = Command::from_args("net", json!({"session": "a", "name": "GND"})).unwrap();
    assert_eq!(command.name(), "net");
    assert!(Command::from_args("sessions", Value::Null).is_ok());
    assert!(Command::from_args("nets", json!({"command": "open"})).is_err());
    assert!(Command::from_args("nets", json!([1])).is_err());

    let root = folder("names", &["drawing-v3.json"]);
    let mut api = api(&root);
    let reply = api
        .call(Command::from_args("new", Value::Null).unwrap())
        .unwrap();
    assert!(matches!(reply, Reply::New(_)));
    let listed = ecad_api::command::commands();
    assert!(listed.iter().any(|c| c.name == "import_kicad_board"));
}

#[test]
fn a_drawing_reads_back_as_its_text_form_and_diff() {
    let root = folder("text", &["drawing-v3.json"]);
    let mut api = api(&root);
    let opened: Opened = reply(call(
        &mut api,
        json!({"command": "open", "path": "drawing-v3.json"}),
    ));
    assert!(opened.session.text);
    let id = opened.session.id;
    let text: TextForm = reply(call(
        &mut api,
        json!({"command": "text_form", "session": id}),
    ));
    assert!(text.text.contains("\"format\": \"ecad.drawing\""));
    let diff: DiffReport = reply(call(
        &mut api,
        json!({"command": "diff", "session": id, "against": "drawing-v3.json"}),
    ));
    assert!(diff.parts.iter().all(|p| p.kind != ChangeKind::Removed));
    let parts: PartList = reply(call(&mut api, json!({"command": "parts", "session": id})));
    assert!(!parts.parts.is_empty());
}

#[test]
fn the_checked_in_spec_is_current() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(ecad_api::spec::SPEC_FILE);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let saved: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    assert!(
        saved == ecad_api::spec::openapi(),
        "{} is stale: run `cargo run -p ecad-server -- spec`",
        ecad_api::spec::SPEC_FILE
    );
}

#[test]
fn every_error_code_has_its_status_in_the_spec() {
    use ecad_api::ErrorCode::*;
    let spec = ecad_api::spec::openapi();
    let responses = &spec["paths"]["/v1/open"]["post"]["responses"];
    for code in [
        NotFound,
        Conflict,
        OutsideRoot,
        BadArgument,
        Failed,
        Unauthorized,
    ] {
        let status = code.http_status().to_string();
        assert!(responses.get(&status).is_some(), "{code:?}: {status}");
    }
    assert!(spec["components"]["securitySchemes"]["bearer"].is_object());
}
