//! The fonts built into the app, so that it looks the same everywhere and
//! has any at all in a browser: Inter for the window and the drawing,
//! JetBrains Mono for pin names and numbers. Their files and licences are in
//! `assets/fonts` (`docs/adding-fonts.md`). A letter they lack comes from
//! the system's fonts.
//!
//! Text is drawn two ways, and each needs them. GPUI's own text takes the
//! files as they are ([`load`]). Turned text is SVG, whose renderer asks the
//! app for two files by names of GPUI's choosing and takes no others
//! ([`for_svg`]); so every file goes under one of those names, as a font
//! collection ([`collection`]).

use std::borrow::Cow;

use gpui::App;

/// The family for everything but pins.
pub(crate) const SANS: &str = "Inter";
/// The family for pin names and numbers, and footprints' names.
pub(crate) const MONO: &str = "JetBrains Mono";

const FILES: [&[u8]; 5] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
];

/// The file GPUI's SVG renderer asks for as its sans-serif.
const SVG_SANS: &str = "fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf";
/// The file it asks for as its monospace: the last of [`FILES`].
const SVG_MONO: &str = "fonts/lilex/Lilex-Regular.ttf";

/// Give GPUI the fonts, before the first window draws.
pub(crate) fn load(cx: &App) {
    let files = FILES.iter().map(|file| Cow::Borrowed(*file)).collect();
    if let Err(error) = cx.text_system().add_fonts(files) {
        eprintln!("could not load the app's fonts: {error:#}");
    }
}

/// The font file GPUI's SVG renderer asks for by `path`, if it's one.
pub(crate) fn for_svg(path: &str) -> Option<Cow<'static, [u8]>> {
    let (mono, sans) = FILES.split_last()?;
    match path {
        SVG_SANS => Some(Cow::Owned(collection(sans))),
        SVG_MONO => Some(Cow::Borrowed(*mono)),
        _ => None,
    }
}

/// TrueType files as one TrueType collection: a header saying where each
/// starts, then the files. A file says where its tables are from its own
/// start, and in a collection that's from the collection's.
fn collection(files: &[&[u8]]) -> Vec<u8> {
    let mut out = b"ttcf\0\x01\0\0".to_vec();
    out.extend((files.len() as u32).to_be_bytes());
    let mut start = out.len() + 4 * files.len();
    for file in files {
        out.extend((start as u32).to_be_bytes());
        start += file.len().next_multiple_of(4);
    }
    for file in files {
        let start = out.len();
        out.extend(*file);
        let tables = u16::from_be_bytes([file[4], file[5]]) as usize;
        for table in 0..tables {
            // A record is a tag, a checksum, an offset and a length.
            let at = start + 12 + 16 * table + 8;
            let offset = u32::from_be_bytes([out[at], out[at + 1], out[at + 2], out[at + 3]]);
            out[at..at + 4].copy_from_slice(&(offset + start as u32).to_be_bytes());
        }
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::{SvgRenderer, SvgTextFont};

    use super::*;
    use crate::render::TextAssets;

    fn width(family: &str, weight: &str, text: &str) -> f32 {
        let font = SvgTextFont {
            family,
            size: 100.0,
            weight,
            style: "normal",
        };
        SvgRenderer::new(Arc::new(TextAssets))
            .measure_text_width(text, &font)
            .expect("the text is measured")
    }

    #[test]
    fn turned_text_finds_every_face() {
        // Each weight is wider than the one before, so none stands in for
        // another.
        let widths = ["400", "500", "600", "700"].map(|w| width(SANS, w, "Reference R12"));
        assert!(widths.windows(2).all(|w| w[0] < w[1]), "{widths:?}");
        // Every letter of a monospaced face is as wide, 0.6 em in this one.
        assert!((width(MONO, "400", "iiii") - 240.0).abs() < 0.5);
        assert!((width(MONO, "400", "WWWW") - 240.0).abs() < 0.5);
    }

    #[test]
    fn other_paths_are_not_fonts() {
        assert!(for_svg("ecad-text/s/1/2/3/4/41").is_none());
        assert!(for_svg("fonts/other.ttf").is_none());
    }
}
