//! Carrying out a `tools/call`: the command from the tool's name and
//! arguments, run on the [`Api`], its reply or its error as JSON. `export`
//! gets one rule of MCP's own: a result too big to send inline is written
//! under the first root and the paths returned, through the `to` folder
//! the command already has.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

use ecad_api::command::ExportArgs;
use ecad_api::reply::Exported;
use ecad_api::{Api, ApiError, ApiResult, Command, Reply};
use serde_json::Value;

/// Where a large export goes, under the first root.
pub const EXPORT_FOLDER: &str = "ecad-exports";

/// The most an export may send inline, in bytes of text or base64.
pub const INLINE_LIMIT: usize = 32 * 1024;

/// Runs tools on an [`Api`].
pub struct Caller {
    /// Where [`EXPORT_FOLDER`] goes.
    first_root: PathBuf,
    /// The most an export sends inline; [`INLINE_LIMIT`] unless a test says.
    inline_limit: usize,
}

impl Caller {
    pub fn new(first_root: PathBuf) -> Caller {
        Caller {
            first_root,
            inline_limit: INLINE_LIMIT,
        }
    }

    /// Run the tool `name`. A panic in a command comes back as a failure,
    /// not the end of the server.
    pub fn call(&self, api: &mut Api, name: &str, args: Value) -> ApiResult<Value> {
        let command = Command::from_args(name, args)?;
        let run = AssertUnwindSafe(|| match command {
            Command::Export(args) => self.export(api, args),
            other => to_json(api.call(other)?),
        });
        catch_unwind(run).unwrap_or_else(|_| Err(ApiError::failed(format!("{name} panicked"))))
    }

    fn export(&self, api: &mut Api, mut args: ExportArgs) -> ApiResult<Value> {
        let reply = api.call(Command::Export(args.clone()))?;
        if args.to.is_some() || inline_size(&reply) <= self.inline_limit {
            return to_json(reply);
        }
        std::fs::create_dir_all(self.first_root.join(EXPORT_FOLDER))
            .map_err(|e| ApiError::failed(format!("could not make {EXPORT_FOLDER}: {e}")))?;
        args.to = Some(EXPORT_FOLDER.into());
        to_json(api.call(Command::Export(args))?)
    }
}

/// How much of the reply's files came inline.
fn inline_size(reply: &Reply) -> usize {
    match reply {
        Reply::Export(Exported { files, .. }) => files
            .iter()
            .map(|f| {
                let text = f.text.as_ref().map_or(0, String::len);
                text + f.base64.as_ref().map_or(0, String::len)
            })
            .sum(),
        _ => 0,
    }
}

fn to_json(reply: Reply) -> ApiResult<Value> {
    serde_json::to_value(reply).map_err(|e| ApiError::failed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_api::Config;
    use serde_json::json;

    /// An API over a folder holding the two-part board, and a session on it.
    fn board() -> (PathBuf, Api, String) {
        let root = std::env::temp_dir().join(format!("ecad-mcp-call-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ecad-core/tests/fixtures/kicad/two_parts.kicad_pcb");
        std::fs::copy(from, root.join("board.kicad_pcb")).unwrap();
        let mut api = Api::new(Config {
            roots: vec![root.clone()],
            library: None,
        })
        .unwrap();
        let caller = Caller::new(root.clone());
        let opened = caller
            .call(
                &mut api,
                "import_kicad_board",
                json!({"path": "board.kicad_pcb"}),
            )
            .unwrap();
        let id = opened["session"]["id"].as_str().unwrap().to_string();
        (root, api, id)
    }

    #[test]
    fn an_export_over_the_limit_is_written_under_the_first_root() {
        let (root, mut api, id) = board();
        let args = json!({"session": id, "kind": "manufacturing"});
        let roomy = Caller::new(root.clone());
        let inline = roomy.call(&mut api, "export", args.clone()).unwrap();
        assert!(inline["files"][0]["text"].is_string());
        assert!(!root.join(EXPORT_FOLDER).exists());

        let tight = Caller {
            inline_limit: 100,
            ..Caller::new(root.clone())
        };
        let written = tight.call(&mut api, "export", args).unwrap();
        for file in written["files"].as_array().unwrap() {
            let path = file["written"].as_str().unwrap();
            assert!(path.starts_with("ecad-exports/"), "{path}");
            assert!(root.join(path).is_file());
            assert!(file["text"].is_null());
        }
    }

    #[test]
    fn a_failure_in_the_first_run_is_the_one_given() {
        let (root, mut api, _) = board();
        let error = Caller::new(root)
            .call(
                &mut api,
                "export",
                json!({"session": "nope", "kind": "bom"}),
            )
            .unwrap_err();
        assert_eq!(error.code, ecad_api::ErrorCode::NotFound);
    }
}
