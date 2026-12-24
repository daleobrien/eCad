//! How hard Improve tries, Quick or Thorough: the user's choice, Quick
//! unless `improve-effort.txt` in the
//! [state folder](crate::paths::state_dir) says "thorough", never in a
//! drawing.

use std::fs;

use ecad_core::suggest::Effort;

use crate::paths;

/// The file in the state folder that says how hard Improve tries.
const CHOSEN_FILE: &str = "improve-effort.txt";

/// The effort chosen last time.
pub(crate) fn chosen() -> Effort {
    let text = paths::state_dir()
        .and_then(|dir| fs::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    effort_in(&text)
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts Quick.
pub(crate) fn remember(effort: Effort) {
    if let Some(dir) = paths::state_dir() {
        if fs::create_dir_all(&dir).is_ok() {
            let text = match effort {
                Effort::Quick => "quick\n",
                Effort::Thorough => "thorough\n",
            };
            let _ = fs::write(dir.join(CHOSEN_FILE), text);
        }
    }
}

/// What the text of `improve-effort.txt` (its first line) says.
fn effort_in(text: &str) -> Effort {
    let first = text.lines().next().unwrap_or_default().trim();
    if first.eq_ignore_ascii_case("thorough") {
        Effort::Thorough
    } else {
        Effort::Quick
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn improve_is_quick_unless_the_file_says_thorough() {
        for text in ["", "quick\n", "nonsense"] {
            assert_eq!(effort_in(text), Effort::Quick);
        }
        for text in ["thorough\n", " Thorough \nmore"] {
            assert_eq!(effort_in(text), Effort::Thorough);
        }
    }
}
