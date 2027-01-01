//! eCad with no window: one API over `ecad-core` for the server's ways in
//! (MCP, HTTP, the command line), each a thin wrapper over [`Api::call`].
//!
//! - [`command`]: the commands, their arguments (the edits' in
//!   [`edit_args`]) and the list the spec is made from; [`reply`]: what they
//!   give back; [`error`]: how they fail.
//! - [`session`]: an open drawing and what's kept beside it; [`paths`]:
//!   the folders files may be under.
//! - `files`, `reading`, `copper` (the ids and keys the edits take),
//!   `export`, [`routing`] (jobs on their own threads, and laying what they
//!   find), `editing` and `stepping` (undo and redo) carry the commands out;
//!   [`spec`] makes the OpenAPI document from the types.
//!
//! Every call holds the [`Api`] for its length. `job_wait` is the one that
//! can take minutes, so a transport with other calls to answer takes a
//! [`Waiter`] ([`Api::waiter`]) and waits without it.

pub mod command;
mod copper;
pub mod edit_args;
mod editing;
pub mod error;
mod export;
mod files;
pub mod paths;
mod reading;
pub mod reply;
pub mod routing;
pub mod session;
pub mod spec;
mod stepping;

use std::path::PathBuf;

use ecad_core::geometry::Pt;

pub use command::{Command, Reply};
pub use error::{ApiError, ApiResult, ErrorCode};
pub use routing::{Cancel, Waiter};

use paths::Roots;
use session::Session;

/// Where the API may read and write.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// The folders files may be under; none means the current folder.
    pub roots: Vec<PathBuf>,
    /// The parts library, for footprints a drawing doesn't hold itself.
    pub library: Option<PathBuf>,
}

/// The open sessions, and where files may be.
pub struct Api {
    roots: Roots,
    library: Option<PathBuf>,
    sessions: Vec<Session>,
}

impl Api {
    pub fn new(config: Config) -> anyhow::Result<Api> {
        Ok(Api {
            roots: Roots::new(&config.roots)?,
            library: config.library,
            sessions: Vec::new(),
        })
    }

