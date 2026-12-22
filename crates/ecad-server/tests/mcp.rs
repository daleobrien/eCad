//! `ecad-server mcp` through its real transport: the built binary, lines in
//! on stdin and out on stdout. Covers the handshake, the tool list, a
//! drawing opened and its nets read, the errors a bad call gives, the
//! protocol's edges (parse errors, unknown methods, notifications), and
//! routing: a wait with its progress, stopped and cancelled.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

/// A fresh folder with core's KiCad fixtures `files` copied in.
fn folder(name: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ecad-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures/kicad");
    for file in files {
        std::fs::copy(fixtures.join(file), dir.join(file)).unwrap();
    }
    dir
}

/// The server on pipes.
struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start(root: &Path) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ecad-server"))
            .arg("mcp")
            .arg("--root")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
    }

    /// The next line the server wrote, which must be JSON.
    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("stdout line {line:?}: {e}"))
    }

    /// A request sent, its reply still to read: its id.
    fn send(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.send_raw(&message.to_string());
        id
    }

    /// A tool call sent, its reply still to read: its id.
    fn send_tool(&mut self, name: &str, arguments: Value) -> u64 {
        self.send("tools/call", json!({"name": name, "arguments": arguments}))
    }

    /// A request and its reply.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        let reply = self.read();
        assert_eq!(reply["id"], id, "{reply}");
        assert_eq!(reply["jsonrpc"], "2.0");
        reply
    }

    fn notify(&mut self, method: &str) {
        let message = json!({"jsonrpc": "2.0", "method": method});
        self.send_raw(&message.to_string());
    }

    fn handshake(&mut self) -> Value {
        let reply = self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"}
            }),
        );
        self.notify("notifications/initialized");
        reply
    }

    /// A tool call's result (not an error reply).
    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        let reply = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].clone()
    }

    /// A tool call that must succeed, its JSON.
    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        let result = self.tool(name, arguments);
        assert_eq!(result["isError"], false, "{name}: {result}");
        body(&result)
    }

    /// Close stdin, as a client does to stop it, and wait for the exit.
    fn finish(mut self) -> std::process::ExitStatus {
        drop(self.stdin.take());
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut self.stdout, &mut rest).unwrap();
        assert_eq!(rest, "", "output nobody asked for");
        self.child.wait().unwrap()
    }
}

