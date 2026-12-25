//! Where eCad keeps its own files on each platform.
//!
//! | Platform       | Data (the user's library)            | State (recent files, window) |
//! | -------------- | ------------------------------------ | ---------------------------- |
//! | macOS          | `~/Library/Application Support/eCad` | the same folder              |
//! | Linux and Unix | `$XDG_DATA_HOME/ecad`                | `$XDG_STATE_HOME/ecad`       |
//! |                | (default `~/.local/share/ecad`)      | (default `~/.local/state/ecad`) |
//! | Windows        | `%APPDATA%\eCad`                     | the same folder              |
//! | A browser      | `/`, on its own disk (`disk.rs`)     | `/State`                     |
//!
//! The rules live in [`dir_for`], which takes the environment as a function so
//! every platform can be tested on any machine.

use std::ffi::OsString;
use std::path::PathBuf;

/// The operating-system family, for choosing folder conventions.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    MacOs,
    Windows,
    /// Linux and the BSDs, which follow the XDG base-directory spec.
    Unix,
}

impl Platform {
    pub(crate) fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Unix
        }
    }
}

/// What a folder is for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Files the user would miss: their parts library.
    Data,
    /// Files that only remember the app's state: recent files, window size.
    State,
}

/// eCad's data folder, holding the user's own parts library.
pub(crate) fn data_dir() -> Option<PathBuf> {
    if cfg!(target_family = "wasm") {
        return Some(PathBuf::from("/"));
    }
    dir_for(Platform::current(), Kind::Data, &env)
}

/// eCad's state folder, for the recent-files list and the window position.
pub(crate) fn state_dir() -> Option<PathBuf> {
    if cfg!(target_family = "wasm") {
        return Some(PathBuf::from("/State"));
    }
    // Tests leave the user's own alone.
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("ecad_state_{}", std::process::id())));
    }
    dir_for(Platform::current(), Kind::State, &env)
}

fn env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// The folder of `kind` on `platform`, reading variables through `env`.
pub(crate) fn dir_for(
    platform: Platform,
    kind: Kind,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    match platform {
        Platform::MacOs => {
            let home = non_empty(env("HOME"))?;
            Some(home.join("Library/Application Support/eCad"))
        }
        Platform::Windows => Some(non_empty(env("APPDATA"))?.join("eCad")),
        Platform::Unix => {
            let (variable, fallback) = match kind {
                Kind::Data => ("XDG_DATA_HOME", ".local/share"),
                Kind::State => ("XDG_STATE_HOME", ".local/state"),
            };
            // The spec says relative values are invalid and must be ignored.
            let base = non_empty(env(variable))
                .filter(|path| path.is_absolute())
                .or_else(|| non_empty(env("HOME")).map(|home| home.join(fallback)))?;
            Some(base.join("ecad"))
        }
    }
}

fn non_empty(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An environment holding just `vars`.
    fn with(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| {
            vars.iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn macos_keeps_everything_in_application_support() {
        let env = with(&[("HOME", "/Users/dale")]);
        let expected = PathBuf::from("/Users/dale/Library/Application Support/eCad");
        assert_eq!(
            dir_for(Platform::MacOs, Kind::Data, &env),
            Some(expected.clone())
        );
        assert_eq!(dir_for(Platform::MacOs, Kind::State, &env), Some(expected));
    }

    #[test]
    fn unix_defaults_to_the_xdg_folders_under_home() {
        let env = with(&[("HOME", "/home/dale")]);
        assert_eq!(
            dir_for(Platform::Unix, Kind::Data, &env),
            Some(PathBuf::from("/home/dale/.local/share/ecad"))
        );
        assert_eq!(
            dir_for(Platform::Unix, Kind::State, &env),
            Some(PathBuf::from("/home/dale/.local/state/ecad"))
        );
    }

    #[test]
    fn unix_honours_absolute_xdg_variables() {
        let env = with(&[
            ("HOME", "/home/dale"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_STATE_HOME", "/state"),
        ]);
        assert_eq!(
            dir_for(Platform::Unix, Kind::Data, &env),
            Some(PathBuf::from("/data/ecad"))
        );
        assert_eq!(
            dir_for(Platform::Unix, Kind::State, &env),
            Some(PathBuf::from("/state/ecad"))
        );
    }

    #[test]
    fn unix_ignores_relative_or_empty_xdg_variables() {
        let env = with(&[
            ("HOME", "/home/dale"),
            ("XDG_DATA_HOME", "relative/data"),
            ("XDG_STATE_HOME", ""),
        ]);
        assert_eq!(
            dir_for(Platform::Unix, Kind::Data, &env),
            Some(PathBuf::from("/home/dale/.local/share/ecad"))
        );
        assert_eq!(
            dir_for(Platform::Unix, Kind::State, &env),
            Some(PathBuf::from("/home/dale/.local/state/ecad"))
        );
    }

    #[test]
    fn windows_uses_appdata() {
        let env = with(&[("APPDATA", r"C:\Users\dale\AppData\Roaming")]);
        assert_eq!(
            dir_for(Platform::Windows, Kind::Data, &env),
            Some(PathBuf::from(r"C:\Users\dale\AppData\Roaming").join("eCad"))
        );
    }

    #[test]
    fn no_home_means_no_folder() {
        let env = with(&[]);
        assert_eq!(dir_for(Platform::MacOs, Kind::Data, &env), None);
        assert_eq!(dir_for(Platform::Unix, Kind::State, &env), None);
        assert_eq!(dir_for(Platform::Windows, Kind::Data, &env), None);
    }
}
