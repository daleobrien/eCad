//! KiCad symbols and footprints imported into the library, asking before a
//! file that's there already is replaced.

#[cfg(test)]
mod tests;

use super::messages::{counted, with_notes};
use super::*;
use crate::file_dialogs::{self, Pick};
use ecad_core::disk;
use ecad_core::footprints::path_for;
use ecad_core::fsutil::write_atomic;

/// A file to put in the library.
struct NewFile {
    path: PathBuf,
    bytes: Vec<u8>,
}

impl NewFile {
    /// Whether it would replace something else.
    fn replaces(&self) -> bool {
        disk::is_file(&self.path) && disk::read(&self.path).ok().as_ref() != Some(&self.bytes)
    }
}

/// `name` as a file's name, without what would put it in another folder.
fn plain(name: &str) -> String {
    name.replace(['/', '\\', ':'], "-")
}

impl SheetView {
    pub(crate) fn import_kicad_symbols(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = crate::library_location::library_root() else {
            self.problem("There's no library folder to import into");
            cx.notify();
            return;
        };
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import KiCad symbol libraries (.kicad_sym)",
                kinds: ".kicad_sym",
                many: true,
            },
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let dir = root.join("Imported");
            let (mut files, mut failed) = (Vec::new(), Vec::new());
            for path in picked.await {
                let parts = disk::read_to_string(&path)
                    .map_err(Into::into)
                    .and_then(|text| ecad_core::kicad::import_symbols(&text));
                let parts = match parts {
                    Ok(parts) => parts,
                    Err(error) => {
                        failed.push(format!("{}: {error:#}", path.display()));
                        continue;
                    }
                };
                for imported in parts {
                    match ecad_core::document::write_part(&imported.part) {
                        Ok(bytes) => files.push(NewFile {
                            path: dir.join(format!("{}.ecadpart", plain(&imported.filename))),
                            bytes,
                        }),
                        Err(error) => failed.push(format!("{}: {error:#}", imported.filename)),
                    }
                }
            }
            let Some(written) = put_in_library(&dir, &files, cx).await else {
                return;
            };
            failed.extend(written.iter().filter_map(Put::error));
            let done = written.iter().filter(|w| **w == Put::Written).count();
            this.update(cx, |view, cx| {
                view.say_imported(done, "symbol", &failed);
                view.library.entries = None;
                view.footprint_cache.clear();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn import_kicad_footprint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = crate::library_location::library_root() else {
            self.problem("There's no library folder to import into");
            cx.notify();
            return;
        };
        let picked = file_dialogs::pick(
            Pick {
                prompt: "Import KiCad footprints (.kicad_mod)",
                kinds: ".kicad_mod",
                many: true,
            },
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let dir = root.join("Footprints/Imported");
            let (mut files, mut footprints, mut failed) = (Vec::new(), Vec::new(), Vec::new());
            for path in picked.await {
                let read = disk::read_to_string(&path)
                    .map_err(Into::into)
                    .and_then(|text| ecad_core::kicad::import_footprint(&text))
                    .and_then(|f| Ok((ecad_core::document::write_footprint(&f)?, f)));
                match read {
                    Ok((bytes, footprint)) => {
                        files.push(NewFile {
                            path: path_for(&root, "Imported", &plain(&footprint.name)),
                            bytes,
                        });
                        footprints.push(footprint);
                    }
                    Err(error) => {
                        failed.push(format!("{}: {error:#}", path.display()));
                    }
                }
            }
            let Some(written) = put_in_library(&dir, &files, cx).await else {
                return;
            };
            failed.extend(written.iter().filter_map(Put::error));
            let mut written = written.into_iter();
            footprints.retain(|_| written.next() == Some(Put::Written));
            this.update(cx, |view, cx| {
                view.say_imported(footprints.len(), "footprint", &failed);
                // What was imported takes the place of the drawing's own
                // copies of it.
                for footprint in &footprints {
                    if ecad_core::footprints::keeps(&view.drawing, &footprint.name) {
                        ecad_core::footprints::replace(Arc::make_mut(&mut view.drawing), footprint);
                    }
                }
                view.footprint_cache.clear();
                view.library.entries = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Say how many were imported, and what `failed`.
    fn say_imported(&mut self, done: usize, thing: &str, failed: &[String]) {
        let said = format!("{} imported", counted(done, thing));
        if !failed.is_empty() {
            self.problem(with_notes(
                format!("{said}, {} failed", failed.len()),
                failed,
            ));
        } else if done > 0 {
            self.notice(said);
        }
    }
}

/// What became of a [`NewFile`].
#[derive(Clone, Debug, PartialEq)]
enum Put {
    Written,
    /// There already, and to be kept.
    Kept,
    /// It couldn't be written, and why.
    Failed(String),
}

impl Put {
    fn error(&self) -> Option<String> {
        match self {
            Put::Failed(error) => Some(error.clone()),
            _ => None,
        }
    }
}

/// Write `files` in `dir`, asking first about any that would replace
/// another. What became of each, or `None` if the user cancels.
async fn put_in_library(
    dir: &Path,
    files: &[NewFile],
    cx: &mut AsyncWindowContext,
) -> Option<Vec<Put>> {
    let there: Vec<bool> = files.iter().map(NewFile::replaces).collect();
    let names: Vec<_> = files
        .iter()
        .zip(&there)
        .filter(|(_, there)| **there)
        .filter_map(|(file, _)| file.path.file_stem())
        .map(|name| name.to_string_lossy())
        .collect();
    let mut replace = true;
    if !names.is_empty() {
        let question = match names.len() {
            1 => format!("Replace “{}” in the library?", names[0]),
            n => format!("Replace {n} files in the library?"),
        };
        let mut detail = names.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
        if names.len() > 8 {
            detail += &format!(" and {} more", names.len() - 8);
        }
        detail += if names.len() == 1 {
            " is there already, and is different."
        } else {
            " are there already, and are different."
        };
        let answer = cx.update(|window, cx| {
            window.prompt(
                PromptLevel::Warning,
                &question,
                Some(&detail),
                &["Replace", "Keep What's There", "Cancel"],
                cx,
            )
        });
        replace = match answer.ok()?.await {
            Ok(0) => true,
            Ok(1) => false,
            _ => return None,
        };
    }
    if !files.is_empty() {
        let _ = disk::create_dir_all(dir);
    }
    let put = |(file, there): (&NewFile, &bool)| {
        if *there && !replace {
            return Put::Kept;
        }
        match write_atomic(&file.path, &file.bytes) {
            Ok(()) => Put::Written,
            Err(error) => Put::Failed(format!("{}: {error}", file.path.display())),
        }
    };
    Some(files.iter().zip(&there).map(put).collect())
}
