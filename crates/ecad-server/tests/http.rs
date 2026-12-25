//! `ecad-server http` through its real transport: the built binary on a
//! random port, spoken to over a plain `TcpStream` (one request a
//! connection). The same calls as `mcp.rs`, routing among them, then what
//! the HTTP side adds: statuses and error bodies, the token, and the
//! browser-safety refusals.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};

use serde_json::{json, Value};

/// A fresh folder with core's KiCad fixtures `files` copied in.
fn folder(name: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ecad-http-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ecad-core/tests/fixtures/kicad");
    for file in files {
        std::fs::copy(fixtures.join(file), dir.join(file)).unwrap();
    }
    dir
}

/// What came back: status, headers (names lower case), body.
struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(n, _)| n == name);
        found.map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{}: {e}", self.body))
    }
}

/// A request to build: headers are given whole, so a test can leave one out.
struct Request {
    method: &'static str,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// The `Content-Length` to claim, if not the body's own.
    claim: Option<usize>,
}

impl Request {
    fn new(method: &'static str, path: &str) -> Request {
        Request {
            method,
            path: path.to_string(),
            headers: Vec::new(),
            body: Vec::new(),
            claim: None,
        }
    }

    fn header(mut self, name: &str, value: &str) -> Request {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    fn body(mut self, body: &[u8]) -> Request {
        self.body = body.to_vec();
        self
    }
}

/// The server on a random port.
struct Server {
    child: Child,
    port: u16,
    token: Option<String>,
    /// Kept open so the server's stderr never fills a closed pipe.
    _stderr: BufReader<ChildStderr>,
}

impl Server {
    fn start(root: &Path, token: Option<&str>) -> Server {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ecad-server"));
        command
            .args(["http", "--addr", "127.0.0.1:0", "--root"])
            .arg(root);
        if let Some(token) = token {
            command.args(["--token", token]);
        }
        let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
        let mut stderr = BufReader::new(child.stderr.take().unwrap());
        let mut line = String::new();
        stderr.read_line(&mut line).unwrap();
        let address = line
            .split("http://")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .unwrap_or_else(|| panic!("no address in {line:?}"));
        let port = address.rsplit(':').next().unwrap().parse().unwrap();
        Server {
            child,
            port,
            token: token.map(str::to_string),
            _stderr: stderr,
        }
    }

    /// Send `request` as it is, with `Host` and `Connection: close` added
    /// unless it has its own `Host`.
    fn send(&self, request: Request) -> Response {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let mut head = format!("{} {} HTTP/1.1\r\n", request.method, request.path);
        if !request
            .headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("host"))
        {
            head.push_str(&format!("Host: 127.0.0.1:{}\r\n", self.port));
        }
        head.push_str("Connection: close\r\n");
        for (name, value) in &request.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        let length = request.claim.unwrap_or(request.body.len());
        head.push_str(&format!("Content-Length: {length}\r\n\r\n"));
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&request.body).unwrap();
        read_response(&mut stream)
    }

    /// A command, with the token and content type a client sends.
    fn post(&self, command: &str, args: Value) -> Response {
        let mut request = Request::new("POST", &format!("/v1/{command}"))
            .header("Content-Type", "application/json")
            .body(args.to_string().as_bytes());
        if let Some(token) = &self.token {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        self.send(request)
    }

    /// A command that must succeed, its JSON.
    fn ok(&self, command: &str, args: Value) -> Value {
        let response = self.post(command, args);
        assert_eq!(response.status, 200, "{command}: {}", response.body);
        response.json()
    }

    /// A command that must fail with `status` and `code`.
    fn refused(&self, command: &str, args: Value, status: u16, code: &str) {
        let response = self.post(command, args);
        assert_eq!(response.status, status, "{command}: {}", response.body);
        let error = response.json();
        assert_eq!(error["code"], code, "{}", response.body);
        assert!(!error["message"].as_str().unwrap().is_empty());
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One response: the head, then the `Content-Length` bytes of body. (The
/// server may leave the connection open, as when a body it refused was
/// never sent.)
fn read_response(stream: &mut TcpStream) -> Response {
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(20)))
        .unwrap();
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&raw).to_ascii_lowercase();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let wanted = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .map_or(0, |v| v.trim().parse::<usize>().unwrap());
            if body.len() >= wanted {
                break;
            }
        }
        let n = match stream.read(&mut chunk) {
            // A signal, not the server: x86 Linux on a Mac gets them.
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            read => read.expect("a response in time"),
        };
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
    }
    parse(&raw)
}

