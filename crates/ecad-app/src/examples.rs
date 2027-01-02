//! The example boards (File ▸ Examples…): the list, drawings and pictures,
//! from their own repo on the web so that more can be added without a new
//! eCad, and a few built in for when that can't be reached. How the repo is
//! laid out: `docs/examples.md`.
//!
//! What comes from the web is only read: a list ([`ecad_core::examples`]
//! checks it), pictures and drawings. Nothing about the user is sent.
//!
//! The ones built in are copies in `Samples/`.

use std::future::Future;
use std::path::Path;

use ecad_core::examples::{read_index, Example, INDEX};
use gpui::BackgroundExecutor;

/// Where the repo's files are. GitHub sends them to any page that asks.
const HOME: &str = "https://raw.githubusercontent.com/daleobrien/ecad-examples/main/";
/// The variable that gives another place, for trying a list before it's
/// pushed: when eCad is built, or on a desktop when it's run.
const ELSEWHERE: &str = "ECAD_EXAMPLES";
/// The most a file may be, and how long it may take.
const MOST_BYTES: usize = 8_000_000;
const SECONDS: u32 = 20;

macro_rules! built_in {
    ($($file:literal),+ $(,)?) => {
        /// The files built in, by their place in the repo.
        const BUILT_IN: &[(&str, &[u8])] =
            &[$(($file, include_bytes!(concat!("../../../Samples/", $file)))),+];
    };
}

built_in!(
    "index.json",
    "led-strip-controller/led-strip-controller.ecad",
    "led-strip-controller/led-strip-controller.svg",
    "xiao-weather/xiao-weather.ecad",
    "xiao-weather/xiao-weather.svg",
    "macro-pad/macro-pad.ecad",
    "macro-pad/macro-pad.svg",
    "breadboard-supply/breadboard-supply.ecad",
    "breadboard-supply/breadboard-supply.svg",
);

/// A file that's built in.
pub(crate) fn built_in(file: &str) -> Option<&'static [u8]> {
    let found = BUILT_IN.iter().find(|(name, _)| *name == file);
    found.map(|(_, bytes)| *bytes)
}

/// The examples built in.
pub(crate) fn built_in_list() -> Vec<Example> {
    let index = built_in(INDEX).map(read_index);
    index.and_then(Result::ok).unwrap_or_default()
}

/// The list as it is on the web now.
pub(crate) async fn list(background: BackgroundExecutor) -> Result<Vec<Example>, String> {
    let bytes = file(INDEX, background).await?;
    let list = read_index(&bytes).map_err(|error| format!("{error:#}"))?;
    if list.is_empty() {
        return Err("the list is empty".to_string());
    }
    Ok(list)
}

/// A file of the repo's, from the web.
pub(crate) fn file(
    file: &str,
    background: BackgroundExecutor,
) -> impl Future<Output = Result<Vec<u8>, String>> {
    fetched(format!("{}{file}", home()), background)
}

/// Where to get them, ending in a slash.
fn home() -> String {
    let run = if cfg!(target_family = "wasm") {
        None
    } else {
        std::env::var(ELSEWHERE).ok()
    };
    let home = run.or_else(|| option_env!("ECAD_EXAMPLES").map(str::to_string));
    match home.filter(|home| !home.is_empty()) {
        Some(home) if Path::new(&home).is_absolute() => format!("file://{home}/"),
        Some(home) if home.ends_with('/') => home,
        Some(home) => home + "/",
        None => HOME.to_string(),
    }
}

/// `curl` gets it, on a thread of its own: macOS and Windows come with it,
/// as nearly every Linux does, and it knows the system's certificates and
/// proxies.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn fetched(
    address: String,
    background: BackgroundExecutor,
) -> impl Future<Output = Result<Vec<u8>, String>> {
    background.spawn(async move {
        // Never less safe than it was asked for, wherever it's sent on to.
        let by = address.split(':').next().unwrap_or("https").to_string();
        let answer = std::process::Command::new("curl")
            .args(["--disable", "--fail", "--silent", "--show-error"])
            .args(["--location", "--proto", &format!("={by}")])
            .args(["--max-time", &SECONDS.to_string()])
            .args(["--max-filesize", &MOST_BYTES.to_string()])
            .args(["--url", &address])
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|error| format!("curl: {error}"))?;
        if !answer.status.success() {
            let said = String::from_utf8_lossy(&answer.stderr);
            return Err(format!("{address}: {}", said.trim()));
        }
        if answer.stdout.len() > MOST_BYTES {
            return Err(format!("{address}: too big"));
        }
        Ok(answer.stdout)
    })
}

#[cfg(target_family = "wasm")]
pub(crate) async fn fetched(
    address: String,
    _background: BackgroundExecutor,
) -> Result<Vec<u8>, String> {
    let got = crate::web_page::fetched(&address, SECONDS, MOST_BYTES).await;
    got.map_err(|error| format!("{address}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_in_the_built_in_list_is_built_in() {
        let list = built_in_list();
        assert!(!list.is_empty());
        for example in &list {
            assert!(example.opens_here(), "{}", example.id);
            let drawing = built_in(&example.file).expect(&example.file);
            assert!(ecad_core::document::read_drawing(drawing).is_ok());
            assert!(built_in(&example.picture).is_some(), "{}", example.picture);
        }
        // And nothing's carried that isn't listed.
        assert_eq!(BUILT_IN.len(), 1 + 2 * list.len());
    }

    #[test]
    fn they_come_over_a_safe_connection() {
        assert!(HOME.starts_with("https://") && HOME.ends_with('/'));
    }
}
