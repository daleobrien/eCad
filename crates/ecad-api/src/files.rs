//! The file commands: opening, starting, saving and closing sessions, and
//! importing a KiCad board, as the app's File menu does them.

use std::sync::Arc;

use ecad_core::file_mark::FileMark;
use ecad_core::{document, kicad, Drawing};

use crate::command::{CloseArgs, SaveArgs, SaveAsArgs};
use crate::error::{ApiError, ApiResult};
use crate::reply::{Closed, Opened, SessionInfo, SessionList};
use crate::routing::RouteJob;
use crate::session::{stem, OnDisk, Session};
use crate::{new_id, Api};

impl Api {
    /// A session for the drawing at `path`, not yet kept, and the note
    /// when the file is from a newer eCad.
    pub(crate) fn read(&self, path: &str) -> ApiResult<(Session, Option<String>)> {
        let full = self.roots.resolve(path, true)?;
        // Marked before it's read: a save landing in between is then taken
        // for a change, never missed.
        let mark = FileMark::read(&full).unwrap_or_default();
        let (drawing, note) = document::load_drawing_noted(&full)
            .map_err(|e| ApiError::failed(format!("could not open {path}: {e:#}")))?;
        let on_disk = OnDisk {
            mark,
            drawing: Arc::new(drawing.clone()),
        };
        let mut session = Session::new(new_id(), drawing, self.library.as_deref());
        session.on_disk = Some(on_disk);
        session.text = document::is_text_file(&full);
        session.name = stem(&full);
        session.path = Some(full);
        Ok((session, note))
    }

    pub(crate) fn open(&mut self, path: &str) -> ApiResult<Opened> {
        let (session, note) = self.read(path)?;
        Ok(self.keep(session, note.into_iter().collect()))
    }

    pub(crate) fn new_drawing(&mut self) -> Opened {
        let session = Session::new(new_id(), Drawing::new_drawing(), self.library.as_deref());
        self.keep(session, Vec::new())
    }

    pub(crate) fn import_kicad_board(&mut self, path: &str) -> ApiResult<Opened> {
        let full = self.roots.resolve(path, true)?;
        let imported = kicad::import_board_file(&full)
            .map_err(|e| ApiError::failed(format!("could not import {path}: {e:#}")))?;
        // The board's footprints go in the drawing, so it opens whole.
        let mut drawing = imported.drawing;
        drawing.footprints = imported.footprints.into_iter().collect();
        let mut session = Session::new(new_id(), drawing, self.library.as_deref());
        session.name = stem(&full);
        session.dirty = true;
        Ok(self.keep(session, imported.notes))
    }

    fn keep(&mut self, session: Session, notes: Vec<String>) -> Opened {
        let info = self.info_of(&session);
        self.sessions.push(session);
        Opened {
            session: info,
            notes,
        }
    }

    pub(crate) fn save(&mut self, args: &SaveArgs) -> ApiResult<SessionInfo> {
        let roots = self.roots.clone();
        let session = self.session(&args.session)?;
        session.check_revision(args.base_revision)?;
        let Some(path) = session.path.clone() else {
            return Err(ApiError::bad_argument(
                "the drawing has no file yet: use save_as",
            ));
        };
        if !args.overwrite {
            session.check_file(&roots.show(&path))?;
        }
        let text = session.text;
        session.save_to(&path, text)?;
        let id = args.session.clone();
        Ok(self.info_by_id(&id))
    }

    pub(crate) fn save_as(&mut self, args: &SaveAsArgs) -> ApiResult<SessionInfo> {
        let full = self.roots.resolve(&args.path, false)?;
        let session = self.session(&args.session)?;
        session.check_revision(args.base_revision)?;
        if !args.overwrite {
            if session.path.as_ref() == Some(&full) {
                session.check_file(&args.path)?;
            } else if full.exists() {
                return Err(ApiError::conflict(format!(
                    "there's a file at {} already: pass `overwrite` to replace it",
                    args.path
                )));
            }
        }
        let text = args.text.unwrap_or(session.text);
        session.save_to(&full, text)?;
        let id = args.session.clone();
        Ok(self.info_by_id(&id))
    }

    pub(crate) fn close(&mut self, args: &CloseArgs) -> ApiResult<Closed> {
        let session = self.session(&args.session)?;
        if session.dirty && !args.discard {
            return Err(ApiError::conflict(
                "the drawing has unsaved changes: save it, or pass discard",
            ));
        }
        self.sessions.retain(|s| s.id != args.session);
        Ok(Closed {
            id: args.session.clone(),
        })
    }

    pub(crate) fn list_sessions(&self) -> SessionList {
        SessionList {
            sessions: self.sessions.iter().map(|s| self.info_of(s)).collect(),
        }
    }

    pub(crate) fn info_by_id(&self, id: &str) -> SessionInfo {
        let session = self.sessions.iter().find(|s| s.id == id);
        self.info_of(session.expect("the session was just used"))
    }

    pub(crate) fn info_of(&self, session: &Session) -> SessionInfo {
        SessionInfo {
            id: session.id.clone(),
            path: session.path.as_deref().map(|p| self.roots.show(p)),
            name: session.name.clone(),
            dirty: session.dirty,
            revision: session.revision,
            text: session.text,
            job: session.job.as_ref().map(RouteJob::status),
        }
    }
}
