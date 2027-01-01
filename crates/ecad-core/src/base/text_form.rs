//! The text form of a file (S8): the same envelope and body as the
//! compressed form, written as readable JSON that diffs well under version
//! control. Keys come in a fixed order (the envelope's `format`, `version`,
//! `revision`, then `body`; every other object's keys sorted), one per
//! line, two spaces in; short lists of plain values (a point, a set of pin
//! numbers) stay on one line, so moving a part changes one line, not
//! three. Reading needs nothing special: a file that isn't compressed is
//! read as it is.

use serde_json::Value;

/// The envelope's keys, in the order written.
const HEAD: [&str; 4] = ["format", "version", "revision", "body"];

/// A list of plain values this long or shorter, and this many characters
/// or fewer, goes on one line.
const INLINE_ITEMS: usize = 8;
const INLINE_WIDTH: usize = 72;

/// `envelope` (a file's `{format, version, revision, body}`) as text.
pub fn to_text(envelope: &Value) -> String {
    let mut out = String::new();
    match envelope {
        Value::Object(map) => {
            out.push_str("{\n");
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_by_key(|k| {
                (
                    HEAD.iter().position(|h| h == k).unwrap_or(HEAD.len()),
                    k.to_string(),
                )
            });
            for (i, key) in keys.iter().enumerate() {
                out.push_str("  ");
                out.push_str(&quoted(key));
                out.push_str(": ");
                write(&mut out, &map[key.as_str()], 1);
                out.push_str(if i + 1 < keys.len() { ",\n" } else { "\n" });
            }
            out.push('}');
        }
        other => write(&mut out, other, 0),
    }
    out.push('\n');
    out
}

fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
}

fn plain(value: &Value) -> bool {
    !matches!(value, Value::Array(_) | Value::Object(_))
}

/// `value` written at `depth` (two spaces each), its first line already
/// placed.
fn write(out: &mut String, value: &Value, depth: usize) {
    let pad = "  ".repeat(depth + 1);
    let close = "  ".repeat(depth);
    match value {
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(map) if map.is_empty() => out.push_str("{}"),
        Value::Array(items) => {
            if items.len() <= INLINE_ITEMS && items.iter().all(plain) {
                let line = items
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                if line.len() <= INLINE_WIDTH {
                    out.push('[');
                    out.push_str(&line);
                    out.push(']');
                    return;
                }
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&pad);
                write(out, item, depth + 1);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            out.push_str(&close);
            out.push(']');
        }
        Value::Object(map) => {
            // serde_json's maps keep their keys sorted.
            out.push_str("{\n");
            let n = map.len();
            for (i, (key, item)) in map.iter().enumerate() {
                out.push_str(&pad);
                out.push_str(&quoted(key));
                out.push_str(": ");
                write(out, item, depth + 1);
                out.push_str(if i + 1 < n { ",\n" } else { "\n" });
            }
            out.push_str(&close);
            out.push('}');
        }
        plain => out.push_str(&plain.to_string()),
    }
}
