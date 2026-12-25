//! The web version's threads: web workers started with the page that stand
//! by to share routing out to ([`ecad_core::threads::pool`]). GPUI starts
//! its own for `background_executor`; these are for the work inside a job.

use ecad_core::threads;

/// The most helpers, however many cores there are: each has a stack and a
/// copy of the page's script.
const MOST: usize = 12;

/// Start them. Called once, on the page's own thread, before anything else
/// uses a lock.
pub fn start() {
    threads::this_is_the_page();
    // Worked out here, so that no thread ever waits for another to do it.
    ecad_core::tuning::current();
    let cores = wasm_thread::available_parallelism().map_or(1, |n| n.get());
    for i in 1..cores.min(MOST + 1) {
        let helper = wasm_thread::Builder::new().name(format!("helper-{i}"));
        // Fewer helpers is only slower.
        let _ = helper.spawn(threads::pool::help);
    }
}
