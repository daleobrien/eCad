//! Knowing whether a drawing's file is still the one that was read or
//! written: the app and the server can have the same file open, and neither
//! may write over what the other saved. A [`FileMark`] stands for the bytes
//! of a file, so a copy put back or a changed date doesn't count as a
//! change. It's kept in memory only, never saved.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind};
use std::path::Path;

/// What a file held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMark {
    length: usize,
    hash: u64,
}

impl FileMark {
    pub fn of(bytes: &[u8]) -> FileMark {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        FileMark {
            length: bytes.len(),
            hash: hasher.finish(),
        }
    }

    /// The file at `path` as it is, or `None` when there's none.
    pub fn read(path: impl AsRef<Path>) -> io::Result<Option<FileMark>> {
        match crate::disk::read(path) {
            Ok(bytes) => Ok(Some(FileMark::of(&bytes))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Whether writing to `path` would lose something: there's a file, and it
/// isn't as `known`. One that can't be read counts, as it can't be told.
pub fn changed(path: impl AsRef<Path>, known: Option<FileMark>) -> bool {
    match FileMark::read(path) {
        Ok(None) => false,
        Ok(now) => now != known,
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_changed_when_its_bytes_are() {
        let dir = std::env::temp_dir().join(format!("ecad_file_mark_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("board.ecad");
        // No file: there's nothing to lose.
        assert_eq!(FileMark::read(&path).unwrap(), None);
        assert!(!changed(&path, None));

        std::fs::write(&path, b"one").unwrap();
        let known = FileMark::read(&path).unwrap();
        assert_eq!(known, Some(FileMark::of(b"one")));
        assert!(!changed(&path, known));
        // There, and never seen.
        assert!(changed(&path, None));

        // The same length, so not told by that alone.
        std::fs::write(&path, b"two").unwrap();
        assert!(changed(&path, known));
        std::fs::write(&path, b"one").unwrap();
        assert!(!changed(&path, known));
        std::fs::remove_file(&path).unwrap();
        assert!(!changed(&path, known));

        // A folder can't be read as a file.
        assert!(changed(&dir, None));
    }
}
