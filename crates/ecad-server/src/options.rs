//! The options every way in shares: `--root DIR` (repeatable) and
//! `--library DIR`. A subcommand takes these off its arguments and keeps
//! the rest for its own (A4's `http` adds a port and a token).

use std::path::PathBuf;

use anyhow::{bail, Result};
use ecad_api::Config;

/// Where the server may read and write, as the command line gave it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub roots: Vec<PathBuf>,
    pub library: Option<PathBuf>,
}

impl Options {
    /// The options in `args`, and the arguments that aren't ours, in order.
    /// `--root DIR` and `--root=DIR` both work.
    pub fn take(args: &[String]) -> Result<(Options, Vec<String>)> {
        let mut options = Options::default();
        let mut rest = Vec::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
                _ => (arg.as_str(), None),
            };
            if flag != "--root" && flag != "--library" {
                rest.push(arg.clone());
                continue;
            }
            let value = match inline {
                Some(value) => value,
                None => match args.next() {
                    Some(value) => value.clone(),
                    None => bail!("{flag} needs a folder"),
                },
            };
            if value.is_empty() {
                bail!("{flag} needs a folder");
            }
            if flag == "--root" {
                options.roots.push(PathBuf::from(value));
            } else if options.library.replace(PathBuf::from(value)).is_some() {
                bail!("--library given twice");
            }
        }
        Ok((options, rest))
    }

    /// What [`ecad_api::Api::new`] takes.
    pub fn config(&self) -> Config {
        Config {
            roots: self.roots.clone(),
            library: self.library.clone(),
        }
    }

    /// The first root, where relative paths start: the current folder when
    /// none was given.
    pub fn first_root(&self) -> Result<PathBuf> {
        match self.roots.first() {
            Some(root) => Ok(root.clone()),
            None => Ok(std::env::current_dir()?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn roots_and_library_are_taken_and_the_rest_kept() {
        let (options, rest) = Options::take(&args(&[
            "--root",
            "a",
            "--port",
            "80",
            "--root=b",
            "--library",
            "lib",
        ]))
        .unwrap();
        assert_eq!(options.roots, [PathBuf::from("a"), PathBuf::from("b")]);
        assert_eq!(options.library, Some(PathBuf::from("lib")));
        assert_eq!(rest, ["--port", "80"]);
    }

    #[test]
    fn a_flag_without_a_folder_is_refused() {
        assert!(Options::take(&args(&["--root"])).is_err());
        assert!(Options::take(&args(&["--library="])).is_err());
        assert!(Options::take(&args(&["--library", "a", "--library", "b"])).is_err());
    }

    #[test]
    fn with_no_root_the_current_folder_is_first() {
        let options = Options::default();
        assert_eq!(
            options.first_root().unwrap(),
            std::env::current_dir().unwrap()
        );
    }
}
