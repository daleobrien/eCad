//! A disk in memory: the files a browser's page has, by path. It remembers
//! which have changed, so the page can keep them; all but those in
//! [`TEMPORARY`], which are gone with the page.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The folder for what needn't outlive the page: files picked to import,
/// and exports on their way to being downloaded.
pub const TEMPORARY: &str = "/Temporary";

#[derive(Default)]
pub struct Memory {
    files: BTreeMap<PathBuf, Arc<[u8]>>,
    /// Folders made, which may be empty. One with a file in it needn't be here.
    folders: BTreeSet<PathBuf>,
    changed: BTreeSet<PathBuf>,
}

impl Memory {
    pub const fn new() -> Memory {
        Memory {
            files: BTreeMap::new(),
            folders: BTreeSet::new(),
            changed: BTreeSet::new(),
        }
    }

    pub fn read(&self, path: &Path) -> io::Result<Arc<[u8]>> {
        self.files.get(path).cloned().ok_or_else(|| missing(path))
    }

    /// Write a file, making the folders it's in.
    pub fn write(&mut self, path: &Path, bytes: Arc<[u8]>) -> io::Result<()> {
        if self.is_dir(path) {
            let text = format!("{} is a folder", path.display());
            return Err(io::Error::new(ErrorKind::IsADirectory, text));
        }
        self.files.insert(path.to_path_buf(), bytes);
        self.note(path);
        Ok(())
    }

    pub fn remove_file(&mut self, path: &Path) -> io::Result<()> {
        self.files.remove(path).ok_or_else(|| missing(path))?;
        self.note(path);
        Ok(())
    }

    fn note(&mut self, path: &Path) {
        if !path.starts_with(TEMPORARY) {
            self.changed.insert(path.to_path_buf());
        }
    }

    pub fn create_dir_all(&mut self, path: &Path) -> io::Result<()> {
        if self.is_file(path) {
            let text = format!("{} is a file", path.display());
            return Err(io::Error::new(ErrorKind::AlreadyExists, text));
        }
        let folders = path.ancestors().map(Path::to_path_buf);
        self.folders.extend(folders);
        Ok(())
    }

    pub fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        if !self.is_dir(dir) {
            return Err(missing(dir));
        }
        let inside = self.files.keys().chain(&self.folders);
        let children: BTreeSet<PathBuf> = inside
            .filter_map(|path| path.strip_prefix(dir).ok()?.components().next())
            .map(|name| dir.join(name))
            .collect();
        Ok(children.into_iter().collect())
    }

    pub fn is_file(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }

    pub fn is_dir(&self, path: &Path) -> bool {
        self.folders.contains(path)
            || self
                .files
                .keys()
                .any(|file| file != path && file.starts_with(path))
    }

    /// A file as it's kept already, so not a change of ours.
    pub fn arrived(&mut self, path: PathBuf, bytes: Option<Arc<[u8]>>) {
        match bytes {
            Some(bytes) => self.files.insert(path, bytes),
            None => self.files.remove(&path),
        };
    }

    /// Files written or removed (`None`) since last asked.
    pub fn take_changes(&mut self) -> Vec<(PathBuf, Option<Arc<[u8]>>)> {
        std::mem::take(&mut self.changed)
            .into_iter()
            .map(|path| {
                let bytes = self.files.get(&path).cloned();
                (path, bytes)
            })
            .collect()
    }
}

fn missing(path: &Path) -> io::Error {
    let text = format!("there's no {}", path.display());
    io::Error::new(ErrorKind::NotFound, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Arc<[u8]> {
        Arc::from(text.as_bytes())
    }

    fn write(disk: &mut Memory, path: &str, text: &str) {
        disk.write(Path::new(path), bytes(text)).unwrap();
    }

    #[test]
    fn files_are_read_back_and_listed_by_folder() {
        let mut disk = Memory::new();
        write(&mut disk, "/Library/Passives/R.ecadpart", "r");
        write(&mut disk, "/Library/Q.ecadpart", "q");
        write(&mut disk, "/Library2/other", "o");
        assert_eq!(&*disk.read(Path::new("/Library/Q.ecadpart")).unwrap(), b"q");
        let listed = disk.list(Path::new("/Library")).unwrap();
        let expected = ["/Library/Passives", "/Library/Q.ecadpart"].map(PathBuf::from);
        assert_eq!(listed, expected);
        assert!(disk.is_dir(Path::new("/Library/Passives")));
        assert!(!disk.is_dir(Path::new("/Library/Q.ecadpart")));
        assert!(!disk.is_dir(Path::new("/Lib")));
        let error = disk.read(Path::new("/Library/none")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn an_empty_folder_is_there_and_a_file_isnt_written_over_one() {
        let mut disk = Memory::new();
        disk.create_dir_all(Path::new("/State/a")).unwrap();
        assert!(disk.is_dir(Path::new("/State")));
        assert_eq!(disk.list(Path::new("/State/a")).unwrap().len(), 0);
        assert!(disk.write(Path::new("/State"), bytes("x")).is_err());
        write(&mut disk, "/file", "x");
        assert!(disk.create_dir_all(Path::new("/file")).is_err());
    }

    #[test]
    fn changes_are_told_once_and_only_ours() {
        let mut disk = Memory::new();
        disk.arrived("/Drawings/kept.ecad".into(), Some(bytes("kept")));
        write(&mut disk, "/Drawings/a.ecad", "1");
        write(&mut disk, "/Drawings/a.ecad", "2");
        write(&mut disk, "/Temporary/export.pdf", "pdf");
        disk.remove_file(Path::new("/Drawings/kept.ecad")).unwrap();
        let changes = disk.take_changes();
        let expected = [
            (PathBuf::from("/Drawings/a.ecad"), Some(bytes("2"))),
            (PathBuf::from("/Drawings/kept.ecad"), None),
        ];
        assert_eq!(changes, expected);
        assert!(disk.take_changes().is_empty());
    }
}
