//! The starter library as one file, for the web version. How it's laid out is
//! in `ecad-core`'s `starter_library`, which unpacks it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Pack the parts, footprints and licences in the folder `library` into `out`.
pub(crate) fn pack(library: &Path, out: &Path) -> Result<()> {
    let mut paths = Vec::new();
    find(library, &mut paths).with_context(|| library.display().to_string())?;
    // Folder by folder, so the same library always packs the same.
    paths.sort();
    let mut listed = Vec::new();
    let mut contents = Vec::new();
    for path in &paths {
        let content = fs::read(path).with_context(|| path.display().to_string())?;
        let name = path.strip_prefix(library)?.to_str();
        listed.push((
            name.context("a file's name isn't UTF-8")?.to_string(),
            content.len(),
        ));
        contents.extend(content);
    }
    let mut pack = serde_json::to_vec(&listed)?;
    pack.push(b'\n');
    pack.extend(contents);
    fs::write(out, pack).with_context(|| out.display().to_string())
}

/// Add the files to pack in `dir` and the folders in it to `paths`.
fn find(dir: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let kind = path.extension().and_then(|kind| kind.to_str());
        if path.is_dir() {
            find(&path, paths)?;
        } else if matches!(kind, Some("ecadpart" | "ecadfoot")) || path.ends_with("LICENSES.md") {
            paths.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_version_unpacks_the_library_the_desktop_reads() {
        let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Library");
        let out = std::env::temp_dir().join(format!("ecad_library_{}.pack", std::process::id()));
        pack(&library, &out).unwrap();
        let packed = fs::read(&out).unwrap();
        let mut unpacked: Vec<(String, Vec<u8>)> = ecad_core::starter_library::unpack(&packed)
            .unwrap()
            .into_iter()
            .map(|(name, content)| (name, content.to_vec()))
            .collect();
        let mut read = ecad_core::starter_library::read(&library).unwrap();
        unpacked.sort();
        read.sort();
        assert!(!read.is_empty());
        assert!(unpacked == read, "not the same files");
        fs::remove_file(out).unwrap();
    }
}
