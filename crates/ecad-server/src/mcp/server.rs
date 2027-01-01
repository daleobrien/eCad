//! The MCP server's side of the conversation: `initialize`, `ping`,
//! `tools/list` and `tools/call`. Requests are answered in the order they
//! come, on the reading thread, which alone has the [`Api`]; only `job_wait`
//! goes to a thread of its own (`waits.rs`), to be answered when its job
//! ends or its time is up.
//!
//! A tool's own failure (a bad argument, a missing file) is a result with
//! `isError: true`, so the model sees it and can try again. Only a request
//! that isn't a valid call at all (an unknown tool, no `name`) is a
//! JSON-RPC error, as the MCP tools page says.

use std::io;

use anyhow::Result;
use ecad_api::{Api, ApiError, ApiResult, Command, Reply};
use serde_json::{json, Value};

use super::call::Caller;
use super::rpc::{self, Incoming, RpcError};
use super::tools::{self, Tool};
use super::waits::{progress_token, Waits};
use super::writer::Writer;
use crate::options::Options;
use crate::run::to_json;

/// The protocol revisions answered, newest first. Their `initialize`,
/// `tools/list` and `tools/call` agree on all this server uses.
const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "eCad: open a drawing (`open`, a path under the server's \
    folders) and read it by the session id that gives: `info`, `parts`, `nets`, `net`, \
    `connections`, `check`, `costs`, `text_form`, `diff`, and `export` for Gerbers, \
    PDF, SVG, BOM and netlist. Reading commands also take a `path` instead of a session. \
    To route the board: `route` starts a job, `job_wait` waits for it (call it again while \
    it says `running`; `job_stop` ends it early, keeping the ways found), `candidates` lists \
    the ways found and `lay` puts one on the board. `improve` starts a job that swaps pins and \
    lays routes again to make the whole board better: `improved` in its status says what it \
    has, and `lay` puts it on. To edit: `move_part`, `rotate_part`, \
    `flip_part`, `set_field`, `set_net_property`, `annotate`, `add_track`, `remove_copper`, \
    `set_outline`, `add_cutout`, `set_cutout` and `import_outline` (a DXF) for the board's edge, \
    `delete` (ids from `copper`, or `info` for cut-outs), `swap_pins` (a key from `swaps`) and `apply_fix` (a \
    `fix_key` from `check`). Each is one undo step; pass the `revision` you last saw as \
    `base_revision` to be refused if the drawing has changed since. `undo` and `redo` step through changes, \
    and `save` writes them. A reply too big to send whole says what it `left_out` and is \
    `written` to a file: open it, or use `read_written`.";

pub struct Server {
    api: Api,
    tools: Vec<Tool>,
    caller: Caller,
    writer: Writer,
    waits: Waits,
}

impl Server {
    pub fn new(options: &Options, writer: Writer) -> Result<Server> {
        Ok(Server {
            api: Api::new(options.config())?,
            tools: tools::all(),
            caller: Caller::new(options.first_root()?),
            writer,
            waits: Waits::default(),
        })
    }

    /// Answer one line, if it wants an answer. An error is the pipe to the
    /// client failing.
    pub fn handle_line(&mut self, line: &str) -> io::Result<()> {
        match rpc::parse(line) {
            Incoming::Request { id, method, params } => {
                match self.request(&id, &method, params) {
                    Ok(Some(result)) => self.writer.send(&rpc::reply(&id, result)),
                    // A thread will.
                    Ok(None) => Ok(()),
                    Err(error) => self.writer.send(&rpc::failure(&id, &error)),
                }
            }
            Incoming::ParseError(message) => {
                eprintln!("ecad-server: not JSON: {message}");
                let error = RpcError::new(rpc::PARSE_ERROR, format!("Parse error: {message}"));
                self.writer.send(&rpc::failure(&Value::Null, &error))
            }
            Incoming::Invalid { id, message } => {
                let error =
                    RpcError::new(rpc::INVALID_REQUEST, format!("Invalid request: {message}"));
                self.writer.send(&rpc::failure(&id, &error))
            }
            Incoming::Notification { method, params } => {
                // Only a wait is still going when the next line is read. The
                // rest (`notifications/initialized`) need nothing from a
                // server with no state to set up.
                if method == "notifications/cancelled" {
                    if let Some(id) = params.get("requestId") {
                        self.waits.cancel(id);
                    }
                }
                Ok(())
            }
            Incoming::Ignored => Ok(()),
        }
    }

