//! Files, asked for the same way wherever eCad runs. On a desktop this is
//! `std::fs`. A browser has no files a page may open by name, so there they
//! are a map from path to bytes ([`memory`]), which the app keeps in the
//! browser's own store.
//!
//! What only makes sense on a desktop (permissions, links) still uses
//! `std::fs`.

#[cfg(any(target_family = "wasm", test))]
pub mod memory;

#[cfg(target_family = "wasm")]
pub use browser::*;
#[cfg(not(target_family = "wasm"))]
pub use desktop::*;

#[cfg(not(target_family = "wasm"))]
mod desktop {
    use std::io;
    use std::path::{Path, PathBuf};

    pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    /// What's in a folder, in no order; what can't be read is left out.
    pub fn list(dir: impl AsRef<Path>) -> io::Result<Vec<PathBuf>> {
        let entries = std::fs::read_dir(dir)?;
        Ok(entries.flatten().map(|entry| entry.path()).collect())
    }

    pub fn is_file(path: impl AsRef<Path>) -> bool {
        path.as_ref().is_file()
    }

    pub fn is_dir(path: impl AsRef<Path>) -> bool {
        path.as_ref().is_dir()
    }

    pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
        std::fs::remove_file(path)
    }
}

#[cfg(target_family = "wasm")]
mod browser {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use super::memory::Memory;
    use crate::threads::lock;

    static DISK: Mutex<Memory> = Mutex::new(Memory::new());

    pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
        // Copied once the lock is let go.
        let bytes = lock(&DISK).read(path.as_ref())?;
        Ok(bytes.to_vec())
    }

    pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
        String::from_utf8(read(path)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
        let bytes = Arc::from(bytes.as_ref());
        lock(&DISK).write(path.as_ref(), bytes)
    }

    pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        lock(&DISK).create_dir_all(path.as_ref())
    }

    /// What's in a folder, in no order.
    pub fn list(dir: impl AsRef<Path>) -> io::Result<Vec<PathBuf>> {
        lock(&DISK).list(dir.as_ref())
    }

    pub fn is_file(path: impl AsRef<Path>) -> bool {
        lock(&DISK).is_file(path.as_ref())
    }

    pub fn is_dir(path: impl AsRef<Path>) -> bool {
        lock(&DISK).is_dir(path.as_ref())
    }

    pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
        lock(&DISK).remove_file(path.as_ref())
    }

    /// A file as the browser's store has it: at the start, or saved by
    /// another tab. Without `bytes` it's gone.
    pub fn arrived(path: PathBuf, bytes: Option<Vec<u8>>) {
        lock(&DISK).arrived(path, bytes.map(Arc::from));
    }

    /// Files written or removed since last asked, for the browser to keep.
    pub fn take_changes() -> Vec<(PathBuf, Option<Arc<[u8]>>)> {
        lock(&DISK).take_changes()
    }
}
