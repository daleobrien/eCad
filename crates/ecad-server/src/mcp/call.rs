//! Carrying out a `tools/call`: the command from the tool's name and
//! arguments, run on the [`Api`], its reply or its error as JSON. MCP has a
//! rule of its own: a reply too big to send is written under the first root
//! (`large.rs`). An `export`'s files are written there as themselves,
//! through the `to` folder the command already has.

use std::path::PathBuf;

use ecad_api::command::ExportArgs;
use ecad_api::reply::Exported;
use ecad_api::{Api, ApiResult, Command, Reply};
use serde_json::Value;

use super::large::{self, FOLDER, INLINE_LIMIT, READ_TOOL};
use crate::run::{guarded, to_json};

/// Runs tools on an [`Api`].
pub struct Caller {
    /// Where [`FOLDER`] goes.
    first_root: PathBuf,
    /// The most a reply sends inline; [`INLINE_LIMIT`] unless a test says.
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
        if name == READ_TOOL {
            return large::read_written(&self.first_root, &args);
        }
        let asked = args.to_string();
        let command = Command::from_args(name, args)?;
        guarded(name, || match command {
            Command::Export(args) => self.export(api, args),
            other => {
                let reply = to_json(api.call(other)?)?;
                Ok(large::fit(
                    reply,
                    name,
                    &asked,
                    &self.first_root,
                    self.inline_limit,
                ))
            }
        })
    }

    fn export(&self, api: &mut Api, mut args: ExportArgs) -> ApiResult<Value> {
        let reply = api.call(Command::Export(args.clone()))?;
        if args.to.is_some() || inline_size(&reply) <= self.inline_limit {
            return to_json(reply);
        }
        large::folder(&self.first_root)?;
        args.to = Some(FOLDER.into());
        // The server's own folder: asking again writes the same files again.
        args.overwrite = true;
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

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_api::Config;
    use serde_json::json;

    /// An API over a folder holding the two-part board, and a session on it.
    fn board() -> (PathBuf, Api, String) {
        // One folder a call: the tests run side by side.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("ecad-mcp-call-{}-{n}", std::process::id()));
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
        assert!(!root.join(FOLDER).exists());

        let tight = Caller {
            inline_limit: 100,
            ..Caller::new(root.clone())
        };
        tight.call(&mut api, "export", args.clone()).unwrap();
        // The same again writes over them.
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