fn parse(raw: &[u8]) -> Response {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("{text:?}"));
    let mut lines = head.lines();
    let status = lines.next().unwrap().split_whitespace().nth(1).unwrap();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Response {
        status: status.parse().unwrap(),
        headers,
        body: body.to_string(),
    }
}

/// The two-part board, imported and saved as `board.ecad`: the server and
/// its root.
fn with_board(name: &str, token: Option<&str>) -> (Server, PathBuf) {
    let root = folder(name, &["two_parts.kicad_pcb", "two_parts.kicad_pro"]);
    let server = Server::start(&root, token);
    let opened = server.ok("import_kicad_board", json!({"path": "two_parts.kicad_pcb"}));
    let id = opened["session"]["id"].as_str().unwrap().to_string();
    server.ok("save_as", json!({"session": id, "path": "board.ecad"}));
    server.ok("close", json!({"session": id}));
    (server, root)
}

#[test]
fn a_drawing_is_opened_and_its_nets_read() {
    let (server, _root) = with_board("nets", None);
    let opened = server.ok("open", json!({"path": "board.ecad"}));
    let id = opened["session"]["id"].as_str().unwrap();
    assert_eq!(opened["session"]["name"], "board");

    let nets = server.ok("nets", json!({"session": id}));
    let rows = nets["nets"].as_array().unwrap();
    let named = rows.iter().find(|n| n["pins"].as_u64() >= Some(2)).unwrap();
    let net = server.ok("net", json!({"session": id, "name": named["name"]}));
    assert_eq!(net["pins"].as_array().unwrap().len() as u64, named["pins"]);

    // By path, with no session; and a command with no arguments, no body.
    let by_path = server.ok("nets", json!({"path": "board.ecad"}));
    assert_eq!(by_path["nets"].as_array().unwrap().len(), rows.len());
    let empty = server
        .send(Request::new("POST", "/v1/sessions").header("Content-Type", "application/json"));
    assert_eq!(empty.status, 200);
    assert_eq!(empty.json()["sessions"].as_array().unwrap().len(), 1);
}

