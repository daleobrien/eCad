//! The Linux archive. It holds one folder, named after it: the program, the
//! starter library where the program looks for it (`library_location.rs` in
//! the app), and what a desktop needs, which `install.sh` puts in place. The
//! files are packed from where they are, with no copy made on the way.
//!
//! The `.desktop` file, the file types and `install.sh` are in
//! `Resources/linux/`.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use flate2::{write::GzEncoder, Compression};

/// What a desktop knows eCad by: `APP_ID` in the app.
const ID: &str = "com.daleobrien.eCad";

/// A file to pack: its place in the folder, and where it is now.
type Packed = (String, PathBuf);

/// Pack the program at `binary` and the starter library at `library` into
/// `out`, a `.tar.gz`.
pub(crate) fn pack(binary: &Path, library: &Path, out: &Path) -> Result<()> {
    let folder = out
        .file_name()
        .and_then(|name| name.to_str()?.strip_suffix(".tar.gz"))
        .with_context(|| format!("{} should end in .tar.gz", out.display()))?;
    let files = contents(binary, library)?;
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(out).with_context(|| out.display().to_string())?;
    let zipped = GzEncoder::new(BufWriter::new(file), Compression::best());
    let mut archive = tar::Builder::new(zipped);
    for (name, path) in &files {
        add(&mut archive, folder, name, path).with_context(|| path.display().to_string())?;
    }
    archive
        .into_inner()?
        .finish()?
        .into_inner()?
        .sync_all()
        .with_context(|| out.display().to_string())
}

/// Every file to pack.
fn contents(binary: &Path, library: &Path) -> Result<Vec<Packed>> {
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Resources");
    let linux = resources.join("linux");
    let icon = |size: &str| format!("desktop/icons/hicolor/{size}/apps/{ID}.svg");
    // The simpler drawing, where the full one is too small to read.
    let small = resources.join("eCad-icon-small.svg");
    let mut files = vec![
        ("bin/ecad".to_string(), binary.to_path_buf()),
        ("install.sh".to_string(), linux.join("install.sh")),
        ("LICENSE".to_string(), resources.join("../LICENSE")),
        (
            format!("desktop/{ID}.desktop"),
            linux.join(format!("{ID}.desktop")),
        ),
        (format!("desktop/{ID}.xml"), linux.join(format!("{ID}.xml"))),
        (icon("scalable"), resources.join("eCad-icon.svg")),
        (icon("16x16"), small.clone()),
        (icon("32x32"), small),
    ];
    add_folder(library, "share/ecad/Library", &mut files)
        .with_context(|| library.display().to_string())?;
    Ok(files)
}

/// The files in `dir` and the folders in it, in order of their names, to go
/// in `place`.
fn add_folder(dir: &Path, place: &str, files: &mut Vec<Packed>) -> Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_str().context("a file's name isn't UTF-8")?;
        let (path, place) = (entry.path(), format!("{place}/{name}"));
        if path.is_dir() {
            add_folder(&path, &place, files)?;
        } else if name != ".DS_Store" {
            files.push((place, path));
        }
    }
    Ok(())
}

/// Add the file at `path` as `name`: nobody's in particular, and only the
/// programs can be run.
fn add(
    archive: &mut tar::Builder<impl std::io::Write>,
    folder: &str,
    name: &str,
    path: &Path,
) -> Result<()> {
    let file = File::open(path)?;
    let about = file.metadata()?;
    let changed = about.modified()?.duration_since(UNIX_EPOCH)?;
    let runs = matches!(name, "bin/ecad" | "install.sh");
    let mut header = tar::Header::new_gnu();
    header.set_size(about.len());
    header.set_mtime(changed.as_secs());
    header.set_mode(if runs { 0o755 } else { 0o644 });
    header.set_uid(0);
    header.set_gid(0);
    archive.append_data(&mut header, format!("{folder}/{name}"), file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::Read;

    use super::*;

    /// Unpacked, everything is where the program, `install.sh` and the
    /// desktop look for it.
    #[test]
    fn the_archive_holds_the_program_its_library_and_the_desktops_files() {
        let dir = std::env::temp_dir().join(format!("ecad_package_{}", std::process::id()));
        let library = dir.join("Library");
        fs::create_dir_all(library.join("Resistors")).unwrap();
        fs::write(dir.join("program"), "runs").unwrap();
        fs::write(library.join("Resistors/10k.ecadpart"), "a part").unwrap();
        fs::write(library.join(".DS_Store"), "the Mac's").unwrap();
        let out = dir.join("build/ecad-linux-x86_64.tar.gz");
        pack(&dir.join("program"), &library, &out).unwrap();

        let unzipped = flate2::read::GzDecoder::new(File::open(&out).unwrap());
        let mut found = BTreeMap::new();
        for entry in tar::Archive::new(unzipped).entries().unwrap() {
            let mut entry = entry.unwrap();
            let name = entry.path().unwrap().to_str().unwrap().to_string();
            let name = name.strip_prefix("ecad-linux-x86_64/").unwrap().to_string();
            let mut content = Vec::new();
            entry.read_to_end(&mut content).unwrap();
            found.insert(name, (entry.header().mode().unwrap(), content));
        }
        let names: Vec<&str> = found.keys().map(String::as_str).collect();
        let expected = [
            "LICENSE",
            "bin/ecad",
            "desktop/com.daleobrien.eCad.desktop",
            "desktop/com.daleobrien.eCad.xml",
            "desktop/icons/hicolor/16x16/apps/com.daleobrien.eCad.svg",
            "desktop/icons/hicolor/32x32/apps/com.daleobrien.eCad.svg",
            "desktop/icons/hicolor/scalable/apps/com.daleobrien.eCad.svg",
            "install.sh",
            "share/ecad/Library/Resistors/10k.ecadpart",
        ];
        assert_eq!(names, expected);
        assert_eq!(found["bin/ecad"], (0o755, b"runs".to_vec()));
        assert_eq!(found["install.sh"].0, 0o755);
        let part = &found["share/ecad/Library/Resistors/10k.ecadpart"];
        assert_eq!(part, &(0o644, b"a part".to_vec()));
    }

    #[test]
    fn the_archives_name_is_checked_before_anything_is_written() {
        let out = std::env::temp_dir().join(format!("ecad_package_{}.zip", std::process::id()));
        assert!(pack(Path::new("program"), Path::new("Library"), &out).is_err());
        assert!(!out.exists());
    }
}
