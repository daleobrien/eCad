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

    /// Ask for a folder, and write `files` in it. A browser gets an archive
    /// called `name`.
    pub(crate) fn export_all(
        prompt: &'static str,
        _name: &str,
        files: Vec<(String, Vec<u8>)>,
        cx: &App,
    ) {
        let folder = pick_folder(prompt, cx);
        cx.spawn(async move |cx| {
            let Some(folder) = folder.await else {
                return;
            };
            for (name, bytes) in &files {
                if let Err(error) = write_atomic(folder.join(name), bytes) {
                    problems::tell(format!("Could not write {name}: {error}"));
                    cx.update(|cx| cx.refresh_windows());
                }
            }
        })
        .detach();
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

    /// Download `files` as an archive called `name`.
    pub(crate) fn export_all(
        _prompt: &'static str,
        name: &str,
        files: Vec<(String, Vec<u8>)>,
        _cx: &App,
    ) {
        web_page::give(&format!("{name}.zip"), &ecad_core::zip::archive(&files));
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
