//! The folders the server may read and write (`--root`), and turning a
//! path a client gives into one inside them. Anything outside is refused
//! with `outside_root`, after `..` and links are followed.

use std::path::{Path, PathBuf};

use crate::error::{ApiError, ApiResult};

/// The folders files may be under, each as its full path.
#[derive(Clone, Debug)]
pub struct Roots {
    roots: Vec<PathBuf>,
    /// The same as given, `..` taken as written, for paths spelt that way.
    spelt: Vec<PathBuf>,
}

impl Roots {
    /// `roots`, which must exist; none means the current folder.
    pub fn new(roots: &[PathBuf]) -> anyhow::Result<Roots> {
        let given: Vec<PathBuf> = if roots.is_empty() {
            vec![std::env::current_dir()?]
        } else {
            roots.to_vec()
        };
        let here = std::env::current_dir()?;
        let spelt = given.iter().map(|root| lexical(&here.join(root))).collect();
        let roots = given
            .iter()
            .map(|root| {
                root.canonicalize()
                    .map_err(|e| anyhow::anyhow!("root {}: {e}", root.display()))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(Roots { roots, spelt })
    }

    /// The first root: where relative paths start.
    pub fn first(&self) -> &Path {
        &self.roots[0]
    }

    /// `path` as a full path inside a root. A relative path starts at the
    /// first root. With `exists` the file must be there already; without,
    /// only its folder must.
    pub fn resolve(&self, path: &str, exists: bool) -> ApiResult<PathBuf> {
        if path.trim().is_empty() {
            return Err(ApiError::bad_argument("the path is empty"));
        }
        let given = Path::new(path);
        let joined = if given.is_absolute() {
            given.to_path_buf()
        } else {
            self.first().join(given)
        };
        // Outside by its spelling (`..` taken as written): refused before
        // anything is looked up there.
        let spelling = lexical(&joined);
        if !self.spelt.iter().any(|root| spelling.starts_with(root)) {
            self.inside(&spelling, path)?;
        }
        let full = if exists {
            joined
                .canonicalize()
                .map_err(|_| ApiError::not_found(format!("no file at {path}")))?
        } else {
            let name = joined
                .file_name()
                .ok_or_else(|| ApiError::bad_argument(format!("{path} has no file name")))?;
            let folder = joined.parent().unwrap_or(Path::new("."));
            let folder = folder
                .canonicalize()
                .map_err(|_| ApiError::not_found(format!("no folder for {path}")))?;
            match folder.join(name).canonicalize() {
                // There already: follow it, in case it's a link out.
                Ok(there) => there,
                Err(_) => folder.join(name),
            }
        };
        // And where it really is, links followed.
        self.inside(&full, path)?;
        Ok(full)
    }

    fn inside(&self, full: &Path, path: &str) -> ApiResult<()> {
        if self.roots.iter().any(|root| full.starts_with(root)) {
            Ok(())
        } else {
            Err(ApiError::outside_root(format!(
                "{path} is outside the folders this server may use"
            )))
        }
    }

    /// `path` as the client should see it: under the first root it's
    /// relative to it, else the full path.
    pub fn show(&self, path: &Path) -> String {
        path.strip_prefix(self.first())
            .unwrap_or(path)
            .display()
            .to_string()
    }
}

/// `path` with `.` and `..` taken as written, not by following links.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
