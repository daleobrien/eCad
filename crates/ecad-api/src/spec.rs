//! The OpenAPI 3.1 document, made from the commands' types: one path per
//! command (`POST /v1/<command>`) with its arguments, its reply and
//! [`ApiError`]. schemars writes JSON Schema 2020-12, which OpenAPI 3.1
//! takes as it is. `ecad-server spec` writes it to `docs/api/openapi.json`,
//! and a test fails when that file is stale.

use schemars::generate::SchemaSettings;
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
        let doc = command
            .doc
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string();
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
                    "responses": {
                        "200": {
                            "description": "The command's reply.",
                            "content": { "application/json": { "schema": reply } }
                        },
                        "default": {
                            "description": "The command failed.",
                            "content": { "application/json": { "schema": error } }
                        }
                    }
                }
            }),
        );
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "eCad",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "eCad with no window: open, read, check and export drawings."
        },
        "paths": paths,
        "components": { "schemas": generator.take_definitions(true) }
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
