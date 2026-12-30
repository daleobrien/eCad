//! `kicad`: the boards a run kept (`run --keep`) written as KiCad boards, the
//! corpus's own `unrouted.kicad_pcb` with the run's copper added, for KiCad's
//! DRC to judge beside other routers' (`scripts/kicad_judge.py`).

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use ecad_core::document::load_drawing;
use ecad_core::kicad::with_copper;
use ecad_core::pour::fill_board;

use super::neat::kept;
use crate::flags::Flags;
use crate::result::{read_results, results_path};
use crate::system::{evals_dir, write_whole};

/// `kicad <run> --out <dir>`: writes `<dir>/<board>.<router>.kicad_pcb`.
pub fn kicad(run: &str, flags: &Flags) -> Result<()> {
    let from = evals_dir().join(run);
    let to = PathBuf::from(flags.get("out").context("kicad needs --out <dir>")?);
    let corpus = flags
        .corpus()?
        .context("give --corpus or set ECAD_CORPUS")?;
    std::fs::create_dir_all(&to).with_context(|| format!("making {}", to.display()))?;
    let (mut written, mut failed) = (0, 0);
    for line in read_results(&results_path(&from, 1))? {
        let path = kept(&from, &line.board, &line.router);
        if !path.is_file() {
            continue;
        }
        let made = (|| {
            let original = corpus
                .join("boards")
                .join(&line.board)
                .join("unrouted.kicad_pcb");
            let text = std::fs::read_to_string(&original)
                .with_context(|| format!("reading {}", original.display()))?;
            let drawing = load_drawing(&path)?;
            let footprints: HashMap<_, _> = drawing.footprints.clone().into_iter().collect();
            let fill = fill_board(&drawing, &footprints);
            with_copper(&text, &drawing, &footprints, &fill)
        })();
        match made {
            Ok(text) => {
                let name = format!("{}.{}.kicad_pcb", line.board, line.router);
                write_whole(&to.join(name), &text)?;
                written += 1;
            }
            Err(error) => {
                eprintln!("{} {}: {error:#}", line.board, line.router);
                failed += 1;
            }
        }
    }
    println!("{written} boards written to {}", to.display());
    if written == 0 {
        bail!("{} kept no boards: run it with --keep", from.display());
    }
    if failed > 0 {
        bail!("{failed} boards could not be written");
    }
    Ok(())
}
