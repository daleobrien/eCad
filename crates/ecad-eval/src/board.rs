//! A board made ready to route (E1 of `docs/routing_evals_plan.md`): a
//! corpus board's `unrouted.kicad_pcb` imported, its project file's rules
//! added, its pours filled with eCad's own fill, the connections wanted
//! (as Route with nothing selected), and the problem keys it starts with,
//! so the routed board is judged only on new ones.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use ecad_core::checks::{self, Rule};
use ecad_core::connections::{Connections, End};
use ecad_core::kicad::{import_board, BoardImport};
use ecad_core::model::Drawing;
use ecad_core::pour::fill_board;
use ecad_core::{BoardCopper, Footprint};

/// A board ready to route and judge.
pub struct Ready {
    pub drawing: Drawing,
    pub footprints: HashMap<String, Footprint>,
    /// The import's notes, then the rule notes (`rule_notes` of them).
    pub notes: Vec<String>,
    pub rule_notes: usize,
    /// Whether it has custom rules (`.kicad_dru`), which eCad skips.
    pub custom_rules: bool,
    /// The rules KiCad's DRC doesn't count on this board.
    pub relaxed: Vec<Rule>,
    /// How long eCad's fill of its pours took, seconds.
    pub fill_s: f64,
    /// The connections to route, as Route with nothing selected.
    pub wanted: Vec<(End, End)>,
    /// The keys of the problems it starts with.
    pub start_keys: BTreeSet<String>,
}

impl Ready {
    /// Corpus board folder `dir` made ready: its `unrouted.kicad_pcb`, with
    /// `board.kicad_pro` and `board.kicad_dru` if there.
    pub fn from_corpus(dir: &Path) -> Result<Self> {
        let read = |file: &str| std::fs::read_to_string(dir.join(file));
        let text = read("unrouted.kicad_pcb")
            .with_context(|| format!("reading {}", dir.join("unrouted.kicad_pcb").display()))?;
        let project = read("board.kicad_pro").ok();
        let custom = read("board.kicad_dru").ok();
        Self::from_text(&text, project.as_deref(), custom.as_deref(), |_| ())
    }

    /// A board from a `.kicad_pcb`'s text, with its project file's and
    /// custom rules' if any; `change` is given the import before it's
    /// filled (the smoke test takes its tracks out there).
    pub fn from_text(
        text: &str,
        project: Option<&str>,
        custom: Option<&str>,
        change: impl FnOnce(&mut BoardImport),
    ) -> Result<Self> {
        let mut import = import_board(text, "board")?;
        let import_notes = import.notes.len();
        if let Some(project) = project {
            import.add_rules(project, custom)?;
        }
        let rule_notes = import.notes.len() - import_notes;
        let custom_rules = import.notes[import_notes..]
            .iter()
            .any(|n| n.contains(".kicad_dru"));
        change(&mut import);
        let BoardImport {
            drawing,
            footprints,
            notes,
            relaxed,
            ..
        } = import;

        let started = Instant::now();
        let fill = fill_board(&drawing, &footprints);
        let fill_s = started.elapsed().as_secs_f64();

        let copper = BoardCopper::with_fills(&drawing, &footprints, Some(&fill));
        let wanted = Connections::new(&copper)
            .list
            .into_iter()
            .map(|c| (c.from, c.to))
            .collect();
        let start_keys = checks::run(&drawing, &footprints, Some(&fill))
            .open
            .into_iter()
            .map(|issue| issue.key)
            .collect();
        Ok(Self {
            drawing,
            footprints,
            notes,
            rule_notes,
            custom_rules,
            relaxed,
            fill_s,
            wanted,
            start_keys,
        })
    }
}

/// Take the tracks, vias and their records off the board in `import`.
#[cfg(test)]
pub fn strip_copper(import: &mut BoardImport) {
    if let Some(board) = import
        .drawing
        .board_page_index()
        .and_then(|page| import.drawing.pages[page].board.as_mut())
    {
        board.tracks.clear();
        board.vias.clear();
        board.routes.clear();
    }
}
