//! Whether Route lays the best way as soon as its run ends, or shows it as
//! ghosts and waits for Lay. The user's choice, off unless
//! `lay-when-done.txt` in the [state folder](crate::paths::state_dir) says
//! "on", never in a drawing.

use crate::paths;
use ecad_core::disk;

/// The file in the state folder that says whether Route lays by itself.
const CHOSEN_FILE: &str = "lay-when-done.txt";

/// Whether Route lays by itself: off unless the file says "on".
pub(crate) fn chosen() -> bool {
    let text = paths::state_dir()
        .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    on_in(&text)
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts off.
pub(crate) fn remember(on: bool) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let text = if on { "on\n" } else { "off\n" };
            let _ = disk::write(dir.join(CHOSEN_FILE), text);
        }
    }
}

/// What the text of `lay-when-done.txt` (its first line) says.
fn on_in(text: &str) -> bool {
    text.lines()
        .next()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("on")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laying_when_done_is_off_unless_the_file_says_on() {
        assert!(!on_in(""));
        assert!(!on_in("off\n"));
        assert!(!on_in("nonsense"));
        assert!(on_in("on\n"));
        assert!(on_in(" On \nmore"));
    }
}