    /// The client has gone: nobody is waiting for an answer.
    pub fn input_ended(&self) {
        self.waits.cancel_all();
    }

    /// The result of the request `id`, or `None` when a thread will answer
    /// it.
    fn request(
        &mut self,
        id: &Value,
        method: &str,
        params: Value,
    ) -> Result<Option<Value>, RpcError> {
        match method {
            "initialize" => initialize(&params).map(Some),
            "ping" => Ok(Some(json!({}))),
            "tools/list" => Ok(Some(self.list())),
            "tools/call" => self.call(id, &params),
            other => Err(RpcError::new(
                rpc::METHOD_NOT_FOUND,
                format!("Method not found: {other}"),
            )),
        }
    }

    /// Every tool, in one page.
    fn list(&self) -> Value {
        let tools: Vec<&Value> = self.tools.iter().map(Tool::definition).collect();
        json!({ "tools": tools })
    }

    fn call(&mut self, id: &Value, params: &Value) -> Result<Option<Value>, RpcError> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new(rpc::INVALID_PARAMS, "tools/call needs a `name`"))?;
        if !self.tools.iter().any(|t| t.name == name) {
            return Err(RpcError::new(
                rpc::INVALID_PARAMS,
                format!("Unknown tool: {name}"),
            ));
        }
        let args = params.get("arguments").cloned().unwrap_or(Value::Null);
        if name == "job_wait" {
            let refused = self.wait(id, args, progress_token(params)).err();
            return Ok(refused.map(|error| tool_result(Err(error))));
        }
        let outcome = self.caller.call(&mut self.api, name, args);
        Ok(Some(tool_result(outcome)))
    }

    /// `job_wait`: started on its thread, which answers the request `id`. An
    /// error is for this thread to answer.
    fn wait(&mut self, id: &Value, args: Value, token: Option<Value>) -> ApiResult<()> {
        let Command::JobWait(args) = Command::from_args("job_wait", args)? else {
            return Err(ApiError::bad_argument("not a job_wait"));
        };
        let waiter = self.api.waiter(&args)?;
        let request = id.clone();
        let reply = move |status| {
            let result = tool_result(to_json(Reply::JobWait(status)));
            rpc::reply(&request, result)
        };
        self.waits
            .start(id, waiter, token, &self.writer, reply)
            .map_err(|e| ApiError::failed(format!("could not start waiting: {e}")))
    }
}

/// The reply to `initialize`: the client's revision if this server speaks
/// it, else the newest it does, which the client then accepts or leaves.
fn initialize(params: &Value) -> Result<Value, RpcError> {
    let wanted = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            RpcError::new(rpc::INVALID_PARAMS, "initialize needs a `protocolVersion`")
        })?;
    let version = VERSIONS
        .iter()
        .find(|v| **v == wanted)
        .unwrap_or(&VERSIONS[0]);
    Ok(json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "ecad-server",
            "title": "eCad",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": INSTRUCTIONS,
    }))
}

/// A command's reply or error as a tool result: the JSON as text. An
/// error is the code and message, with `isError` set.
fn tool_result(outcome: ApiResult<Value>) -> Value {
    let (text, is_error) = match outcome {
        Ok(value) => (value.to_string(), false),
        Err(error) => (
            serde_json::to_string(&error).unwrap_or_else(|_| error.to_string()),
            true,
        ),
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}
