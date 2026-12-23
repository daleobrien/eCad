//! `split`: the corpus dealt into the splits, and the boards of one.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::corpus::board_ids;
use crate::flags::Flags;
use crate::split;
use crate::system::{git, write_whole};

/// `split`: the corpus's boards dealt into the splits (`split.rs`) and
/// written to `--out`, else `crates/ecad-eval/splits.json`; with
/// `--check`, compared with the committed file instead, failing if they
/// differ (the corpus commit aside).
pub fn write_splits(flags: &Flags) -> Result<()> {
    let corpus = flags
        .corpus()?
        .context("give --corpus or set ECAD_CORPUS")?;
    let ids = board_ids(&corpus)?;
    let made = split::Splits::deal(
        &split::strata(&corpus, &ids)?,
        &git(&corpus, &["rev-parse", "HEAD"]),
    );
    let counts = |s: &split::Splits| {
        format!(
            "held-out {}, train {}, quick {}, core {}",
            s.held_out.len(),
            s.train.len(),
            s.quick.len(),
            s.core.len()
        )
    };
    if flags.has("check") {
        let committed = split::committed();
        let same = split::Splits {
            corpus_commit: committed.corpus_commit.clone(),
            ..made.clone()
        } == committed;
        if !same {
            bail!(
                "the corpus deals differently from the committed splits.json: made {}, committed {}",
                counts(&made),
                counts(&committed)
            );
        }
        eprintln!("splits.json is as the corpus deals it ({})", counts(&made));
        return Ok(());
    }
    let out = flags.get("out").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("splits.json"),
        PathBuf::from,
    );
    write_whole(&out, &made.text()?)?;
    eprintln!("wrote {} ({})", out.display(), counts(&made));
    Ok(())
}

/// The ids of `ids` in the committed split `name` (`all` keeps them all).
pub fn in_split(ids: Vec<String>, name: &str) -> Result<Vec<String>> {
    if name == "all" {
        return Ok(ids);
    }
    let splits = split::committed();
    let Some(wanted) = splits.named(name) else {
        bail!(
            "--split is one of {} or all, not {name:?}",
            split::NAMES.join(", ")
        );
    };
    let missing = wanted.iter().filter(|id| !ids.contains(id)).count();
    if missing > 0 {
        eprintln!("{missing} of {name}'s boards are not in this corpus");
    }
    Ok(ids.into_iter().filter(|id| wanted.contains(id)).collect())
}
