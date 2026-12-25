//! Finding the parts library at run time.
//!
//! The first of these that exists is used:
//!
//! 1. the folder named by the `ECAD_LIBRARY` environment variable;
//! 2. the folder chosen in the app (library sidebar or File menu), kept in
//!    `library.txt` in the [state folder](crate::paths::state_dir);
//! 3. the `Library` folder of a source checkout that the running program was
//!    built in (so `cargo run` and `make app` use the repository's library);
//! 4. the user's own library in the [data folder](crate::paths::data_dir).
//!    On first launch it is filled with a copy of the starter library that
//!    ships with the app (`eCad.app/Contents/Resources/Library` on macOS,
//!    `<prefix>/share/ecad/Library` on Linux), because the copy inside the app
//!    is read-only and imports need somewhere to go.
//!
//! The answer is worked out once and cached, since the canvas asks for it while
//! drawing; choosing a folder in the sidebar replaces it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use ecad_core::disk;

use crate::paths::{self, Platform};

/// The environment variable that overrides the library location.
pub(crate) const LIBRARY_ENV: &str = "ECAD_LIBRARY";

/// The file in the state folder that names the library chosen in the app.
const CHOSEN_FILE: &str = "library.txt";

/// The library found, once it has been looked for.
static ROOT: RwLock<Option<Found>> = RwLock::new(None);

/// What looking for the library found: a folder, or none.
type Found = Option<PathBuf>;

/// The parts library folder, if one can be found or set up.
pub(crate) fn library_root() -> Option<PathBuf> {
    if let Some(found) = ROOT.read().ok().and_then(|root| root.clone()) {
        return found;
    }
    let found = find_library();
    if let Ok(mut root) = ROOT.write() {
        *root = Some(found.clone());
    }
    found
}

/// Use `dir` as the library from now on, and remember it for next time.
pub(crate) fn choose_library(dir: &Path) -> io::Result<()> {
    if let Some(state) = paths::state_dir() {
        disk::create_dir_all(&state)?;
        disk::write(state.join(CHOSEN_FILE), format!("{}\n", dir.display()))?;
    }
    if let Ok(mut root) = ROOT.write() {
        *root = Some(Some(dir.to_path_buf()));
    }
    Ok(())
}

/// The library chosen in the app, if it is still there.
fn chosen_library() -> Option<PathBuf> {
    let text = disk::read_to_string(paths::state_dir()?.join(CHOSEN_FILE)).ok()?;
    chosen_in(&text).filter(|dir| disk::is_dir(dir))
}

/// The folder named in the text of `library.txt`: its first line.
fn chosen_in(text: &str) -> Option<PathBuf> {
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

fn find_library() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(LIBRARY_ENV).map(PathBuf::from) {
        if dir.is_dir() {
            return Some(dir);
        }
        crate::problems::tell(format!(
            "{LIBRARY_ENV}={} is not a folder, so it's not used",
            dir.display()
        ));
    }
    if let Some(dir) = chosen_library() {
        return Some(dir);
    }
    let exe = std::env::current_exe().ok();
    if let Some(dir) = exe
        .as_deref()
        .and_then(|exe| checkout_library(exe, &is_checkout))
    {
        return Some(dir);
    }
    let user = paths::data_dir()?.join("Library");
    if !disk::is_dir(&user) {
        let bundled = exe
            .as_deref()
            .map(|exe| bundled_candidates(exe, Platform::current()))
            .unwrap_or_default()
            .into_iter()
            .find(|dir| dir.is_dir());
        if let Some(bundled) = bundled {
            if let Err(error) = copy_dir(&bundled, &user) {
                crate::problems::tell(format!(
                    "Could not copy the starter library to {}: {error}",
                    user.display()
                ));
            }
        }
    }
    disk::is_dir(&user).then_some(user)
}

/// Whether `dir` is the root of an eCad source checkout.
fn is_checkout(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file()
        && dir.join("crates/ecad-core").is_dir()
        && dir.join("Library").is_dir()
}

/// The `Library` of the nearest checkout above `exe`, as judged by `is_checkout`.
pub(crate) fn checkout_library(exe: &Path, is_checkout: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    exe.ancestors()
        .skip(1)
        .find(|dir| is_checkout(dir))
        .map(|dir| dir.join("Library"))
}

