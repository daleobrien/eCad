//! Replies too big for an agent to take in. A reply over the limit is
//! written whole to a file in [`FOLDER`] under the first root. What's sent
//! is its small fields (the revision, whether an edit changed anything, a
//! report's summary), what was left out, and the file. An agent that can
//! open files reads it there; one that can't uses the `read_written` tool,
//! which gives it a piece at a time.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use ecad_api::{ApiError, ApiResult};
use serde_json::{json, Map, Value};

/// Where large replies and exports go, under the first root.
pub const FOLDER: &str = "ecad-exports";

/// The tool that reads them.
pub const READ_TOOL: &str = "read_written";

/// The most a reply may be, in bytes, before it's written instead.
pub const INLINE_LIMIT: usize = 32 * 1024;

/// A field up to this size stays in the reply.
const SMALL: usize = 2 * 1024;

/// The most [`READ_TOOL`] gives at once. Quotes and line breaks are longer
/// once in JSON, so it's under [`INLINE_LIMIT`].
const PIECE: usize = 24 * 1024;

/// The longest line made of one value in a written file.
const LINE: usize = 200;

/// `reply` to the tool `name` called with `args` (as text), as it is up to
/// `limit` bytes, else written under `root` with what's small kept.
pub fn fit(reply: Value, name: &str, args: &str, root: &Path, limit: usize) -> Value {
    if size(&reply) <= limit {
        return reply;
    }
    let mut left_out = Map::new();
    let Some(Value::Object(mut kept)) = keep_small(&reply, "", &mut left_out) else {
        return reply;
    };
    let text = whole(&reply, &left_out);
    match write(root, &file_name(name, args), &text) {
        Ok(written) => {
            let mut note = format!(
                "Too big to send whole. `{written}` has all of it: open that file, \
                 or call {READ_TOOL} for a piece at a time."
            );
            if name == "copper" {
                note.push_str(" Or name the `nets` you want.");
            }
            kept.insert("written".into(), written.into());
            kept.insert("bytes".into(), text.len().into());
            kept.insert("note".into(), note.into());
        }
        // The command has been carried out, so this isn't its failure.
        Err(error) => {
            let note = format!("Too big to send whole, and it couldn't be written: {error}");
            kept.insert("note".into(), note.into());
        }
    }
    kept.insert("left_out".into(), left_out.into());
    Value::Object(kept)
}

/// `value` without its long lists and texts, which go in `left_out` by
/// their place in it ("edit.board.relaid"). `None` if it's one itself.
fn keep_small(value: &Value, at: &str, left_out: &mut Map<String, Value>) -> Option<Value> {
    if size(value) <= SMALL {
        return Some(value.clone());
    }
    let what = match value {
        Value::Object(fields) => {
            let mut kept = Map::new();
            for (key, field) in fields {
                let dot = if at.is_empty() { "" } else { "." };
                if let Some(field) = keep_small(field, &format!("{at}{dot}{key}"), left_out) {
                    kept.insert(key.clone(), field);
                }
            }
            return Some(Value::Object(kept));
        }
        Value::Array(items) => format!("{} items", items.len()),
        _ => format!("{} bytes", value.as_str().map_or(0, str::len)),
    };
    left_out.insert(at.to_string(), what.into());
    None
}

/// What the file holds: the reply as JSON, or its text when a text is all
/// that was left out.
fn whole(reply: &Value, left_out: &Map<String, Value>) -> String {
    let only = left_out.keys().next().filter(|_| left_out.len() == 1);
    if let Some(text) = only.and_then(|key| reply.get(key)?.as_str()) {
        return text.to_string();
    }
    let mut out = String::new();
    lines(reply, 0, &mut out);
    out.push('\n');
    out
}

/// `value` as JSON with a line for each thing that fits on one, so a file
/// can be read by its lines and isn't mostly spaces.
fn lines(value: &Value, depth: usize, out: &mut String) {
    let whole = value.to_string();
    let (open, close, rows): (_, _, Vec<(String, &Value)>) = match value {
        Value::Array(items) if whole.len() > LINE => {
            let rows = items.iter().map(|item| (String::new(), item));
            ('[', ']', rows.collect())
        }
        Value::Object(fields) if whole.len() > LINE => {
            let key = |key: &String| format!("{}: ", Value::from(key.as_str()));
            ('{', '}', fields.iter().map(|(k, v)| (key(k), v)).collect())
        }
        _ => return out.push_str(&whole),
    };
    out.push(open);
    for (i, (key, row)) in rows.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str(&" ".repeat(depth + 1));
        out.push_str(key);
        lines(row, depth + 1, out);
    }
    out.push('\n');
    out.push_str(&" ".repeat(depth));
    out.push(close);
}

