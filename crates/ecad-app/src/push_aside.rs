//! Whether the Route tool pushes other nets' laid copper aside when a step
//! is blocked (R16), or refuses the step as before. The user's choice, on
//! unless `push-aside.txt` in the [state folder](crate::paths::state_dir)
//! says "off", never in a drawing.

use crate::paths;
use ecad_core::disk;

/// The file in the state folder that says whether copper is pushed aside.
const CHOSEN_FILE: &str = "push-aside.txt";

/// Whether copper is pushed aside: on unless the file says "off".
pub(crate) fn chosen() -> bool {
    let text = paths::state_dir()
        .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    on_in(&text)
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts on.
pub(crate) fn remember(on: bool) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let text = if on { "on\n" } else { "off\n" };
            let _ = disk::write(dir.join(CHOSEN_FILE), text);
        }
    }
}

/// What the text of `push-aside.txt` (its first line) says.
fn on_in(text: &str) -> bool {
    !text
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("off")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushing_aside_is_on_unless_the_file_says_off() {
        assert!(on_in(""));
        assert!(on_in("on\n"));
        assert!(on_in("nonsense"));
        assert!(!on_in("off\n"));
        assert!(!on_in(" Off \nmore"));
    }
}
