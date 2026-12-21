//! The MCP server's side of the conversation: `initialize`, `ping`,
//! `tools/list` and `tools/call`, one line in and at most one line out.
//! Requests are answered in the order they come, on the reading thread; a
//! call that has to run long (A5's `job.wait`) can take a clone of the
//! [`Writer`] and send notifications while it works.
//!
//! A tool's own failure (a bad argument, a missing file) is a result with
//! `isError: true`, so the model sees it and can try again. Only a request
//! that isn't a valid call at all (an unknown tool, no `name`) is a
//! JSON-RPC error, as the MCP tools page says.

use std::io;

use anyhow::Result;
use ecad_api::Api;
use serde_json::{json, Value};

use super::call::Caller;
use super::rpc::{self, Incoming, RpcError};
use super::tools::{self, Tool};
use super::writer::Writer;
use crate::options::Options;

/// The protocol revisions answered, newest first. Their `initialize`,
/// `tools/list` and `tools/call` agree on all this server uses.
const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "eCad: open a drawing (`open`, a path under the server's \
    folders) and read it by the session id that gives: `info`, `parts`, `nets`, `net`, \
    `connections`, `check`, `costs`, `text_form`, `diff`, and `export` for Gerbers, \
    PDF, SVG, BOM and netlist. Reading commands also take a `path` instead of a session.";

pub struct Server {
    api: Api,
    tools: Vec<Tool>,
    caller: Caller,
    writer: Writer,
}

impl Server {
    pub fn new(options: &Options, writer: Writer) -> Result<Server> {
        Ok(Server {
            api: Api::new(options.config())?,
            tools: tools::all(),
            caller: Caller::new(options.first_root()?),
            writer,
        })
    }

    /// Answer one line, if it wants an answer. An error is the pipe to the
    /// client failing.
    pub fn handle_line(&mut self, line: &str) -> io::Result<()> {
        match rpc::parse(line) {
            Incoming::Request { id, method, params } => {
                let reply = match self.request(&method, params) {
                    Ok(result) => rpc::reply(&id, result),
                    Err(error) => rpc::failure(&id, &error),
                };
                self.writer.send(&reply)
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
            // `notifications/initialized`, `notifications/cancelled` and the
            // rest need nothing from a server with no state to set up.
            Incoming::Notification { .. } | Incoming::Ignored => Ok(()),
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => initialize(&params),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.list()),
            "tools/call" => self.call(&params),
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

    fn call(&mut self, params: &Value) -> Result<Value, RpcError> {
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
        let outcome = self.caller.call(&mut self.api, name, args);
        Ok(tool_result(outcome))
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
fn tool_result(outcome: ecad_api::ApiResult<Value>) -> Value {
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
