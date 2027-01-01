//! A drawing opened through the API: what the app's window keeps beside
//! it (the footprints looked up, undo and redo, the path, dirty), a
//! revision number that moves with every change, and what's worked out
//! from it (fills, copper, Design Check), kept until the revision moves.
//!
//! As in the app, the board follows the schematic (`auto_place::synced`):
//! on opening, and in the same step as each change ([`Session::change`]).
//!
//! A session has one routing job at a time (`routing.rs`). While it runs
//! the drawing can be read and saved, but not changed.
//!
//! [`Session::change`] makes a change as one undo step, and [`Session::step`]
//! goes back or forward.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_core::checks::{self, Report};
use ecad_core::derived::Derived;
use ecad_core::file_mark::{self, FileMark};
use ecad_core::footprints::{self, Cache};
use ecad_core::history::History;
use ecad_core::pour::Fill;
use ecad_core::suggest::SwapsJudged;
use ecad_core::{auto_place, Drawing};

use crate::error::{ApiError, ApiResult};
use crate::routing::RouteJob;

/// An open drawing.
pub struct Session {
    pub id: String,
    pub drawing: Arc<Drawing>,
    /// The file it's saved to, once it has one.
    pub path: Option<PathBuf>,
    /// Whether `save` writes the text form.
    pub text: bool,
    /// What names its manufacturing files and netlist: the file's stem,
    /// or the KiCad board's name.
    pub name: String,
    pub dirty: bool,
    /// Moves on with every change to the drawing.
    pub revision: u64,
    pub history: History,
    /// The footprints looked up for it, found or not.
    pub footprints: Cache,
    /// The routing job last started. It stops when it goes: with the
    /// session, or when another takes its place.
    pub(crate) job: Option<RouteJob>,
    /// Its file as it was last read or written, and the drawing in it then.
    pub(crate) on_disk: Option<OnDisk>,
    worked: Worked,
}

/// A session's file as the session knows it.
pub(crate) struct OnDisk {
    pub mark: Option<FileMark>,
    pub drawing: Arc<Drawing>,
}

/// What's worked out for the current revision, when first needed.
#[derive(Default)]
struct Worked {
    fills: Option<Arc<Vec<Fill>>>,
    derived: Option<Arc<Derived>>,
    report: Option<Arc<Report>>,
    /// The swaps suggested, judged as far as there was time for
    /// (`copper::swap_list`).
    swaps: SwapsJudged,
}

impl Session {
    /// A session for `drawing`, its footprints looked up from the drawing
    /// and `library`, and its board brought in step with the schematic
    /// (which makes it dirty when the board changes, as in the app).
    pub fn new(id: String, drawing: Drawing, library: Option<&Path>) -> Session {
        let mut session = Session {
            id,
            drawing: Arc::new(drawing),
            path: None,
            text: false,
            name: "Untitled".into(),
            dirty: false,
            revision: 1,
            history: History::default(),
            footprints: Cache::new(),
            job: None,
            on_disk: None,
            worked: Worked::default(),
        };
        session.sync_board(library);
        session
    }

    /// Look up any footprint not yet looked up, and bring the board in
    /// step with the schematic. Returns whether the board changed.
    fn sync_board(&mut self, library: Option<&Path>) -> bool {
        footprints::refresh(&mut self.footprints, &self.drawing, library);
        let cache = &self.footprints;
        let bounds = |name: &str| {
            cache
                .get(name)
                .and_then(|f| f.as_ref())
                .map(|f| f.keep_out())
        };
        let Some(board) = auto_place::synced(&self.drawing, bounds) else {
            return false;
        };
        let Some(index) = self.drawing.board_page_index() else {
            return false;
        };
        Arc::make_mut(&mut self.drawing).pages[index].board = Some(board);
        footprints::refresh(&mut self.footprints, &self.drawing, library);
        self.dirty = true;
        true
    }

    /// Refuse the call if the client last saw another revision.
    pub fn check_revision(&self, base_revision: Option<u64>) -> ApiResult<()> {
        match base_revision {
            Some(base) if base != self.revision => Err(ApiError::conflict(format!(
                "the drawing is at revision {}, not {base}",
                self.revision
            ))),
            _ => Ok(()),
        }
    }

    /// Refuse a change while a routing job is running: the ways it finds
    /// would be for a drawing that's gone.
    pub fn check_idle(&self) -> ApiResult<()> {
        match &self.job {
            Some(job) if job.is_running() => Err(ApiError::conflict(format!(
                "routing job {} is running: wait for it (job_wait) or stop it (job_stop)",
                job.id()
            ))),
            _ => Ok(()),
        }
    }

