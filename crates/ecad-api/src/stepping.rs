//! The history commands: `undo` and `redo`, a whole drawing at a time as the
//! app's are, and `history`, how many steps there are either way.

use crate::command::{SessionArgs, StepArgs};
use crate::error::ApiResult;
use crate::reply::HistoryInfo;
use crate::Api;

impl Api {
    /// `undo` (`back`) or `redo`.
    pub(crate) fn step(&mut self, args: &StepArgs, back: bool) -> ApiResult<HistoryInfo> {
        let library = self.library.clone();
        let session = self.session(&args.session)?;
        session.check_revision(args.base_revision)?;
        session.step(library.as_deref(), back)?;
        self.steps_of(&args.session)
    }

    pub(crate) fn history(&mut self, args: &SessionArgs) -> ApiResult<HistoryInfo> {
        self.steps_of(&args.session)
    }

    fn steps_of(&mut self, id: &str) -> ApiResult<HistoryInfo> {
        let history = &self.session(id)?.history;
        let (undo, redo) = (history.undo.len(), history.redo.len());
        Ok(HistoryInfo {
            session: self.info_by_id(id),
            undo,
            redo,
        })
    }
}
