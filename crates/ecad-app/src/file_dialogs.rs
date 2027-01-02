//! Asking which file to open and where to save one, and giving the user an
//! export. A desktop has its own dialogs. A browser's page can't be given a
//! path, so there a picked file is put on the page's own disk
//! ([`ecad_core::disk`]) and its path there is what's returned, a name is
//! asked for in the page, and an export is downloaded.

use std::future::Future;
use std::path::{Path, PathBuf};

use gpui::App;

/// Files to ask for.
pub(crate) struct Pick {
    /// What the dialog says.
    pub(crate) prompt: &'static str,
    /// What a browser's picker shows, as in ".kicad_mod".
    pub(crate) kinds: &'static str,
    pub(crate) many: bool,
}

#[cfg(not(target_family = "wasm"))]
mod shown {
    use super::*;
    use crate::problems;
    use ecad_core::fsutil::write_atomic;
    use gpui::PathPromptOptions;

    fn paths(options: PathPromptOptions, cx: &App) -> impl Future<Output = Vec<PathBuf>> {
        let answer = cx.prompt_for_paths(options);
        async move {
            match answer.await {
                Ok(Ok(Some(paths))) => paths,
                _ => Vec::new(),
            }
        }
    }

    /// Ask for files; none if the user cancels.
    pub(crate) fn pick(pick: Pick, cx: &App) -> impl Future<Output = Vec<PathBuf>> {
        let _ = pick.kinds;
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: pick.many,
            prompt: Some(pick.prompt.into()),
        };
        paths(options, cx)
    }

    /// Ask for a drawing.
    pub(crate) fn pick_drawing(
        prompt: &'static str,
        cx: &App,
    ) -> impl Future<Output = Option<PathBuf>> {
        let picked = pick(
            Pick {
                prompt,
                kinds: ".ecad",
                many: false,
            },
            cx,
        );
        async move { picked.await.into_iter().next() }
    }

    /// Ask for a folder.
    pub(crate) fn pick_folder(
        prompt: &'static str,
        cx: &App,
    ) -> impl Future<Output = Option<PathBuf>> {
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        };
        let picked = paths(options, cx);
        async move { picked.await.into_iter().next() }
    }

    /// Ask where to save a file, `suggested` to start with. The dialog asks
    /// about replacing one.
    pub(crate) fn save_as(
        folder: &Path,
        suggested: &str,
        cx: &App,
    ) -> impl Future<Output = Option<PathBuf>> {
        let answer = cx.prompt_for_new_path(folder, Some(suggested));
        async move { answer.await.ok()?.ok()? }
    }

    /// Ask where to save an export called `name`, and write it there.
    pub(crate) fn export(folder: &Path, name: &str, bytes: Vec<u8>, cx: &App) {
        let answer = save_as(folder, name, cx);
        cx.spawn(async move |cx| {
            let Some(path) = answer.await else {
                return;
            };
            if let Err(error) = write_atomic(&path, &bytes) {
                problems::tell(format!("Could not write {}: {error}", path.display()));
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }

    /// Ask where to save the KiCad board called `name`, and write it there
    /// with its `project` beside it. The dialog asks only about the board, so
    /// a project that's there already, with settings that may be the user's
    /// own, is left as it is, and said.
    pub(crate) fn export_kicad_board(
        folder: &Path,
        (name, board): (&str, Vec<u8>),
        project: Vec<u8>,
        cx: &App,
    ) {
        let answer = save_as(folder, &format!("{name}.kicad_pcb"), cx);
        cx.spawn(async move |cx| {
            let Some(path) = answer.await else {
                return;
            };
            match write_kicad_board(&path, &board, &project) {
                Ok(None) => return,
                Ok(Some(kept)) => problems::note(kept),
                Err(error) => problems::tell(error),
            }
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }

    /// Write `board` at `path` and `project` beside it. What to say if there
    /// was another project there, which is kept.
    fn write_kicad_board(
        path: &Path,
        board: &[u8],
        project: &[u8],
    ) -> Result<Option<String>, String> {
        let write = |path: &Path, bytes: &[u8]| {
            write_atomic(path, bytes)
                .map_err(|error| format!("Could not write {}: {error}", path.display()))
        };
        write(path, board)?;
        let beside = path.with_extension("kicad_pro");
        match std::fs::read(&beside) {
            Ok(there) if there == project => Ok(None),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                write(&beside, project)?;
                Ok(None)
            }
            _ => Ok(Some(format!(
                "{} was there already and is left as it was, so KiCad goes by its rules, not this board's. \
                 Export under another name, or move it away first, to have them.",
                beside.display()
            ))),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_kicad_project_thats_there_is_kept() {
            let folder = std::env::temp_dir().join(format!("ecad-pro-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let board = folder.join("a.b.kicad_pcb");
            let project = folder.join("a.b.kicad_pro");
            assert_eq!(write_kicad_board(&board, b"1", b"rules"), Ok(None));
            assert_eq!(std::fs::read(&project).unwrap(), b"rules");
            // The same again is nothing to say.
            assert_eq!(write_kicad_board(&board, b"2", b"rules"), Ok(None));
            std::fs::write(&project, b"my own").unwrap();
            let said = write_kicad_board(&board, b"3", b"rules").unwrap();
            assert!(said.unwrap().contains("left as it was"));
            assert_eq!(std::fs::read(&project).unwrap(), b"my own");
            assert_eq!(std::fs::read(&board).unwrap(), b"3");
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }
}

#[cfg(target_family = "wasm")]
mod shown {
    use super::*;
    use crate::web_page;

    /// Ask for files; none if the user cancels. A browser's picker has no
    /// place for the prompt.
    pub(crate) fn pick(pick: Pick, _cx: &App) -> impl Future<Output = Vec<PathBuf>> {
        let _ = pick.prompt;
        web_page::picked(pick.kinds.to_string(), pick.many)
    }

    /// Ask for a drawing: one kept in this browser, or a file.
    pub(crate) fn pick_drawing(
        prompt: &'static str,
        _cx: &App,
    ) -> impl Future<Output = Option<PathBuf>> {
        web_page::picked_drawing(prompt.to_string())
    }

    /// A browser has no folders to pick; nothing there offers it.
    pub(crate) fn pick_folder(
        _prompt: &'static str,
        _cx: &App,
    ) -> impl Future<Output = Option<PathBuf>> {
        std::future::ready(None)
    }

    /// Ask what to call a file to be kept in `folder`.
    pub(crate) fn save_as(
        folder: &Path,
        suggested: &str,
        _cx: &App,
    ) -> impl Future<Output = Option<PathBuf>> {
        web_page::named(folder.to_path_buf(), suggested.to_string())
    }

    /// Download an export called `name`.
    pub(crate) fn export(_folder: &Path, name: &str, bytes: Vec<u8>, _cx: &App) {
        web_page::give(name, &bytes);
    }

    /// Download the KiCad board called `name` and its `project` in one zip,
    /// as a browser may stop a second download.
    pub(crate) fn export_kicad_board(
        _folder: &Path,
        (name, board): (&str, Vec<u8>),
        project: Vec<u8>,
        _cx: &App,
    ) {
        let files = [
            (format!("{name}.kicad_pcb"), board),
            (format!("{name}.kicad_pro"), project),
        ];
        let zip = ecad_core::zip::archive(&files);
        web_page::give(&format!("{name} KiCad.zip"), &zip);
    }
}

pub(crate) use shown::*;

/// The folder to start in for a drawing at `path`.
pub(crate) fn folder_of(path: Option<&Path>) -> PathBuf {
    #[cfg(target_family = "wasm")]
    let start = Some(PathBuf::from(crate::web_page::DRAWINGS));
    #[cfg(not(target_family = "wasm"))]
    let start = std::env::current_dir().ok();
    path.and_then(Path::parent)
        .map(Path::to_path_buf)
        .or(start)
        .unwrap_or_else(|| PathBuf::from("."))
}
