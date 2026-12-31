//! How the board's copper looks: see-through (each layer's copper lets the
//! layers under it show) or opaque (the nearest hides what's under it), and
//! whether each layer keeps its colour when the board is looked at from
//! below; and the board's colour theme. The user's choices, kept in `layer-look.txt` in the
//! [state folder](crate::paths::state_dir), a line each, never in a drawing.

use crate::board_theme::BoardTheme;
use crate::paths;
use ecad_core::disk;

/// The file in the state folder that says how the layers look.
const CHOSEN_FILE: &str = "layer-look.txt";

const OPAQUE: &str = "opaque";
const SEE_THROUGH: &str = "see-through";
/// What an older eCad wrote, and needs, for colours that don't turn over.
const KEEP_COLOURS: &str = "keep-colours";
const TURN_COLOURS: &str = "turn-colours";
/// Before a theme's word.
const THEME: &str = "theme ";

/// How copper looks, as the user has chosen.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LayerLook {
    /// Tracks and pads are opaque rather than see-through.
    pub opaque: bool,
    /// The face looked at always has the front's colour, rather than each
    /// layer the same one from either side.
    pub turn_colours: bool,
    /// What the board is coloured in.
    pub theme: BoardTheme,
}

/// The look chosen: see-through, each layer its own colour from either side,
/// unless the file says otherwise.
pub(crate) fn chosen() -> LayerLook {
    let text = paths::state_dir()
        .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    parse(&text)
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts as it was.
pub(crate) fn remember(look: LayerLook) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let _ = disk::write(dir.join(CHOSEN_FILE), written(look));
        }
    }
}

/// `layer-look.txt` for `look`. Opaque or not is the first line, the only
/// one an older eCad reads.
fn written(look: LayerLook) -> String {
    let mut text = format!("{}\n", if look.opaque { OPAQUE } else { SEE_THROUGH });
    text.push_str(if look.turn_colours {
        TURN_COLOURS
    } else {
        KEEP_COLOURS
    });
    text.push('\n');
    if look.theme != BoardTheme::default() {
        text.push_str(&format!("{THEME}{}\n", look.theme.word()));
    }
    text
}

/// What the text of `layer-look.txt` says.
fn parse(text: &str) -> LayerLook {
    let says = |line: Option<&str>, word: &str| {
        line.is_some_and(|line| line.trim().eq_ignore_ascii_case(word))
    };
    LayerLook {
        opaque: says(text.lines().next(), OPAQUE),
        turn_colours: text.lines().skip(1).any(|l| says(Some(l), TURN_COLOURS)),
        theme: text
            .lines()
            .skip(1)
            .find_map(|line| BoardTheme::from_word(line.trim().strip_prefix(THEME)?))
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn see_through_unless_the_file_says_opaque() {
        for text in ["", "see-through\n", "nonsense"] {
            assert_eq!(parse(text), LayerLook::default());
        }
        assert!(parse("opaque\n").opaque);
        assert!(parse(" Opaque \nmore").opaque);
        // As an older eCad wrote it, with a word or none: colours are kept.
        assert!(!parse("opaque\n").turn_colours);
        assert!(!parse("opaque\nkeep-colours\n").turn_colours);
        // A theme this eCad doesn't have.
        assert_eq!(parse("see-through\ntheme neon\n"), LayerLook::default());
    }

    #[test]
    fn choices_read_back_as_written() {
        for opaque in [false, true] {
            for turn_colours in [false, true] {
                for theme in BoardTheme::ALL {
                    let look = LayerLook {
                        opaque,
                        turn_colours,
                        theme,
                    };
                    assert_eq!(parse(&written(look)), look);
                }
            }
        }
    }
}