    /// Change the drawing with `edit`, as one undo step, the board brought
    /// in step with the schematic in it. `edit` gives `None` when it changed
    /// nothing: then, or when it fails, everything stays as it was.
    pub(crate) fn change<T>(
        &mut self,
        library: Option<&Path>,
        edit: impl FnOnce(&mut Drawing) -> ApiResult<Option<T>>,
    ) -> ApiResult<Option<T>> {
        self.check_idle()?;
        let mut next = (*self.drawing).clone();
        let Some(out) = edit(&mut next)? else {
            return Ok(None);
        };
        if next == *self.drawing {
            return Ok(None);
        }
        let before = std::mem::replace(&mut self.drawing, Arc::new(next));
        self.history.push(Arc::unwrap_or_clone(before));
        self.sync_board(library);
        self.moved_on();
        Ok(Some(out))
    }

    /// Go one step back, or forward. Refused when there's none.
    pub(crate) fn step(&mut self, library: Option<&Path>, back: bool) -> ApiResult<()> {
        self.check_idle()?;
        let stepped = if back {
            self.history.undo(&self.drawing)
        } else {
            self.history.redo(&self.drawing)
        };
        let Some(drawing) = stepped else {
            let what = if back { "undo" } else { "redo" };
            return Err(ApiError::conflict(format!("nothing to {what}")));
        };
        self.drawing = Arc::new(drawing);
        self.sync_board(library);
        self.moved_on();
        Ok(())
    }

    /// The drawing isn't what it was. The revision only ever goes up, undo
    /// too, so one a client has seen never means another drawing.
    fn moved_on(&mut self) {
        self.revision += 1;
        self.dirty = true;
        self.worked = Worked::default();
    }

    /// The footprints found, by name.
    pub fn found_footprints(&self) -> std::collections::HashMap<String, ecad_core::Footprint> {
        footprints::found(&self.footprints)
    }

    /// The pours, filled.
    pub fn fills(&mut self) -> Arc<Vec<Fill>> {
        if let Some(fills) = &self.worked.fills {
            return fills.clone();
        }
        let fills = Arc::new(ecad_core::pour::fill_board(
            &self.drawing,
            &self.found_footprints(),
        ));
        self.worked.fills = Some(fills.clone());
        fills
    }

    /// The netlist, copper, connections and teardrops, with the pours'
    /// fills counted.
    pub fn derived(&mut self) -> Arc<Derived> {
        if let Some(derived) = &self.worked.derived {
            return derived.clone();
        }
        let fills = self.fills();
        let derived = Arc::new(Derived::work_out(
            &self.drawing,
            self.found_footprints(),
            Some(&fills),
        ));
        self.worked.derived = Some(derived.clone());
        derived
    }

    /// Design Check's report, DFM's problems among them.
    pub fn report(&mut self) -> Arc<Report> {
        if let Some(report) = &self.worked.report {
            return report.clone();
        }
        let fills = self.fills();
        let report = Arc::new(checks::run(
            &self.drawing,
            &self.found_footprints(),
            Some(&fills),
        ));
        self.worked.report = Some(report.clone());
        report
    }

    /// The swaps judged so far at this revision, to add to.
    pub(crate) fn swaps_judged(&mut self) -> &mut SwapsJudged {
        &mut self.worked.swaps
    }

    /// Refuse to write over a file that isn't as this session last read or
    /// wrote it: the app, or another session, has saved its own changes.
    /// The app saves the view too, when it's only looked around in; that
    /// loses nothing, so its view is taken and the save goes ahead.
    pub fn check_file(&mut self, shown: &str) -> ApiResult<()> {
        let (Some(path), Some(known)) = (&self.path, &self.on_disk) else {
            return Ok(());
        };
        if !file_mark::changed(path, known.mark) {
            return Ok(());
        }
        let now = ecad_core::document::load_drawing(path).ok();
        match now.filter(|now| same_but_view(now, &known.drawing)) {
            Some(now) => {
                Arc::make_mut(&mut self.drawing).view = now.view;
                Ok(())
            }
            None => Err(ApiError::conflict(format!(
                "{shown} was changed outside this session since it was last read or saved: \
                 open it again to see it as it is, or pass `overwrite` to replace it"
            ))),
        }
    }

    /// Put the footprints in use into the drawing, so it saves whole, and
    /// write it to `path`. It's then not dirty.
    pub fn save_to(&mut self, path: &Path, text: bool) -> ApiResult<()> {
        if let Some(kept) = footprints::keep(&self.drawing, &self.footprints) {
            Arc::make_mut(&mut self.drawing).footprints = kept;
        }
        let mark = ecad_core::document::save_drawing_as(self.drawing.as_ref(), path, text)
            .map_err(|e| ApiError::failed(format!("could not save {}: {e:#}", path.display())))?;
        self.on_disk = Some(OnDisk {
            mark: Some(mark),
            drawing: self.drawing.clone(),
        });
        self.path = Some(path.to_path_buf());
        self.text = text;
        self.name = stem(path);
        self.dirty = false;
        Ok(())
    }
}

/// Whether two drawings differ in nothing but the view saved with them.
fn same_but_view(a: &Drawing, b: &Drawing) -> bool {
    let plain = |drawing: &Drawing| Drawing {
        view: None,
        ..drawing.clone()
    };
    plain(a) == plain(b)
}

/// A file's name without its extension, as the app names a drawing.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string()
}