/// Where a packaged app keeps its read-only starter library, best guess first.
pub(crate) fn bundled_candidates(exe: &Path, platform: Platform) -> Vec<PathBuf> {
    let Some(bin) = exe.parent() else {
        return Vec::new();
    };
    let beside = bin.join("Library");
    match platform {
        // eCad.app/Contents/MacOS/eCad → eCad.app/Contents/Resources/Library
        Platform::MacOs => vec![bin.join("../Resources/Library"), beside],
        // <prefix>/bin/ecad → <prefix>/share/ecad/Library
        Platform::Unix => vec![bin.join("../share/ecad/Library"), beside],
        Platform::Windows => vec![beside],
    }
}

/// Copy the folder `from` to `to` (which must not exist yet), recursively.
pub(crate) fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    if to.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", to.display()),
        ));
    }
    // Copy into a temporary sibling and rename at the end, so an interrupted
    // copy isn't mistaken for a complete library next time.
    let partial = to.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    copy_tree(from, &partial)?;
    fs::rename(&partial, to)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ecad_library_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_debug_build_finds_its_checkouts_library() {
        let exe = Path::new("/Users/dale/Code/eCad/target/debug/ecad");
        let found = checkout_library(exe, &|dir| dir == Path::new("/Users/dale/Code/eCad"));
        assert_eq!(found, Some(PathBuf::from("/Users/dale/Code/eCad/Library")));
    }

    #[test]
    fn the_chosen_library_is_the_first_line_of_its_file() {
        assert_eq!(
            chosen_in("/Users/dale/Parts\n"),
            Some(PathBuf::from("/Users/dale/Parts"))
        );
        assert_eq!(
            chosen_in("  /a b/c  \nignored"),
            Some(PathBuf::from("/a b/c"))
        );
        assert_eq!(chosen_in(""), None);
        assert_eq!(chosen_in("\n/later"), None);
    }

    #[test]
    fn an_installed_app_is_not_a_checkout() {
        let exe = Path::new("/Applications/eCad.app/Contents/MacOS/eCad");
        assert_eq!(checkout_library(exe, &|_| false), None);
    }

    #[test]
    fn checkout_detection_needs_the_workspace_and_library() {
        let root = scratch("checkout");
        assert!(!is_checkout(&root));
        fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
        fs::create_dir_all(root.join("crates/ecad-core")).unwrap();
        assert!(!is_checkout(&root));
        fs::create_dir_all(root.join("Library")).unwrap();
        assert!(is_checkout(&root));
    }

    #[test]
    fn bundled_libraries_follow_each_platforms_layout() {
        let mac = bundled_candidates(
            Path::new("/Applications/eCad.app/Contents/MacOS/eCad"),
            Platform::MacOs,
        );
        assert_eq!(
            mac[0],
            PathBuf::from("/Applications/eCad.app/Contents/MacOS/../Resources/Library")
        );
        let linux = bundled_candidates(Path::new("/usr/bin/ecad"), Platform::Unix);
        assert_eq!(linux[0], PathBuf::from("/usr/bin/../share/ecad/Library"));
        assert_eq!(linux[1], PathBuf::from("/usr/bin/Library"));
    }

    #[test]
    fn copying_the_starter_library_copies_every_file() {
        let root = scratch("copy");
        let from = root.join("starter");
        fs::create_dir_all(from.join("Passives/Footprints")).unwrap();
        fs::write(from.join("Passives/R.ecadpart"), b"r").unwrap();
        fs::write(from.join("Passives/Footprints/0603.ecadfoot"), b"f").unwrap();

        let to = root.join("user/Library");
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        copy_dir(&from, &to).unwrap();
        assert_eq!(fs::read(to.join("Passives/R.ecadpart")).unwrap(), b"r");
        assert_eq!(
            fs::read(to.join("Passives/Footprints/0603.ecadfoot")).unwrap(),
            b"f"
        );
        assert!(!root.join("user/Library.partial").exists());
    }

    #[test]
    fn copying_never_overwrites_an_existing_library() {
        let root = scratch("exists");
        let from = root.join("starter");
        let to = root.join("mine");
        fs::create_dir_all(&from).unwrap();
        fs::create_dir_all(&to).unwrap();
        fs::write(to.join("keep.ecadpart"), b"mine").unwrap();
        assert!(copy_dir(&from, &to).is_err());
        assert_eq!(fs::read(to.join("keep.ecadpart")).unwrap(), b"mine");
    }
}
