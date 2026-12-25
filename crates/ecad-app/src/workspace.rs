//! The palette layout kept per focus, remembered for next time in
//! `workspace-schematic.txt` and `workspace-board.txt` in the
//! [state folder](crate::paths::state_dir), the way `engine.txt` is. It's
//! the user's choice, never saved in a drawing.

use crate::focus::Focus;
use crate::palettes::Palettes;
use crate::paths;
use ecad_core::disk;

/// The file in the state folder that holds `focus`'s layout.
fn file_name(focus: Focus) -> &'static str {
    match focus {
        Focus::Schematic => "workspace-schematic.txt",
        Focus::Board => "workspace-board.txt",
    }
}

/// The layout last kept for `focus`; `None` if there is none (or it can't
/// be read), which means the default.
pub(crate) fn load(focus: Focus) -> Option<Palettes> {
    let dir = paths::state_dir()?;
    let text = disk::read_to_string(dir.join(file_name(focus))).ok()?;
    Some(Palettes::from_text(&text))
}

/// Keep `palettes` as `focus`'s layout. Not being able to is no matter:
/// next time starts with the default.
pub(crate) fn save(focus: Focus, palettes: &Palettes) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let _ = disk::write(dir.join(file_name(focus)), palettes.to_text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::file_name;
    use crate::focus::Focus;

    #[test]
    fn each_focus_has_its_own_file() {
        assert_eq!(file_name(Focus::Schematic), "workspace-schematic.txt");
        assert_eq!(file_name(Focus::Board), "workspace-board.txt");
    }
}