/// One name for one call, so asking again writes the same file, and asking
/// for something else leaves it alone.
fn file_name(name: &str, args: &str) -> String {
    let mut hasher = DefaultHasher::new();
    args.hash(&mut hasher);
    format!("{name}-{:08x}.json", hasher.finish() as u32)
}

/// The folder under `root`, made if it isn't there: refused if it's a link
/// to somewhere else.
pub fn folder(root: &Path) -> ApiResult<PathBuf> {
    let failed = |e: std::io::Error| ApiError::failed(format!("could not use {FOLDER}: {e}"));
    let root = root.canonicalize().map_err(failed)?;
    let folder = root.join(FOLDER);
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let real = folder.canonicalize().map_err(failed)?;
    if real != folder {
        let message = format!("{FOLDER} is a link out of the server's folder");
        return Err(ApiError::outside_root(message));
    }
    Ok(folder)
}

/// Write `text` as `file` in the folder: its path as the client sees it.
fn write(root: &Path, file: &str, text: &str) -> ApiResult<String> {
    std::fs::write(folder(root)?.join(file), text)
        .map_err(|e| ApiError::failed(format!("could not write {file}: {e}")))?;
    Ok(format!("{FOLDER}/{file}"))
}

/// [`READ_TOOL`] as `tools/list` gives it.
pub fn read_tool() -> Value {
    json!({
        "name": READ_TOOL,
        "description": format!(
            "Read a file the server has written into `{FOLDER}/`: a reply or an export too \
             big to send whole, by the path it gave as `written`. Gives up to {} KiB from \
             byte `from`, and as `next` where to carry on, null at the end. If you can open \
             files yourself, that's quicker.",
            PIECE / 1024
        ),
        "inputSchema": {
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": {
                "written": {"type": "string", "description": "The path, as `written` gave it."},
                "from": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Where to start, in bytes: the last piece's `next`. Default: 0."
                }
            },
            "required": ["written"],
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": true},
    })
}

/// Carry out [`READ_TOOL`] with `args`.
pub fn read_written(root: &Path, args: &Value) -> ApiResult<Value> {
    let known = ["written", "from"];
    let fields = args.as_object();
    if let Some(odd) = fields.and_then(|f| f.keys().find(|k| !known.contains(&k.as_str()))) {
        return Err(ApiError::bad_argument(format!("unknown field `{odd}`")));
    }
    let written = args["written"]
        .as_str()
        .ok_or_else(|| ApiError::bad_argument("give `written`, a path the server gave"))?;
    let from = match &args["from"] {
        Value::Null => 0,
        from => from
            .as_u64()
            .and_then(|from| usize::try_from(from).ok())
            .ok_or_else(|| ApiError::bad_argument("`from` must be a whole number of bytes"))?,
    };
    let bytes = std::fs::read(written_file(root, written)?)
        .map_err(|e| ApiError::failed(format!("could not read {written}: {e}")))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ApiError::bad_argument(format!("{written} isn't a text file")))?;
    let rest = text.get(from..).ok_or_else(|| {
        ApiError::bad_argument(format!("{written} has no text at byte {from}: use `next`"))
    })?;
    let piece = first_piece(rest, PIECE);
    let next = from + piece.len();
    Ok(json!({
        "written": written,
        "from": from,
        "bytes": text.len(),
        "next": (next < text.len()).then_some(next),
        "text": piece,
    }))
}

/// The file `written` names, which must be one in the folder.
fn written_file(root: &Path, written: &str) -> ApiResult<PathBuf> {
    let folder = folder(root)?;
    let outside = || ApiError::outside_root(format!("{written} isn't a file in {FOLDER}"));
    let file = written
        .strip_prefix(FOLDER)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|file| !file.contains(['/', '\\']))
        .ok_or_else(outside)?;
    let path = folder.join(file);
    let real = path
        .canonicalize()
        .map_err(|_| ApiError::not_found(format!("no file {written}")))?;
    if real.parent() != Some(&folder) || !real.is_file() {
        return Err(outside());
    }
    Ok(real)
}

/// The start of `text`, up to `most` bytes: to the end of a line if there's
/// one, never through the middle of a character.
fn first_piece(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let end = (0..=most).rev().find(|&i| text.is_char_boundary(i));
    let piece = &text[..end.unwrap_or(0)];
    match piece.rfind('\n') {
        Some(line) => &piece[..=line],
        None => piece,
    }
}