/// A tool result's text, as JSON.
fn body(result: &Value) -> Value {
    let text = result["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// The two-part board, imported and saved as `board.ecad`: the client and
/// the root.
fn with_board(name: &str) -> (Client, PathBuf) {
    let root = folder(name, &["two_parts.kicad_pcb", "two_parts.kicad_pro"]);
    let mut client = Client::start(&root);
    client.handshake();
    let opened = client.ok("import_kicad_board", json!({"path": "two_parts.kicad_pcb"}));
    let id = opened["session"]["id"].as_str().unwrap().to_string();
    client.ok("save_as", json!({"session": id, "path": "board.ecad"}));
    client.ok("close", json!({"session": id}));
    (client, root)
}

#[test]
fn the_handshake_answers_with_the_clients_revision_when_it_is_known() {
    let root = folder("hello", &[]);
    let mut client = Client::start(&root);
    let reply = client.handshake();
    let result = &reply["result"];
    assert_eq!(result["protocolVersion"], "2025-11-25");
    assert!(result["capabilities"]["tools"].is_object());
    assert_eq!(result["serverInfo"]["name"], "ecad-server");

    let older = client.request("initialize", json!({"protocolVersion": "2024-11-05"}));
    assert_eq!(older["result"]["protocolVersion"], "2024-11-05");
    // One it doesn't know: the newest it does, for the client to take or leave.
    let future = client.request("initialize", json!({"protocolVersion": "2099-01-01"}));
    assert_eq!(future["result"]["protocolVersion"], "2025-11-25");
    let missing = client.request("initialize", json!({}));
    assert_eq!(missing["error"]["code"], -32602);

    assert_eq!(client.request("ping", Value::Null)["result"], json!({}));
    assert!(client.finish().success());
}

#[test]
fn every_command_is_a_tool_with_a_schema_of_its_own() {
    let root = folder("list", &[]);
    let mut client = Client::start(&root);
    // No handshake first: a server doesn't insist.
    let reply = client.request("tools/list", json!({}));
    let tools = reply["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for wanted in ["open", "nets", "check", "export", "import_kicad_board"] {
        assert!(names.contains(&wanted), "{names:?}");
    }
    // Every command, and `read_written`.
    assert_eq!(names.len(), 42);
    let open = tools.iter().find(|t| t["name"] == "open").unwrap();
    assert!(open["description"]
        .as_str()
        .unwrap()
        .starts_with("Open a drawing"));
    assert_eq!(open["inputSchema"]["type"], "object");
    assert_eq!(open["inputSchema"]["required"], json!(["path"]));
    let export = tools.iter().find(|t| t["name"] == "export").unwrap();
    assert!(export["inputSchema"]["$defs"]["ExportKind"].is_object());
    assert!(client.finish().success());
}

#[test]
fn a_drawing_is_opened_and_its_nets_read() {
    let (mut client, _root) = with_board("nets");
    let opened = client.ok("open", json!({"path": "board.ecad"}));
    let id = opened["session"]["id"].as_str().unwrap();
    assert_eq!(opened["session"]["name"], "board");

    let nets = client.ok("nets", json!({"session": id}));
    let rows = nets["nets"].as_array().unwrap();
    let named = rows.iter().find(|n| n["pins"].as_u64() >= Some(2)).unwrap();
    let net = client.ok("net", json!({"session": id, "name": named["name"]}));
    assert_eq!(net["pins"].as_array().unwrap().len() as u64, named["pins"]);

    // By path, with no session.
    let by_path = client.ok("nets", json!({"path": "board.ecad"}));
    assert_eq!(by_path["nets"].as_array().unwrap().len(), rows.len());
    assert!(client.finish().success());
}

#[test]
fn a_failed_call_is_a_result_the_model_can_read() {
    let (mut client, _root) = with_board("errors");
    // A missing argument, an unknown one, and arguments that aren't an object.
    for arguments in [json!({}), json!({"path": "a", "mode": 1}), json!([1])] {
        let result = client.tool("open", arguments);
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(body(&result)["code"], "bad_argument");
        assert!(!body(&result)["message"].as_str().unwrap().is_empty());
    }
    let outside = client.tool("open", json!({"path": "/etc/hosts"}));
    assert_eq!(outside["isError"], true);
    assert_eq!(body(&outside)["code"], "outside_root");
    let missing = client.tool("nets", json!({"session": "nope"}));
    assert_eq!(body(&missing)["code"], "not_found");
    // The server carries on.
    assert_eq!(client.ok("sessions", json!({}))["sessions"], json!([]));
    assert!(client.finish().success());
}

#[test]
fn a_call_that_isnt_a_call_is_a_protocol_error() {
    let root = folder("protocol", &[]);
    let mut client = Client::start(&root);
    let unknown = client.request("tools/call", json!({"name": "launch_missiles"}));
    assert_eq!(unknown["error"]["code"], -32602);
    assert!(unknown["error"]["message"]
        .as_str()
        .unwrap()
        .contains("launch_missiles"));
    let nameless = client.request("tools/call", json!({"arguments": {}}));
    assert_eq!(nameless["error"]["code"], -32602);
    let method = client.request("resources/list", json!({}));
    assert_eq!(method["error"]["code"], -32601);
    assert!(client.finish().success());
}

#[test]
fn bad_lines_get_the_json_rpc_errors_and_notifications_get_nothing() {
    let root = folder("lines", &[]);
    let mut client = Client::start(&root);

    client.send_raw("{ not json");
    let reply = client.read();
    assert_eq!(reply["error"]["code"], -32700);
    assert_eq!(reply["id"], Value::Null);

    client.send_raw("[1, 2]");
    assert_eq!(client.read()["error"]["code"], -32600);
    client.send_raw(r#"{"jsonrpc":"2.0","id":"x","result":{}}"#);
    client.send_raw(r#"{"jsonrpc":"1.0","id":"y","method":"ping"}"#);
    let reply = client.read();
    assert_eq!(reply["error"]["code"], -32600);
    assert_eq!(reply["id"], "y");

    // Notifications, known or not, and blank lines, are never answered: the
    // next line out is the ping's.
    client.notify("notifications/initialized");
    client.notify("notifications/cancelled");
    client.notify("no/such/notification");
    client.send_raw("");
    client.send_raw(r#"{"jsonrpc":"2.0","id":"p","method":"ping"}"#);
    let reply = client.read();
    assert_eq!(reply["id"], "p");
    assert_eq!(reply["result"], json!({}));
    assert!(client.finish().success());
}

#[test]
fn a_part_is_moved_seen_moved_and_put_back() {
    let (mut client, _root) = with_board("edit");
    let opened = client.ok("open", json!({"path": "board.ecad"}));
    let id = opened["session"]["id"].as_str().unwrap();
    let revision = opened["session"]["revision"].as_u64().unwrap();
    let place = |client: &mut Client| {
        let parts = client.ok("parts", json!({"session": id}));
        let part = &parts["parts"][0];
        (part["id"].clone(), part["placement"]["at"].clone())
    };
    let (part, at) = place(&mut client);
    let to = json!([at[0].as_f64().unwrap() + 1.0, at[1]]);
    let args = json!({
        "session": id,
        "parts": [{"part": part, "to": to}],
        "base_revision": revision,
    });
    let moved = client.ok("move_part", args.clone());
    assert_eq!(moved["changed"], true);
    assert_eq!(moved["session"]["revision"], revision + 1);
    assert_eq!(place(&mut client).1, to);

    // The same call again is of a drawing that's gone.
    let stale = client.tool("move_part", args);
    assert_eq!(stale["isError"], true);
    assert_eq!(body(&stale)["code"], "conflict");
    client.ok("undo", json!({"session": id}));
    assert_eq!(place(&mut client).1, at);
    assert!(client.finish().success());
}

#[test]
fn an_export_to_a_folder_is_written_there() {
    let root = folder("export", &["bga.kicad_pcb"]);
    let mut client = Client::start(&root);
    client.handshake();
    let opened = client.ok("import_kicad_board", json!({"path": "bga.kicad_pcb"}));
    let id = opened["session"]["id"].as_str().unwrap();

    // Small, so it comes inline (a large one goes under the root: call.rs's tests).
    let bom = client.ok("export", json!({"session": id, "kind": "bom"}));
    assert!(bom["files"][0]["text"].is_string());
    assert!(bom["files"][0]["written"].is_null());

    std::fs::create_dir(root.join("out")).unwrap();
    let there = client.ok(
        "export",
        json!({"session": id, "kind": "manufacturing", "to": "out"}),
    );
    let first = there["files"][0]["written"].as_str().unwrap();
    assert!(first.starts_with("out/"), "{first}");
    assert!(root.join(first).is_file());
    assert!(client.finish().success());
}

#[test]
fn a_reply_too_big_to_send_is_written_and_read_in_pieces() {
    let root = folder("large", &["ladder.kicad_pcb"]);
    let mut client = Client::start(&root);
    client.handshake();
    let opened = client.ok("import_kicad_board", json!({"path": "ladder.kicad_pcb"}));
    let id = opened["session"]["id"].as_str().unwrap();
    let sent = client.tool("text_form", json!({"session": id}));
    assert!(sent["content"][0]["text"].as_str().unwrap().len() < 1000);
    let written = body(&sent)["written"].as_str().unwrap().to_string();
    let whole = std::fs::read_to_string(root.join(&written)).unwrap();

    let (mut text, mut from) = (String::new(), json!(0));
    while !from.is_null() {
        let args = json!({"written": written, "from": from});
        let piece = client.ok("read_written", args);
        text.push_str(piece["text"].as_str().unwrap());
        from = piece["next"].clone();
    }
    assert_eq!(text, whole);
    assert!(serde_json::from_str::<Value>(&text).is_ok());
    let outside = client.tool("read_written", json!({"written": "ladder.kicad_pcb"}));
    assert_eq!(outside["isError"], true);
    assert_eq!(body(&outside)["code"], "outside_root");
    assert!(client.finish().success());
}

#[test]
fn the_roots_and_library_are_taken_and_a_stray_argument_refused() {
    let root = folder("flags", &[]);
    let output = Command::new(env!("CARGO_BIN_EXE_ecad-server"))
        .args(["mcp", "--bogus"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--bogus"));

    let missing = Command::new(env!("CARGO_BIN_EXE_ecad-server"))
        .args(["mcp", "--root"])
        .arg(root.join("not-there"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
}

/// KiCad fixture `file` imported, and routing started on all of it: the
/// client, the session's id and the job's.
fn routing(name: &str, file: &str) -> (Client, String, String) {
    let root = folder(name, &[file]);
    let mut client = Client::start(&root);
    client.handshake();
    let opened = client.ok("import_kicad_board", json!({"path": file}));
    let session = opened["session"]["id"].as_str().unwrap().to_string();
    let job = client.ok("route", json!({"session": session}));
    assert_eq!(job["state"], "running");
    let job = job["job"].as_str().unwrap().to_string();
    (client, session, job)
}

#[test]
fn a_wait_sends_its_progress_then_the_way_is_laid_and_undone() {
    let (mut client, session, job) = routing("wait", "crossed.kicad_pcb");
    let id = client.send(
        "tools/call",
        json!({"name": "job_wait", "arguments": {"job": job, "timeout_s": 600},
               "_meta": {"progressToken": "route-1"}}),
    );
    let mut last = -1;
    let reply = loop {
        let message = client.read();
        if message.get("id").is_some() {
            break message;
        }
        assert_eq!(message["method"], "notifications/progress");
        assert_eq!(message["params"]["progressToken"], "route-1");
        assert_eq!(message["params"]["total"], 100);
        let progress = message["params"]["progress"].as_i64().unwrap();
        assert!(progress > last, "{progress} after {last}");
        last = progress;
    };
    assert_eq!(last, 100);
    assert_eq!(reply["id"], id);
    let done = body(&reply["result"]);
    assert_eq!(done["state"], "done");

    let list = client.ok("candidates", json!({"job": job}));
    assert_eq!(
        list["ways"].as_array().unwrap().len() as u64,
        done["ways"].as_u64().unwrap()
    );
    let laid = client.ok("lay", json!({"job": job}));
    assert_eq!(laid["laid"], 2);
    let left = client.ok("connections", json!({"session": session}));
    assert_eq!(left["unrouted"], 0);
    let undone = client.ok("undo", json!({"session": session}));
    assert_eq!((&undone["undo"], &undone["redo"]), (&json!(0), &json!(1)));
    let again = client.tool("lay", json!({"job": job}));
    assert_eq!(body(&again)["code"], "conflict");
    assert!(client.finish().success());
}

#[test]
fn a_wait_leaves_the_server_answering_and_ends_with_the_job() {
    let (mut client, _, job) = routing("stop", "ladder.kicad_pcb");
    let wait = client.send_tool("job_wait", json!({"job": job, "timeout_s": 120}));
    let ping = client.send("ping", Value::Null);
    let stop = client.send_tool("job_stop", json!({"job": job}));
    let replies: Vec<Value> = (0..3).map(|_| client.read()).collect();
    let place = |id: u64| replies.iter().position(|r| r["id"] == id).unwrap();
    assert!(place(ping) < place(wait), "{replies:?}");
    for id in [wait, stop] {
        let status = body(&replies[place(id)]["result"]);
        assert_eq!(status["state"], "stopped", "{status}");
    }
    assert!(client.finish().success());
}

#[test]
fn a_cancelled_wait_gets_no_reply_and_the_job_goes_on() {
    let (mut client, _, job) = routing("cancel", "ladder.kicad_pcb");
    let wait = client.send_tool("job_wait", json!({"job": job, "timeout_s": 120}));
    let cancel = json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
                        "params": {"requestId": wait}});
    client.send_raw(&cancel.to_string());
    let status = client.ok("job_status", json!({"job": job}));
    assert_eq!(status["state"], "running");
    let stopped = client.ok("job_stop", json!({"job": job}));
    assert_eq!(stopped["state"], "stopped");
    client.request("ping", Value::Null);
    // `finish` sees that nothing more was written.
    assert!(client.finish().success());
}

#[test]
fn a_wait_that_cant_start_is_refused_like_any_call() {
    let (mut client, _, job) = routing("refused", "crossed.kicad_pcb");
    let unknown = client.tool("job_wait", json!({"job": "nope"}));
    assert_eq!(body(&unknown)["code"], "not_found");
    for args in [json!({}), json!({"job": job, "timeout_s": 601})] {
        let refused = client.tool("job_wait", args);
        assert_eq!(refused["isError"], true);
        assert_eq!(body(&refused)["code"], "bad_argument");
    }
    assert!(client.finish().success());
}

/// The client can go while a wait is on: the server ends, and doesn't sit
/// the wait out.
#[test]
fn the_server_ends_with_its_input_whatever_is_waiting() {
    let (mut client, _, job) = routing("gone", "ladder.kicad_pcb");
    client.send_tool("job_wait", json!({"job": job, "timeout_s": 600}));
    assert!(client.finish().success());
}
