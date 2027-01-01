//! Safe file writes.
//!
//! [`write_atomic`] writes to a temporary file beside the target and then
//! renames it into place. A crash, a full disk or a power cut part-way through
//! therefore leaves the old file as it was, rather than a truncated one. That
//! matters because the editor autosaves a second or so after every change.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Write `bytes` to `path`, replacing it in a single step.
///
/// The original file's permissions are kept. If `path` is a symbolic link, the
/// file it points to is replaced and the link is left alone.
pub fn write_atomic(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    // A browser's disk is a map: there's no writing half a file.
    if cfg!(target_family = "wasm") {
        return crate::disk::write(path, bytes);
    }
    let target = resolve_link(path.as_ref());
    let temp = temp_path(&target);
    let result = write_then_rename(&target, &temp, bytes.as_ref());
    if result.is_err() {
        // Best effort: don't leave a half-written temporary file behind.
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_then_rename(target: &Path, temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    if let Ok(meta) = fs::metadata(target) {
        fs::set_permissions(temp, meta.permissions())?;
    }
    fs::rename(temp, target)
}

/// The real file behind `path` when it is a symbolic link, else `path`.
fn resolve_link(path: &Path) -> PathBuf {
    let is_link = fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false);
    if is_link {
        if let Ok(real) = fs::canonicalize(path) {
            return real;
        }
    }
    path.to_path_buf()
}

/// A hidden, unique name in the same folder as `target`, so the final rename
/// never crosses a file system.
fn temp_path(target: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!(".{name}.{}.{unique}.tmp", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ecad_fsutil_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn creates_a_new_file() {
        let dir = scratch("create");
        let path = dir.join("new.ecad");
        write_atomic(&path, b"hello").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello");
        assert_eq!(names_in(&dir), vec!["new.ecad".to_string()]);
    }

    #[test]
    fn replaces_an_existing_file_and_leaves_no_temporary_file() {
        let dir = scratch("replace");
        let path = dir.join("board.ecad");
        fs::write(&path, b"a much longer original body").unwrap();
        write_atomic(&path, b"short").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"short");
        assert_eq!(names_in(&dir), vec!["board.ecad".to_string()]);
    }

    #[test]
    fn a_failed_write_reports_an_error_and_cleans_up() {
        let dir = scratch("missing");
        let path = dir.join("no_such_folder").join("x.ecad");
        assert!(write_atomic(&path, b"data").is_err());
        assert!(names_in(&dir).is_empty());
    }

    #[test]
    fn temporary_names_are_hidden_unique_and_beside_the_target() {
        let target = Path::new("/drawings/keys.ecad");
        let a = temp_path(target);
        let b = temp_path(target);
        assert_ne!(a, b);
        assert_eq!(a.parent(), target.parent());
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(".keys.ecad."));
        assert!(name.ends_with(".tmp"));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("perms");
        let path = dir.join("shared.ecad");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&path, b"new").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    #[cfg(unix)]
    #[test]
    fn writes_through_a_symbolic_link() {
        let dir = scratch("link");
        let real = dir.join("real.ecad");
        let link = dir.join("link.ecad");
        fs::write(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read(&real).unwrap(), b"new");
    }
}
