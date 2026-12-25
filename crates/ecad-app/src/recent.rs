//! The File ▸ Open Recent list.
//!
//! Paths are stored most recent first in `recent.txt` in the
//! [state folder](crate::paths::state_dir) and mirrored in memory so the menu
//! can be rebuilt cheaply.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// How many drawings the menu remembers.
pub(crate) const MAX_RECENT: usize = 10;

fn list_path() -> Option<PathBuf> {
    crate::paths::state_dir().map(|dir| dir.join("recent.txt"))
}

fn store() -> &'static Mutex<Vec<PathBuf>> {
    static RECENT: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    RECENT.get_or_init(|| {
        let mut list = Vec::new();
        if let Some(file) = list_path() {
            if let Ok(text) = ecad_core::disk::read_to_string(file) {
                for line in text.lines() {
                    let line = line.trim();
                    if !line.is_empty() {
                        list.push(PathBuf::from(line));
                    }
                }
            }
        }
        list.truncate(MAX_RECENT);
        Mutex::new(list)
    })
}

/// Every remembered drawing, most recent first.
pub(crate) fn files() -> Vec<PathBuf> {
    store().lock().map(|list| list.clone()).unwrap_or_default()
}

/// Remember a drawing at the top of the list (used by Open and Save).
pub(crate) fn add(file: &Path) {
    let list = {
        let Ok(mut list) = store().lock() else {
            return;
        };
        push(&mut list, file, MAX_RECENT);
        list.clone()
    };
    write(&list);
}

/// Forget every remembered drawing.
pub(crate) fn clear() {
    if let Ok(mut list) = store().lock() {
        list.clear();
    }
    write(&[]);
}

/// Move `file` to the front, removing any earlier entry, and keep `max` entries.
fn push(list: &mut Vec<PathBuf>, file: &Path, max: usize) {
    list.retain(|p| p != file);
    list.insert(0, file.to_path_buf());
    list.truncate(max);
}

fn write(list: &[PathBuf]) {
    // Tests save drawings too: they aren't the user's.
    if cfg!(test) {
        return;
    }
    let Some(file) = list_path() else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = ecad_core::disk::create_dir_all(dir);
    }
    let text = list
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let _ = ecad_core::fsutil::write_atomic(file, text);
}

/// Menu labels for `files`, adding the folder when two files share a name.
pub(crate) fn labels(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|file| {
            let name = file_name(file);
            let repeated = files
                .iter()
                .filter(|other| file_name(other) == name)
                .count()
                > 1;
            match (repeated, file.parent().and_then(|p| p.file_name())) {
                (true, Some(folder)) => format!("{name} — {}", folder.to_string_lossy()),
                _ => name,
            }
        })
        .collect()
}

fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_moves_a_drawing_to_the_top_without_duplicates() {
        let mut list = vec![PathBuf::from("/a.ecad"), PathBuf::from("/b.ecad")];
        push(&mut list, Path::new("/b.ecad"), MAX_RECENT);
        assert_eq!(
            list,
            vec![PathBuf::from("/b.ecad"), PathBuf::from("/a.ecad")]
        );
        push(&mut list, Path::new("/c.ecad"), MAX_RECENT);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0], PathBuf::from("/c.ecad"));
    }

    #[test]
    fn the_list_keeps_at_most_ten_drawings() {
        let mut list = Vec::new();
        for i in 0..15 {
            push(&mut list, Path::new(&format!("/{i}.ecad")), MAX_RECENT);
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], PathBuf::from("/14.ecad"));
        assert!(!list.contains(&PathBuf::from("/4.ecad")));
    }

    #[test]
    fn repeated_file_names_gain_their_folder() {
        let files = vec![
            PathBuf::from("/one/board.ecad"),
            PathBuf::from("/two/board.ecad"),
            PathBuf::from("/one/keys.ecad"),
        ];
        assert_eq!(
            labels(&files),
            vec![
                "board.ecad — one".to_string(),
                "board.ecad — two".to_string(),
                "keys.ecad".to_string(),
            ]
        );
    }
}