fn size(value: &Value) -> usize {
    value.to_string().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_api::ErrorCode;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ecad-large-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// The whole of `written`, read piece by piece.
    fn read_all(root: &Path, written: &str) -> String {
        let (mut text, mut from) = (String::new(), json!(0));
        while !from.is_null() {
            let args = json!({"written": written, "from": from});
            let piece = read_written(root, &args).unwrap();
            assert!(size(&piece) <= INLINE_LIMIT);
            text.push_str(piece["text"].as_str().unwrap());
            assert_ne!(piece["next"], from);
            from = piece["next"].clone();
        }
        text
    }

    /// An edit's reply, moving more routes than can be sent.
    fn edit() -> Value {
        let row = |i: usize| json!({"route": format!("route-{i}"), "net": "\"é\"", "at": [i, 2.5]});
        json!({
            "changed": true,
            "edit": {
                "session": {"revision": 7},
                "board": {"unrouted": 3, "relaid": (0..2000).map(row).collect::<Vec<_>>()},
            },
        })
    }

    #[test]
    fn a_small_reply_is_sent_as_it_is() {
        let root = root("small");
        let reply = json!({"nets": ["GND"]});
        assert_eq!(fit(reply.clone(), "nets", "", &root, INLINE_LIMIT), reply);
        assert!(!root.join(FOLDER).exists());
    }

    #[test]
    fn a_large_reply_keeps_what_is_small_and_writes_all_of_it() {
        let root = root("edit");
        let sent = fit(edit(), "move_part", "{}", &root, INLINE_LIMIT);
        assert!(size(&sent) < SMALL);
        assert_eq!(sent["changed"], true);
        assert_eq!(sent["edit"]["session"]["revision"], 7);
        assert_eq!(sent["edit"]["board"], json!({"unrouted": 3}));
        assert_eq!(sent["left_out"], json!({"edit.board.relaid": "2000 items"}));

        let text = read_all(&root, sent["written"].as_str().unwrap());
        assert_eq!(sent["bytes"], text.len());
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), edit());
        // A line for each route.
        assert!((2000..2020).contains(&text.lines().count()));
        // The same call writes the same file, another its own.
        let again = fit(edit(), "move_part", "{}", &root, INLINE_LIMIT);
        assert_eq!(again["written"], sent["written"]);
        let other = fit(edit(), "move_part", "{1}", &root, INLINE_LIMIT);
        assert_ne!(other["written"], sent["written"]);
    }

    #[test]
    fn a_long_text_is_written_as_itself() {
        let root = root("text");
        // No line breaks, and characters of two bytes at odd places.
        let long = format!("a{}", "é".repeat(40_000));
        let sent = fit(json!({"text": long}), "text_form", "", &root, INLINE_LIMIT);
        assert_eq!(sent["left_out"], json!({"text": "80001 bytes"}));
        assert!(sent.get("text").is_none());
        assert_eq!(read_all(&root, sent["written"].as_str().unwrap()), long);
    }

    #[test]
    fn a_reply_that_cannot_be_written_still_says_what_was_done() {
        let root = root("blocked");
        std::fs::write(root.join(FOLDER), "a file in the way").unwrap();
        let sent = fit(edit(), "move_part", "", &root, INLINE_LIMIT);
        assert_eq!(sent["changed"], true);
        assert!(sent.get("written").is_none());
        assert!(sent["note"].as_str().unwrap().contains("couldn't"));
    }

    #[test]
    fn only_files_in_the_folder_are_read() {
        let root = root("outside");
        std::fs::write(root.join("board.ecad"), "x").unwrap();
        folder(&root).unwrap();
        std::fs::write(root.join(FOLDER).join("a.pdf"), [0xff, 0xfe]).unwrap();
        let code = |args: Value| read_written(&root, &args).unwrap_err().code;
        for path in [
            "board.ecad",
            "ecad-exports/../board.ecad",
            "/etc/hosts",
            "ecad-exports/..",
        ] {
            assert_eq!(code(json!({"written": path})), ErrorCode::OutsideRoot);
        }
        let gone = json!({"written": "ecad-exports/gone.json"});
        assert_eq!(code(gone), ErrorCode::NotFound);
        for bad in [
            json!({}),
            json!({"written": "ecad-exports/a.pdf"}),
            json!({"written": "ecad-exports/a.pdf", "from": -1}),
            json!({"written": "ecad-exports/a.pdf", "to": 1}),
        ] {
            assert_eq!(code(bad.clone()), ErrorCode::BadArgument, "{bad}");
        }
        #[cfg(unix)]
        {
            let link = root.join(FOLDER).join("link.json");
            std::os::unix::fs::symlink(root.join("board.ecad"), link).unwrap();
            let args = json!({"written": "ecad-exports/link.json"});
            assert_eq!(code(args), ErrorCode::OutsideRoot);
        }
    }
}