    /// Carry out `command`.
    pub fn call(&mut self, command: Command) -> ApiResult<Reply> {
        use Command as C;
        Ok(match command {
            C::Open(args) => Reply::Open(self.open(&args.path)?),
            C::New(_) => Reply::New(self.new_drawing()),
            C::Save(args) => Reply::Save(self.save(&args)?),
            C::SaveAs(args) => Reply::SaveAs(self.save_as(&args)?),
            C::Close(args) => Reply::Close(self.close(&args)?),
            C::Sessions(_) => Reply::Sessions(self.list_sessions()),
            C::ImportKicadBoard(args) => {
                Reply::ImportKicadBoard(self.import_kicad_board(&args.path)?)
            }
            C::Info(on) => Reply::Info(self.on(&on.session, &on.path, reading::info)?),
            C::Parts(on) => Reply::Parts(self.on(&on.session, &on.path, reading::parts)?),
            C::Nets(on) => Reply::Nets(self.on(&on.session, &on.path, reading::nets)?),
            C::Net(args) => Reply::Net(self.on(&args.session, &args.path, |s, _| {
                reading::net(s, &args.name)
            })?),
            C::Connections(on) => {
                Reply::Connections(self.on(&on.session, &on.path, reading::connections)?)
            }
            C::Copper(args) => Reply::Copper(self.on(&args.session, &args.path, |s, roots| {
                copper::copper(s, roots, args.nets.as_deref())
            })?),
            C::Swaps(on) => Reply::Swaps(self.on(&on.session, &on.path, copper::swap_list)?),
            C::TextForm(on) => {
                Reply::TextForm(self.on(&on.session, &on.path, reading::text_form)?)
            }
            C::Diff(args) => Reply::Diff(self.on(&args.session, &args.path, |s, roots| {
                reading::diff(s, roots, &args.against)
            })?),
            C::Check(on) => Reply::Check(self.on(&on.session, &on.path, reading::check)?),
            C::Costs(on) => Reply::Costs(self.on(&on.session, &on.path, reading::costs)?),
            C::Export(args) => Reply::Export(self.on(&args.session, &args.path, |s, roots| {
                export::export(s, roots, &args)
            })?),
            C::Route(args) => Reply::Route(self.route(&args)?),
            C::Improve(args) => Reply::Improve(self.improve(&args)?),
            C::JobStatus(args) => Reply::JobStatus(self.job_status(&args)?),
            C::JobWait(args) => Reply::JobWait(self.waiter(&args)?.wait(&mut |_| {})),
            C::JobStop(args) => Reply::JobStop(self.job_stop(&args)?),
            C::JobResume(args) => Reply::JobResume(self.job_resume(&args)?),
            C::Candidates(args) => Reply::Candidates(self.candidates(&args)?),
            C::Lay(args) => Reply::Lay(self.lay(&args)?),
            C::MovePart(args) => Reply::MovePart(self.move_part(&args)?),
            C::RotatePart(args) => Reply::RotatePart(self.rotate_part(&args)?),
            C::FlipPart(args) => Reply::FlipPart(self.flip_part(&args)?),
            C::SetField(args) => Reply::SetField(self.set_field(&args)?),
            C::SetNetProperty(args) => Reply::SetNetProperty(self.set_net_property(&args)?),
            C::Delete(args) => Reply::Delete(self.delete(&args)?),
            C::SetOutline(args) => Reply::SetOutline(self.set_outline(&args)?),
            C::AddCutout(args) => Reply::AddCutout(self.add_cutout(&args)?),
            C::SetCutout(args) => Reply::SetCutout(self.set_cutout(&args)?),
            C::ImportOutline(args) => Reply::ImportOutline(self.import_outline(&args)?),
            C::AddTrack(args) => Reply::AddTrack(self.add_track(&args)?),
            C::RemoveCopper(args) => Reply::RemoveCopper(self.remove_copper(&args)?),
            C::SwapPins(args) => Reply::SwapPins(self.swap_pins(&args)?),
            C::Annotate(args) => Reply::Annotate(self.annotate(&args)?),
            C::ApplyFix(args) => Reply::ApplyFix(self.apply_fix(&args)?),
            C::Undo(args) => Reply::Undo(self.step(&args, true)?),
            C::Redo(args) => Reply::Redo(self.step(&args, false)?),
            C::History(args) => Reply::History(self.history(&args)?),
        })
    }

    /// [`Api::call`] from and to JSON, as the transports have them.
    pub fn call_json(&mut self, json: serde_json::Value) -> ApiResult<serde_json::Value> {
        let reply = self.call(Command::from_json(json)?)?;
        serde_json::to_value(reply).map_err(|e| ApiError::failed(e.to_string()))
    }

    /// The session with `id`.
    fn session(&mut self, id: &str) -> ApiResult<&mut Session> {
        self.sessions
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| ApiError::not_found(format!("no session {id}")))
    }

    /// Run `f` on the drawing a reading command names: an open session, or
    /// a file opened for this call only.
    fn on<T>(
        &mut self,
        session: &Option<String>,
        path: &Option<String>,
        f: impl FnOnce(&mut Session, &Roots) -> ApiResult<T>,
    ) -> ApiResult<T> {
        match (session, path) {
            (Some(id), None) => {
                let roots = self.roots.clone();
                f(self.session(id)?, &roots)
            }
            (None, Some(path)) => {
                let (mut session, _) = self.read(path)?;
                f(&mut session, &self.roots)
            }
            _ => Err(ApiError::bad_argument("give one of `session` and `path`")),
        }
    }
}

/// A point as replies give it.
fn xy(p: Pt) -> [f64; 2] {
    [p.x, p.y]
}

/// A fresh session id.
fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
