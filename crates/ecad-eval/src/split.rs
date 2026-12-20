//! E3b's splits: the corpus's boards dealt once into `held-out`, `train`,
//! `quick` and `core`, and committed as `crates/ecad-eval/splits.json`
//! before any tuning (`docs/routing_evals_plan.md`, E3b).
//!
//! The rule, so the file can be remade and checked (`ecad-eval split
//! --check`): six strata (the corpus's easy / medium / hard by
//! `splits.json`, by two / four layers by `groups.json`), each sorted by
//! FNV-1a 64 of the id. Held-out takes each stratum's first quarter (to
//! the nearest, a half down); the rest is train. `core` is the next ten of
//! a stratum after held-out, and `quick` the first five of those, so
//! `quick` is inside `core` and `core` inside `train`. The binary carries
//! the committed file (`committed`), so `run --split` needs no path.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

/// The splits' names, as `--split` takes them (and `all`, every board).
pub const NAMES: [&str; 4] = ["held-out", "train", "quick", "core"];

/// The corpus's difficulty splits and stackup groups whose crossings are
/// the strata, in the order they are dealt.
const DIFFICULTIES: [&str; 3] = ["easy", "medium", "hard"];
const STACKUPS: [&str; 2] = ["two-layer", "four-layer"];

/// How many of a stratum `quick` and `core` take after held-out.
const QUICK: usize = 5;
const CORE: usize = 10;

/// The boards of each split, each sorted by id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Splits {
    /// The corpus commit they were dealt from, for reference only.
    pub corpus_commit: String,
    #[serde(rename = "held-out")]
    pub held_out: Vec<String>,
    pub train: Vec<String>,
    pub quick: Vec<String>,
    pub core: Vec<String>,
}

/// FNV-1a 64 of `text`'s bytes.
pub fn fnv1a(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// A quarter of `n`, to the nearest, a half down (2 gives 0, 6 gives 1).
pub fn quarter(n: usize) -> usize {
    (n + 1) / 4
}

impl Splits {
    /// The splits dealt from `strata` by the rule (the `//!` above).
    pub fn deal(strata: &[Vec<String>], corpus_commit: &str) -> Self {
        let mut splits = Splits {
            corpus_commit: corpus_commit.to_string(),
            ..Splits::default()
        };
        for stratum in strata {
            let mut ids = stratum.clone();
            ids.sort_by_key(|id| (fnv1a(id), id.clone()));
            let held = quarter(ids.len());
            let (held_out, train) = ids.split_at(held);
            splits.held_out.extend_from_slice(held_out);
            splits.train.extend_from_slice(train);
            splits.core.extend(train.iter().take(CORE).cloned());
            splits.quick.extend(train.iter().take(QUICK).cloned());
        }
        for list in [
            &mut splits.held_out,
            &mut splits.train,
            &mut splits.quick,
            &mut splits.core,
        ] {
            list.sort();
        }
        splits
    }

    /// The boards of the split `name`; `None` for `all` or a name not one.
    pub fn named(&self, name: &str) -> Option<&[String]> {
        match name {
            "held-out" => Some(&self.held_out),
            "train" => Some(&self.train),
            "quick" => Some(&self.quick),
            "core" => Some(&self.core),
            _ => None,
        }
    }

    /// The file as committed: pretty JSON, an id a line.
    pub fn text(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)? + "\n")
    }

    pub fn from_text(text: &str) -> Result<Self> {
        serde_json::from_str(text).context("reading splits.json")
    }
}

/// The committed `splits.json`, carried in the binary.
pub fn committed() -> Splits {
    Splits::from_text(include_str!("../splits.json")).expect("the committed splits.json reads")
}

/// The six strata of the corpus's boards `ids`, from its `splits.json`
/// and `groups.json`. Every board must fall in exactly one.
pub fn strata(corpus: &Path, ids: &[String]) -> Result<Vec<Vec<String>>> {
    let read = |file: &str| -> Result<serde_json::Value> {
        let path = corpus.join(file);
        let text = std::fs::read_to_string(&path).with_context(|| format!("{}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("{}", path.display()))
    };
    let group = |json: &serde_json::Value, name: &str| -> Result<BTreeSet<String>> {
        let list = json[name]
            .as_array()
            .with_context(|| format!("the corpus has no {name:?} group"))?;
        Ok(list
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect())
    };
    let (splits, groups) = (read("splits.json")?, read("groups.json")?);
    let mut strata = Vec::new();
    let mut placed: BTreeSet<String> = BTreeSet::new();
    for difficulty in DIFFICULTIES {
        let by_difficulty = group(&splits, difficulty)?;
        for stackup in STACKUPS {
            let by_stackup = group(&groups, stackup)?;
            let stratum: Vec<String> = ids
                .iter()
                .filter(|id| by_difficulty.contains(*id) && by_stackup.contains(*id))
                .cloned()
                .collect();
            for id in &stratum {
                if !placed.insert(id.clone()) {
                    bail!("{id} is in two strata");
                }
            }
            strata.push(stratum);
        }
    }
    let missed: Vec<&String> = ids.iter().filter(|id| !placed.contains(*id)).collect();
    if !missed.is_empty() {
        bail!(
            "{} boards are in no stratum (easy/medium/hard × two/four layers): {}",
            missed.len(),
            missed
                .iter()
                .take(5)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(strata)
}
