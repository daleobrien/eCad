//! The boards to route: the corpus's, by id, and eCad drawings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::board::Ready;

/// A board to route: a corpus board, or an eCad drawing (`--extra`).
#[derive(Clone, Debug)]
pub enum BoardRef {
    Corpus { id: String, dir: PathBuf },
    Extra(PathBuf),
}

impl BoardRef {
    /// Its id in result lines and file names: the corpus's, or the
    /// drawing's file name without `.ecad`.
    pub fn id(&self) -> String {
        match self {
            Self::Corpus { id, .. } => id.clone(),
            Self::Extra(path) => path
                .file_stem()
                .map_or_else(|| "extra".into(), |s| s.to_string_lossy().into_owned()),
        }
    }

    /// The flags that name it to a child.
    pub fn args(&self) -> Vec<String> {
        match self {
            Self::Corpus { id, .. } => vec!["--board".into(), id.clone()],
            Self::Extra(path) => vec!["--extra".into(), path.display().to_string()],
        }
    }

    pub fn load(&self) -> Result<Ready> {
        match self {
            Self::Corpus { dir, .. } => Ready::from_corpus(dir),
            Self::Extra(path) => Ready::from_ecad(path),
        }
    }

    /// Its file's size, so the biggest start first.
    pub fn size(&self) -> u64 {
        let file = match self {
            Self::Corpus { dir, .. } => dir.join("unrouted.kicad_pcb"),
            Self::Extra(path) => path.clone(),
        };
        std::fs::metadata(file).map_or(0, |m| m.len())
    }
}

/// The corpus's board ids, sorted.
pub fn board_ids(corpus: &Path) -> Result<Vec<String>> {
    let mut ids: Vec<String> = std::fs::read_dir(corpus.join("boards"))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("unrouted.kicad_pcb").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    Ok(ids)
}

/// The ids `--boards`' entries name: an entry that is a whole id names that
/// board alone; any other names every id holding it.
pub fn picked(ids: Vec<String>, parts: &[String]) -> Vec<String> {
    let whole: Vec<bool> = parts.iter().map(|p| ids.contains(p)).collect();
    ids.iter()
        .filter(|id| {
            parts.iter().zip(&whole).any(|(p, &whole)| {
                if whole {
                    *id == p
                } else {
                    id.contains(p.as_str())
                }
            })
        })
        .cloned()
        .collect()
}

/// The board `asked` names: its id, or the one id holding it.
pub fn board_id(corpus: &Path, asked: &str) -> Result<String> {
    let ids = board_ids(corpus)?;
    if ids.iter().any(|id| id == asked) {
        return Ok(asked.to_string());
    }
    let matching: Vec<&String> = ids.iter().filter(|id| id.contains(asked)).collect();
    match matching[..] {
        [one] => Ok(one.clone()),
        [] => bail!("no board {asked:?}"),
        _ => bail!(
            "{asked:?} names {} boards: {}",
            matching.len(),
            matching
                .iter()
                .take(5)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// KiCad's count of connections on each unrouted board, from the corpus's
/// TraceMaker baseline.
pub fn kicad_connections(corpus: &Path) -> HashMap<String, u64> {
    let Ok(text) = std::fs::read_to_string(corpus.join("baselines/tracemaker-30s.json")) else {
        return HashMap::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    json["boards"]
        .as_object()
        .map(|boards| {
            boards
                .iter()
                .filter_map(|(id, b)| Some((id.clone(), b["connections"].as_u64()?)))
                .collect()
        })
        .unwrap_or_default()
}
