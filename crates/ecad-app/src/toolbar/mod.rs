//! The window's toolbar: which commands exist and how they are arranged.
//!
//! As in the Swift app there are two layouts, one for the schematic and one
//! for the PCB, swapped as you move between them. This module has no GPUI
//! code, so layouts can be tested; `sheet_view::toolbar` draws them and
//! `sheet_view::commands` carries them out.

mod help;
mod item;
mod layout;

pub(crate) use self::item::{ToolbarContext, ToolbarItem};
pub(crate) use self::layout::{Layout, Segment};

/// A line width as the toolbar shows it: millimetres without trailing zeros.
pub(crate) fn format_width(width: f64) -> String {
    let text = format!("{width:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::format_width;

    #[test]
    fn widths_drop_trailing_zeros() {
        assert_eq!(format_width(0.5), "0.5");
        assert_eq!(format_width(0.25), "0.25");
        assert_eq!(format_width(1.0), "1");
        assert_eq!(format_width(2.0), "2");
        assert_eq!(format_width(0.35), "0.35");
    }
}
