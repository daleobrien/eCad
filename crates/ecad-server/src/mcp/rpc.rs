//! JSON-RPC 2.0 as MCP uses it: telling a line apart (a request, a
//! notification, or a reply from the client, which a server only ignores),
//! and building replies and errors.

use serde_json::{json, Value};

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// A JSON-RPC error: what goes in a reply's `error`.
#[derive(Debug, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> RpcError {
        RpcError {
            code,
            message: message.into(),
        }
    }
}

/// One line from the client, sorted.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// Wants a reply with the same `id`.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// No `id`: never answered, whatever it is.
    Notification { method: String, params: Value },
    /// A reply to a request we never made, or a notification we can't read.
    Ignored,
    /// Not JSON; the reply has a null `id`.
    ParseError(String),
    /// JSON, but not a request; `id` is the client's when it gave one.
    Invalid { id: Value, message: String },
}

/// Sort one line.
pub fn parse(line: &str) -> Incoming {
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(e) => return Incoming::ParseError(e.to_string()),
    };
    let Value::Object(object) = value else {
        return invalid(
            Value::Null,
            "a message must be a JSON object (batches aren't used)",
        );
    };
    let id = object.get("id").cloned();
    let known_id = match &id {
        Some(id @ (Value::String(_) | Value::Number(_))) => id.clone(),
        _ => Value::Null,
    };
    let Some(method) = object.get("method") else {
        let is_reply = object.contains_key("result") || object.contains_key("error");
        return if is_reply {
            Incoming::Ignored
        } else {
            invalid(known_id, "no `method`")
        };
    };
    let Some(method) = method.as_str() else {
        return invalid(known_id, "`method` must be a string");
    };
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    if id.is_none() {
        return Incoming::Notification {
            method: method.to_string(),
            params,
        };
    }
    if known_id.is_null() {
        return invalid(Value::Null, "`id` must be a string or a number");
    }
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return invalid(known_id, "`jsonrpc` must be \"2.0\"");
    }
    Incoming::Request {
        id: known_id,
        method: method.to_string(),
        params,
    }
}

fn invalid(id: Value, message: &str) -> Incoming {
    Incoming::Invalid {
        id,
        message: message.to_string(),
    }
}

/// A successful reply.
pub fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// A failed reply.
pub fn failure(id: &Value, error: &RpcError) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": error.code, "message": error.message}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_has_its_id_method_and_params() {
        let line = r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
        assert_eq!(
            parse(line),
            Incoming::Request {
                id: json!(7),
                method: "ping".into(),
                params: Value::Null
            }
        );
    }

    #[test]
    fn no_id_is_a_notification_even_when_it_is_odd() {
        let line = r#"{"jsonrpc":"2.0","method":"nothing/known"}"#;
        assert!(matches!(parse(line), Incoming::Notification { .. }));
        let line = r#"{"method":"notifications/initialized"}"#;
        assert!(matches!(parse(line), Incoming::Notification { .. }));
    }

    #[test]
    fn what_isnt_a_request_is_told_apart() {
        assert!(matches!(parse("{nope"), Incoming::ParseError(_)));
        assert!(matches!(parse("[]"), Incoming::Invalid { .. }));
        assert!(matches!(parse("3"), Incoming::Invalid { .. }));
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#),
            Incoming::Ignored
        ));
        let bad_version = parse(r#"{"jsonrpc":"1.0","id":"a","method":"ping"}"#);
        assert_eq!(
            bad_version,
            Incoming::Invalid {
                id: json!("a"),
                message: "`jsonrpc` must be \"2.0\"".into()
            }
        );
        let null_id = parse(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#);
        assert!(matches!(
            null_id,
            Incoming::Invalid {
                id: Value::Null,
                ..
            }
        ));
        let no_method = parse(r#"{"jsonrpc":"2.0","id":2}"#);
        assert!(matches!(no_method, Incoming::Invalid { .. }));
    }
}