#[test]
fn a_failed_command_is_its_status_and_an_error_body() {
    let (server, root) = with_board("errors", None);
    // A missing argument, an unknown one, and arguments that aren't an object.
    for args in [json!({}), json!({"path": "a", "mode": 1}), json!([1])] {
        server.refused("open", args, 400, "bad_argument");
    }
    server.refused("open", json!({"path": "/etc/hosts"}), 403, "outside_root");
    server.refused("nets", json!({"session": "nope"}), 404, "not_found");
    server.refused("check", json!({"path": "missing.ecad"}), 404, "not_found");
    // A file that isn't a drawing is the work failing.
    std::fs::write(root.join("garbage.ecad"), "not a drawing").unwrap();
    server.refused("check", json!({"path": "garbage.ecad"}), 500, "failed");
    let opened = server.ok("open", json!({"path": "board.ecad"}));
    let id = opened["session"]["id"].as_str().unwrap();
    server.refused(
        "save",
        json!({"session": id, "base_revision": 99}),
        409,
        "conflict",
    );
    // The server carries on.
    assert_eq!(
        server.ok("sessions", json!({}))["sessions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_part_is_moved_seen_moved_and_put_back() {
    let (server, _root) = with_board("edit", None);
    let opened = server.ok("open", json!({"path": "board.ecad"}));
    let id = opened["session"]["id"].as_str().unwrap();
    let revision = opened["session"]["revision"].as_u64().unwrap();
    let place = || {
        let parts = server.ok("parts", json!({"session": id}));
        let part = &parts["parts"][0];
        (part["id"].clone(), part["placement"]["at"].clone())
    };
    let (part, at) = place();
    let to = json!([at[0].as_f64().unwrap() + 1.0, at[1]]);
    let args = json!({
        "session": id,
        "parts": [{"part": part, "to": to}],
        "base_revision": revision,
    });
    let moved = server.ok("move_part", args.clone());
    assert_eq!(moved["changed"], true);
    assert_eq!(moved["session"]["revision"], revision + 1);
    assert_eq!(place().1, to);

    // The same call again is of a drawing that's gone.
    server.refused("move_part", args, 409, "conflict");
    server.ok("undo", json!({"session": id}));
    assert_eq!(place().1, at);
}

#[test]
fn an_export_to_a_folder_is_written_there() {
    let root = folder("export", &["bga.kicad_pcb"]);
    let server = Server::start(&root, None);
    let opened = server.ok("import_kicad_board", json!({"path": "bga.kicad_pcb"}));
    let id = opened["session"]["id"].as_str().unwrap();
    let bom = server.ok("export", json!({"session": id, "kind": "bom"}));
    assert!(bom["files"][0]["text"].is_string());
    std::fs::create_dir(root.join("out")).unwrap();
    let there = server.ok(
        "export",
        json!({"session": id, "kind": "manufacturing", "to": "out"}),
    );
    let first = there["files"][0]["written"].as_str().unwrap();
    assert!(root.join(first).is_file());
}

#[test]
fn the_spec_is_served_as_the_one_in_the_checked_in_file() {
    let root = folder("spec", &[]);
    let server = Server::start(&root, None);
    let response = server.send(Request::new("GET", "/openapi.json"));
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert_eq!(response.json(), ecad_api::spec::openapi());
    let paths = response.json()["paths"].as_object().unwrap().len();
    assert_eq!(paths, 41 + 1);
}

#[test]
fn a_call_the_server_cant_route_still_gets_an_error_body() {
    let root = folder("routes", &[]);
    let server = Server::start(&root, None);
    let json_post =
        |path: &str| Request::new("POST", path).header("Content-Type", "application/json");
    let cases = [
        (
            json_post("/v1/launch_missiles").body(b"{}"),
            404,
            "not_found",
        ),
        (json_post("/elsewhere").body(b"{}"), 404, "not_found"),
        (
            json_post("/v1/open").body(b"{ not json"),
            400,
            "bad_argument",
        ),
        (Request::new("GET", "/v1/open"), 405, "bad_argument"),
        (Request::new("DELETE", "/v1/open"), 405, "bad_argument"),
        (Request::new("POST", "/openapi.json"), 405, "bad_argument"),
        (Request::new("OPTIONS", "/v1/open"), 405, "bad_argument"),
    ];
    for (request, status, code) in cases {
        let what = format!("{} {}", request.method, request.path);
        let response = server.send(request);
        assert_eq!(response.status, status, "{what}: {}", response.body);
        assert_eq!(response.json()["code"], code, "{what}");
        assert_eq!(response.header("content-type"), Some("application/json"));
    }
    let wrong = server.send(Request::new("GET", "/v1/open"));
    assert_eq!(wrong.header("allow"), Some("POST"));
}

#[test]
fn a_body_over_the_limit_is_refused() {
    let root = folder("big", &[]);
    let server = Server::start(&root, None);
    // Only the head and a little of the body are sent: the claim is enough.
    let mut request = Request::new("POST", "/v1/open")
        .header("Content-Type", "application/json")
        .body(b"{");
    request.claim = Some(2 * 1024 * 1024);
    let response = server.send(request);
    assert_eq!(response.status, 413, "{}", response.body);
    assert_eq!(response.json()["code"], "bad_argument");
}

#[test]
fn the_token_is_required_when_one_is_set() {
    let root = folder("token", &[]);
    let server = Server::start(&root, Some("s3cret-token"));
    let body = b"{}";
    let post = || {
        Request::new("POST", "/v1/sessions")
            .header("Content-Type", "application/json")
            .body(body)
    };

    let missing = server.send(post());
    assert_eq!(missing.status, 401);
    assert_eq!(missing.json()["code"], "unauthorized");
    assert_eq!(missing.header("www-authenticate"), Some("Bearer"));
    for wrong in [
        "Bearer s3cret-toke",
        "Bearer s3cret-token2",
        "Basic s3cret-token",
        "s3cret-token",
    ] {
        let response = server.send(post().header("Authorization", wrong));
        assert_eq!(response.status, 401, "{wrong}");
    }
    let right = server.send(post().header("Authorization", "Bearer s3cret-token"));
    assert_eq!(right.status, 200, "{}", right.body);

    // The spec is behind the token too.
    assert_eq!(
        server.send(Request::new("GET", "/openapi.json")).status,
        401
    );
    let spec = Request::new("GET", "/openapi.json").header("Authorization", "Bearer s3cret-token");
    assert_eq!(server.send(spec).status, 200);
    // And an unknown route doesn't say whether it exists without the token.
    assert_eq!(server.send(Request::new("GET", "/nothing")).status, 401);
}

#[test]
fn a_foreign_host_is_refused_on_loopback_with_no_token() {
    let root = folder("host", &[]);
    let server = Server::start(&root, None);
    let post = |host: &str| {
        Request::new("POST", "/v1/sessions")
            .header("Host", host)
            .header("Content-Type", "application/json")
            .body(b"{}")
    };
    for host in [
        "evil.example",
        "evil.example:7878",
        "127.0.0.1.evil.example",
        "10.0.0.1",
    ] {
        let response = server.send(post(host));
        assert_eq!(response.status, 403, "{host}: {}", response.body);
        assert_eq!(response.json()["code"], "unauthorized");
    }
    let spec = Request::new("GET", "/openapi.json").header("Host", "evil.example");
    assert_eq!(server.send(spec).status, 403);
    for host in ["localhost", "localhost:1234", "127.0.0.1:1234", "[::1]:80"] {
        assert_eq!(server.send(post(host)).status, 200, "{host}");
    }
}

#[test]
fn with_a_token_the_host_is_not_checked() {
    let root = folder("host-token", &[]);
    let server = Server::start(&root, Some("t"));
    let request = Request::new("POST", "/v1/sessions")
        .header("Host", "ecad.example")
        .header("Authorization", "Bearer t")
        .header("Content-Type", "application/json")
        .body(b"{}");
    assert_eq!(server.send(request).status, 200);
}

#[test]
fn a_post_must_say_it_is_json_and_no_cors_headers_are_ever_sent() {
    let root = folder("types", &[]);
    let server = Server::start(&root, None);
    for kind in [
        Some("text/plain"),
        Some("text/plain;charset=UTF-8"),
        Some("application/x-www-form-urlencoded"),
        Some("multipart/form-data; boundary=x"),
        None,
    ] {
        let mut request = Request::new("POST", "/v1/sessions").body(b"{}");
        if let Some(kind) = kind {
            request = request.header("Content-Type", kind);
        }
        let response = server.send(request);
        assert_eq!(response.status, 415, "{kind:?}: {}", response.body);
        assert_eq!(response.json()["code"], "bad_argument");
    }
    let charset = Request::new("POST", "/v1/sessions")
        .header("Content-Type", "application/json; charset=utf-8")
        .body(b"{}");
    assert_eq!(server.send(charset).status, 200);

    // A browser's preflight, and a call from another origin, both get
    // nothing a page could read with.
    let preflight = Request::new("OPTIONS", "/v1/sessions")
        .header("Origin", "https://evil.example")
        .header("Access-Control-Request-Method", "POST")
        .header("Access-Control-Request-Headers", "content-type");
    let responses = [
        server.send(preflight),
        server.send(Request::new("GET", "/openapi.json").header("Origin", "https://evil.example")),
        server.post("sessions", json!({})),
    ];
    for response in responses {
        assert!(
            response
                .headers
                .iter()
                .all(|(n, _)| !n.starts_with("access-control-")),
            "{:?}",
            response.headers
        );
    }
}

#[test]
fn requests_at_once_are_all_answered() {
    let (server, _root) = with_board("parallel", None);
    let port = server.port;
    let threads: Vec<_> = (0..6)
        .map(|_| {
            std::thread::spawn(move || {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                let body = r#"{"path": "board.ecad"}"#;
                let request = format!(
                    "POST /v1/nets HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
                     Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(request.as_bytes()).unwrap();
                read_response(&mut stream).status
            })
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), 200);
    }
}

#[test]
fn an_address_off_the_machine_needs_a_token_and_bad_options_are_refused() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ecad-server"))
            .arg("http")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    for addr in ["0.0.0.0:0", "[::]:0", "192.168.1.5:7878"] {
        let output = run(&["--addr", addr]);
        assert!(!output.status.success(), "{addr}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--token"), "{stderr}");
        assert!(output.stdout.is_empty());
    }
    for bad in [&["--bogus"][..], &["--addr", "nonsense"], &["--token", ""]] {
        let output = run(bad);
        assert!(!output.status.success(), "{bad:?}");
    }
    // With a token it does start, and listens on a port of its own.
    let mut child = Command::new(env!("CARGO_BIN_EXE_ecad-server"))
        .args(["http", "--addr", "0.0.0.0:0", "--token", "t"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(line.contains("listening on http://0.0.0.0:"), "{line}");
    assert!(line.contains("token required"), "{line}");
    assert!(!line.contains("t)"), "never prints the token: {line}");
}

/// KiCad fixture `file` imported, and routing started on all of it: the
/// server, the session's id and the job's.
fn routing(name: &str, file: &str) -> (Server, String, String) {
    let server = Server::start(&folder(name, &[file]), None);
    let opened = server.ok("import_kicad_board", json!({"path": file}));
    let session = opened["session"]["id"].as_str().unwrap().to_string();
    let job = server.ok("route", json!({"session": session}));
    let job = job["job"].as_str().unwrap().to_string();
    (server, session, job)
}

#[test]
fn a_board_is_routed_a_way_laid_and_undone() {
    let (server, session, job) = routing("route", "crossed.kicad_pcb");
    // In turns no longer than the test's socket waits.
    let done = loop {
        let status = server.ok("job_wait", json!({"job": job, "timeout_s": 5}));
        if status["state"] != "running" {
            break status;
        }
    };
    assert_eq!(
        (&done["state"], &done["percent"]),
        (&json!("done"), &json!(100))
    );
    let laid = server.ok("lay", json!({"job": job}));
    assert_eq!(laid["laid"], 2);
    server.refused("lay", json!({"job": job}), 409, "conflict");
    let undone = server.ok("undo", json!({"session": session}));
    assert_eq!(undone["redo"], 1);
    server.refused("undo", json!({"session": session}), 409, "conflict");
    server.refused("job_wait", json!({"job": "nope"}), 404, "not_found");
    let long = json!({"job": job, "timeout_s": 601});
    server.refused("job_wait", long, 400, "bad_argument");
}

#[test]
fn other_commands_are_answered_during_a_wait_and_a_stop_ends_it() {
    let (server, session, job) = routing("long", "ladder.kicad_pcb");
    let status = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| server.ok("job_wait", json!({"job": job, "timeout_s": 120})));
        // Whichever gets there first, these don't wait for the wait.
        let sessions = server.ok("sessions", json!({}));
        assert_eq!(sessions["sessions"][0]["job"]["state"], "running");
        server.refused("undo", json!({"session": session}), 409, "conflict");
        let stopped = server.ok("job_stop", json!({"job": job}));
        assert_eq!(stopped["state"], "stopped");
        waiting.join().unwrap()
    });
    assert_eq!(status["state"], "stopped");
}
