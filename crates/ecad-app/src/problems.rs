//! What went wrong where there's no window at hand to say so (starting up,
//! opening a file for a new window, writing an export): kept until a window
//! next draws, which shows it (`sheet_view/messages.rs`).

use std::sync::Mutex;

static WAITING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Log `problem`, and have the window in use say it when it next draws.
pub(crate) fn tell(problem: impl Into<String>) {
    let problem = problem.into();
    eprintln!("{problem}");
    ecad_core::threads::lock(&WAITING).push(problem);
}

/// What's waiting to be said.
pub(crate) fn take() -> Vec<String> {
    std::mem::take(&mut *ecad_core::threads::lock(&WAITING))
}
