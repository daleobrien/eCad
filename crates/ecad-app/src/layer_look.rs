//! Whether the board's copper layers are drawn see-through (each layer's
//! copper lets the layers under it show) or opaque (the nearest copper
//! hides what's under it). The user's choice, kept in `layer-look.txt` in
//! the [state folder](crate::paths::state_dir), never in a drawing.

use std::fs;

use crate::paths;

/// The file in the state folder that says how the layers look.
const CHOSEN_FILE: &str = "layer-look.txt";

/// Whether the layers are opaque: see-through unless the file says
/// "opaque".
pub(crate) fn chosen() -> bool {
    let text = paths::state_dir()
        .and_then(|dir| fs::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    opaque_in(&text)
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts see-through.
pub(crate) fn remember(opaque: bool) {
    if let Some(dir) = paths::state_dir() {
        if fs::create_dir_all(&dir).is_ok() {
            let text = if opaque { "opaque\n" } else { "see-through\n" };
            let _ = fs::write(dir.join(CHOSEN_FILE), text);
        }
    }
}

/// What the text of `layer-look.txt` (its first line) says.
fn opaque_in(text: &str) -> bool {
    text.lines()
        .next()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("opaque")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn see_through_unless_the_file_says_opaque() {
        assert!(!opaque_in(""));
        assert!(!opaque_in("see-through\n"));
        assert!(!opaque_in("nonsense"));
        assert!(opaque_in("opaque\n"));
        assert!(opaque_in(" Opaque \nmore"));
    }
}
