//! Which kind of text the toolbar's Aa button places: straight, or along an
//! arc. The last one picked is kept in `text-shape.txt` in the
//! [state folder](crate::paths::state_dir), never in a drawing.

use crate::paths;
use ecad_core::disk;

/// The file in the state folder that keeps it.
const CHOSEN_FILE: &str = "text-shape.txt";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TextShape {
    Straight,
    #[default]
    Curved,
}

impl TextShape {
    pub(crate) const ALL: [TextShape; 2] = [TextShape::Straight, TextShape::Curved];

    pub(crate) fn title(self) -> &'static str {
        match self {
            TextShape::Straight => "Straight",
            TextShape::Curved => "Curved",
        }
    }

    pub(crate) fn is_straight(self) -> bool {
        self == TextShape::Straight
    }

    /// The kind picked last.
    pub(crate) fn chosen() -> Self {
        paths::state_dir()
            .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
            .map_or_else(Self::default, |text| Self::read(&text))
    }

    /// Remember it for next time. Not being able to is no matter.
    pub(crate) fn remember(self) {
        // The tests' choices aren't the user's.
        if cfg!(test) {
            return;
        }
        if let Some(dir) = paths::state_dir() {
            if disk::create_dir_all(&dir).is_ok() {
                let _ = disk::write(dir.join(CHOSEN_FILE), self.title());
            }
        }
    }

    fn read(text: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|shape| shape.title() == text.trim())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::TextShape;

    #[test]
    fn a_kind_reads_back() {
        for shape in TextShape::ALL {
            assert_eq!(TextShape::read(shape.title()), shape);
        }
        assert_eq!(TextShape::read("wavy"), TextShape::default());
    }
}
