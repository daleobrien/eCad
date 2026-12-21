//! The OpenAPI 3.1 document, made from the commands' types: one path per
//! command (`POST /v1/<command>`) with its arguments, its reply and
//! [`ApiError`]. schemars writes JSON Schema 2020-12, which OpenAPI 3.1
//! takes as it is. `ecad-server spec` writes it to `docs/api/openapi.json`,
//! and a test fails when that file is stale.
//!
//! The HTTP side is in it too: the statuses a call can get (each with an
//! [`ApiError`] body), the optional bearer token, and `GET /openapi.json`.

use schemars::generate::SchemaSettings;
use schemars::Schema;
use serde_json::{json, Map, Value};

use crate::command::commands;
use crate::error::ApiError;

/// Where the checked-in copy lives, from the workspace's root.
pub const SPEC_FILE: &str = "docs/api/openapi.json";

/// The OpenAPI document for every command.
pub fn openapi() -> Value {
    let mut generator = SchemaSettings::draft2020_12()
        .with(|s| {
            s.definitions_path = "/components/schemas".into();
            s.meta_schema = None;
        })
        .into_generator();
    let error = generator.subschema_for::<ApiError>();
    let mut paths = Map::new();
    for command in commands() {
        let args = (command.args)(&mut generator);
        let reply = (command.reply)(&mut generator);
        let doc = command.description();
        let summary = doc.split(". ").next().unwrap_or(&doc).trim_end_matches('.');
        paths.insert(
            format!("/v1/{}", command.name),
            json!({
                "post": {
                    "operationId": command.name,
                    "summary": summary,
                    "description": doc,
                    "requestBody": {
                        "required": true,
                        "content": { "application/json": { "schema": args } }
                    },
                    "responses": responses(reply, &error)
                }
            }),
        );
    }
    paths.insert("/openapi.json".into(), spec_path());
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "eCad",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "eCad with no window: open, read, check, route and export drawings."
        },
        // A token is optional: the server asks for it when it was given one
        // (always, off the local machine). Every path then needs it.
        "security": [{}, { "bearer": [] }],
        "paths": paths,
        "components": {
            "schemas": generator.take_definitions(true),
            "securitySchemes": {
                "bearer": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "The server's `--token`, as `Authorization: Bearer <token>`."
                }
            }
        }
    })
}

/// The statuses of a command: its reply, then the ways HTTP can refuse it.
/// The codes' own statuses come from [`crate::error::ErrorCode::http_status`].
fn responses(reply: Schema, error: &Schema) -> Value {
    let failure = |text: &str| {
        json!({
            "description": text,
            "content": { "application/json": { "schema": error } }
        })
    };
    json!({
        "200": {
            "description": "The command's reply.",
            "content": { "application/json": { "schema": reply } }
        },
        "400": failure("`bad_argument`: not JSON, or arguments that don't fit the command."),
        "401": failure("`unauthorized`: the bearer token is missing or wrong."),
        "403": failure("`outside_root`: a path outside the server's folders; or `unauthorized`: a `Host` the server won't answer."),
        "404": failure("`not_found`: no such session, job, net, part, page, file, track or problem."),
        "409": failure("`conflict`: the drawing has moved on or has unsaved changes, the file was changed outside the session or is there already, a routing job is running, a part is locked, the swap or fix a key names has changed, or there's nothing to undo or redo."),
        "413": failure("`bad_argument`: the body is over the size limit."),
        "415": failure("`bad_argument`: `Content-Type` isn't `application/json`."),
        "500": failure("`failed`: the work itself failed.")
    })
}

/// `GET /openapi.json`, this document.
fn spec_path() -> Value {
    json!({
        "get": {
            "operationId": "openapi",
            "summary": "This document",
            "responses": {
                "200": {
                    "description": "The OpenAPI document.",
                    "content": { "application/json": { "schema": { "type": "object" } } }
                },
                "401": { "description": "The bearer token is missing or wrong." }
            }
        }
    })
}

/// `value` as pretty JSON with every object's keys in order, so the file
/// reads the same however serde_json was built.
pub fn to_sorted_text(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(&sorted(value)).unwrap_or_default();
    text.push('\n');
    text
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for key in keys {
                out.insert(key.clone(), sorted(&map[key]));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}
